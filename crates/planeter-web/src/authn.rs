//! The one door from an async handler into the authentication layer (RFC 002 follow-on, IS-24).
//!
//! Everything behind `planeter-auth` is synchronous and blocking: SQLite lookups behind a mutex, token
//! hashing, session reads, Argon2id verification and, for SSO, a confined `curl`. Called straight from an
//! `async fn` each of these pins a runtime worker, and a sign-in flood is reachable without credentials.
//! So handlers never touch `state.auth`, `state.sessions` or `state.oidc` themselves; they come through
//! here, and a source-scan test (`tests/auth_gate.rs`) forbids anything else.
//!
//! Two doors:
//!
//! - [`blocking`]: short, bounded work (a token or session check, a session create/delete, the SSO
//!   hand-shake) on the blocking pool, **no permit**;
//! - [`blocking_gated`]: password verification, which takes a permit from the **auth gate**
//!   (`AppState::auth_gate`, separate from the prikk gate). Every password verification takes one,
//!   *including the dummy verification for an unknown account* (IS-31), so a refusal under load is the
//!   same for existing and unknown names.

use std::sync::Arc;

use axum::http::{HeaderMap, header};
use planeter_auth::{Authenticator, OidcProvider, SessionId, SessionStore};
use planeter_core::Principal;

use crate::api::AppState;
use crate::cookies::{SESSION_COOKIE, get_cookie};
use crate::gate::{GateError, offload};

/// The services a blocking job may use. Borrowed from `Arc`s the job owns.
pub(crate) struct Services<'a> {
    pub auth: &'a Authenticator,
    pub sessions: &'a dyn SessionStore,
    pub oidc: Option<&'a OidcProvider>,
}

fn owned(
    state: &AppState,
) -> (
    Arc<Authenticator>,
    Arc<dyn SessionStore>,
    Option<Arc<OidcProvider>>,
) {
    (
        Arc::clone(&state.auth),
        Arc::clone(&state.sessions),
        state.oidc.clone(),
    )
}

/// Run `job` on the blocking pool without a permit.
pub(crate) async fn blocking<T, F>(state: &AppState, job: F) -> Result<T, GateError>
where
    F: FnOnce(Services<'_>) -> T + Send + 'static,
    T: Send + 'static,
{
    let (auth, sessions, oidc) = owned(state);
    offload(move || {
        job(Services {
            auth: &auth,
            sessions: &*sessions,
            oidc: oidc.as_deref(),
        })
    })
    .await
}

/// Run `job` on the blocking pool under a permit from the auth gate (bounded wait, then
/// [`GateError::Busy`]). For password verification only.
pub(crate) async fn blocking_gated<T, F>(state: &AppState, job: F) -> Result<T, GateError>
where
    F: FnOnce(Services<'_>) -> T + Send + 'static,
    T: Send + 'static,
{
    let (auth, sessions, oidc) = owned(state);
    state
        .auth_gate
        .run(move || {
            job(Services {
                auth: &auth,
                sessions: &*sessions,
                oidc: oidc.as_deref(),
            })
        })
        .await
}

/// The lifetime of a new sign-in in seconds, from the session store (`PLANETER_SESSION_HOURS`): the one value both sign-in paths use for the
/// session's expiry and for the cookie's `Max-Age` (RFC 014 D-13). Handlers reach the session store only through here.
pub(crate) fn session_ttl_secs(state: &AppState) -> u64 {
    state.sessions.ttl_secs()
}

/// Whether a local password can sign anyone in (`PLANETER_LOCAL_PASSWORDS`, RFC 014 D-5): the sign-in page shows its form only when it can.
pub(crate) fn local_passwords(state: &AppState) -> bool {
    state.auth.local_passwords()
}

/// When the session this request carries was made (Unix seconds), or `None` when it carries none that is live. A person's own pages that need a
/// **recent** sign-in (making a token) ask this at each request: the clock moves between a page and the form it sends.
pub(crate) async fn session_created_at(headers: &HeaderMap, state: &AppState) -> Option<u64> {
    let id = get_cookie(headers, SESSION_COOKIE)?;
    let now = (state.now_unix)();
    blocking(state, move |s| {
        s.sessions
            .get(&SessionId(id), now)
            .ok()
            .flatten()
            .map(|session| session.created_at)
    })
    .await
    .ok()
    .flatten()
}

/// The sign-in this request carries, as a person's own pages name it: its **public handle** and the **hash** a store keeps of its id (what
/// "keep this one" is said by); `None` when the request carries no live one. The id itself never leaves this function.
pub(crate) async fn current_session(
    headers: &HeaderMap,
    state: &AppState,
) -> Option<(String, String)> {
    let id = get_cookie(headers, SESSION_COOKIE)?;
    let now = (state.now_unix)();
    blocking(state, move |s| {
        let id = SessionId(id);
        s.sessions
            .get(&id, now)
            .ok()
            .flatten()
            .map(|session| (session.handle, id.hash()))
    })
    .await
    .ok()
    .flatten()
}

/// Whether the account has a local password stored (see `Authenticator::has_password`).
pub(crate) async fn has_password(state: &AppState, user: &planeter_store::UserId) -> bool {
    let who = user.clone();
    blocking(state, move |s| s.auth.has_password(&who))
        .await
        .unwrap_or(false)
}

/// The one place a request becomes a [`Principal`]: a bearer token (the API path), else a session cookie
/// (the UI path), else anonymous. A request carrying neither costs nothing; otherwise the lookups run on
/// the blocking pool, without a permit (token and session checks are cheap and take no Argon2id).
pub(crate) async fn principal(headers: &HeaderMap, state: &AppState) -> Principal {
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|t| t.trim().to_owned());
    let session_id = get_cookie(headers, SESSION_COOKIE);
    if bearer.is_none() && session_id.is_none() {
        return Principal::Anonymous;
    }
    let now = (state.now_unix)();
    let resolved = blocking(state, move |s| {
        if let Some(token) = bearer
            && let Ok(principal) = s.auth.authenticate_token(&token)
        {
            return principal;
        }
        if let Some(id) = session_id
            && let Ok(Some(session)) = s.sessions.get(&SessionId(id), now)
            // A session of a disabled account is no session (RFC 014 D-6): checked at every request, not only when it was made.
            && s.auth.is_active(&session.user)
        {
            return Principal::User(session.user);
        }
        Principal::Anonymous
    })
    .await;
    // A job that did not complete (a panic, a shutdown) authenticates nobody.
    resolved.unwrap_or(Principal::Anonymous)
}
