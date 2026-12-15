//! A person's own account (RFC 014 Amendment 2, D; D-8): the pages under `/account`, for the person signed in with a browser and for nobody
//! else.
//!
//! **One door, [`own`].** Every handler of this module starts with it. It finds the account from the **session** (never from the request: no
//! path, query or form field names an account), asks the one `authorize(ManageOwnAccount)` about that account, and answers the five ways of the
//! handoff: anonymous is sent to the sign-in page (and the page says nothing), a token of any scope is refused with the page that says these
//! pages are for a person signed in with a browser, a disabled account's session is gone (so it is anonymous), and the person's own session
//! gets the page. The CSRF check of a form is the handler's next step ([`csrf_ok`]).

use askama::Template;
use axum::extract::rejection::FormRejection;
use axum::extract::{Form, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use planeter_auth::{
    AccountError, EventBy, TOKEN_CREATIONS_PER_HOUR, TOKEN_DAYS_DEFAULT, TOKEN_DAYS_MAX,
    TOKEN_NAME_MAX, TOKENS_MAX, TokenError, TokenSpec, mint_token, tokens_match,
};
use planeter_core::{
    AccessContext, AccountResource, Action, Decision, Resource, ScopeAccess, authorize,
};
use planeter_store::UserId;

use super::{Ctx, Next, Notice, Who, ctx, notice, redirect, render};
use crate::account_words::{scope_sentence, scope_word, state_word, yes_no};
use crate::api::AppState;
use crate::authn;
use crate::catalog::{Key, T};
use crate::cookies::{CSRF_COOKIE, get_cookie};
use crate::timefmt;
use crate::way_back::{self, WayBack};

/// One link of the navigation of a person's own pages.
pub(super) struct NavLink {
    pub href: &'static str,
    pub label: String,
    pub current: bool,
}

/// The pages of a person's own account, in the order the navigation lists them. A new page is a member here and a route in `ui::routes()`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    Overview,
    Tokens,
    Password,
    SignIns,
    Log,
}

/// The navigation, the same on every account page, with the current one marked. **The password's link is shown only when the account has a
/// local password and local passwords are on** (`with_password`): the route itself still answers when it does not apply, with a plain page.
pub(super) fn nav(t: &T, current: Page, with_password: bool) -> Vec<NavLink> {
    [
        (Page::Overview, "/account", Key::AccountNavOverview),
        (Page::Tokens, "/account/tokens", Key::AccountNavTokens),
        (Page::Password, "/account/password", Key::AccountNavPassword),
        (Page::SignIns, "/account/sessions", Key::AccountNavSignIns),
        (Page::Log, "/account/log", Key::AccountNavLog),
    ]
    .into_iter()
    .filter(|(page, _, _)| with_password || *page != Page::Password)
    .map(|(page, href, label)| NavLink {
        href,
        label: t.get(label),
        current: page == current,
    })
    .collect()
}

/// Whether the person's password page applies to them: the account has a local password **and** this server uses local passwords.
pub(super) async fn password_applies(state: &AppState, user: &UserId) -> bool {
    authn::local_passwords(state) && authn::has_password(state, user).await
}

/// The navigation of a person's own page, asking whether the password's link is to be shown.
pub(super) async fn nav_for(state: &AppState, t: &T, user: &UserId, current: Page) -> Vec<NavLink> {
    nav(t, current, password_applies(state, user).await)
}

/// The door: the person's context and account, or the response that answers anybody else (see the module documentation).
pub(super) async fn own(
    headers: &HeaderMap,
    state: &AppState,
    back: Option<WayBack>,
) -> Result<(Ctx, UserId), Box<Response>> {
    let c = ctx(headers, state).await;
    let Some(user) = c.principal.user().cloned() else {
        // Anonymous (a disabled account's session is anonymous too): to the sign-in page. The redirect says nothing about the page.
        return Err(Box::new(redirect(
            state,
            &way_back::sign_in_address(back),
            c.set_csrf.iter().cloned().collect(),
        )));
    };
    let probe = user.clone();
    let active = authn::blocking(state, move |s| s.auth.is_active(&probe))
        .await
        .unwrap_or(false);
    let resource = Resource::Account(AccountResource {
        user: user.clone(),
        active,
    });
    let at = AccessContext {
        now_unix: (state.now_unix)(),
        ..AccessContext::default()
    };
    match authorize(&c.principal, Action::ManageOwnAccount, &resource, &at) {
        Decision::Allow => Ok((c, user)),
        Decision::Deny(_) => Err(Box::new(notice(
            state,
            &c,
            StatusCode::FORBIDDEN,
            Notice::AccountBrowserOnly,
            Next::Home,
            Vec::new(),
        ))),
    }
}

#[derive(Template)]
#[template(path = "account.html")]
struct OverviewTpl {
    user: Option<Who>,
    csrf: String,
    t: T,
    nav: Vec<NavLink>,
    handle: String,
    display_name: String,
    state: String,
    password: String,
    provider: String,
}

/// `GET /account`: the handle, the name, how the account signs in and its state.
pub(super) async fn overview(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let (c, user) = match own(&headers, &state, None).await {
        Ok(v) => v,
        Err(response) => return *response,
    };
    let handle = user.as_str().to_owned();
    let asked = handle.clone();
    let row = authn::blocking(&state, move |s| {
        s.auth
            .account_service()
            .and_then(|a| a.show_account(&asked, 0).ok().flatten())
    })
    .await
    .ok()
    .flatten();
    let Some(detail) = row else {
        return notice(
            &state,
            &c,
            StatusCode::INTERNAL_SERVER_ERROR,
            Notice::ServerError,
            Next::Home,
            Vec::new(),
        );
    };
    let row = detail.row;
    let tpl = OverviewTpl {
        user: c.user.clone(),
        csrf: c.csrf.clone(),
        t: c.t,
        nav: nav_for(&state, &c.t, &user, Page::Overview).await,
        handle,
        display_name: row.display_name,
        state: state_word(&c.t, row.disabled),
        password: yes_no(&c.t, row.has_password),
        provider: yes_no(&c.t, row.identities > 0),
    };
    render(&state, StatusCode::OK, &tpl, &c)
}

// ------------------------------------------------------------------------------------------------ the tokens page

/// How recent a sign-in must be to make a token, in seconds (RFC 014 Amendment 2, D 5; D-8): the session's `created_at` within 15 minutes. What
/// it proves, and no more: a sign-in happened in planeter in that time, which defeats a stolen old session cookie.
pub(super) const RECENT_SIGN_IN_SECS: u64 = 15 * 60;

/// Whether a session made at `created_at` is recent at `now`.
pub(super) fn is_recent(created_at: u64, now: u64) -> bool {
    now.saturating_sub(created_at) <= RECENT_SIGN_IN_SECS
}

const SCOPES: [(&str, ScopeAccess); 3] = [
    ("read-only", ScopeAccess::ReadOnly),
    ("write", ScopeAccess::Write),
    ("full", ScopeAccess::Full),
];

/// What the form held when it was sent (kept when a rule refuses, so that the person does not retype).
#[derive(Clone)]
struct Typed {
    name: String,
    scope: String,
    days: String,
}

impl Typed {
    fn fresh() -> Self {
        Typed {
            name: String::new(),
            scope: String::new(),
            days: TOKEN_DAYS_DEFAULT.to_string(),
        }
    }
}

struct TokenRow {
    id: String,
    name: String,
    scope: String,
    created: String,
    used: String,
    expires: String,
    revoke_label: String,
}

struct ScopeOption {
    value: &'static str,
    word: String,
    sentence: String,
    extra: Option<String>,
    checked: bool,
}

struct ErrorLine {
    target: &'static str,
    text: String,
}

struct Made {
    secret: String,
    summary: String,
    scope_sentence: String,
}

struct Kept {
    name: String,
    scope: String,
    days: String,
}

#[derive(Template)]
#[template(path = "tokens.html")]
struct TokensTpl {
    user: Option<Who>,
    csrf: String,
    t: T,
    nav: Vec<NavLink>,
    rows: Vec<TokenRow>,
    recent: bool,
    recent_sentence: String,
    recent_href: String,
    v: Typed,
    scopes: Vec<ScopeOption>,
    name_max: usize,
    days_max: u64,
    summary: Vec<ErrorLine>,
    top: Option<String>,
    error_name: Option<String>,
    error_scope: Option<String>,
    error_days: Option<String>,
    made: Option<Made>,
    kept: Option<Kept>,
}

/// What a rendering of the page carries besides the list.
#[derive(Default)]
struct View {
    typed: Option<Typed>,
    name: Option<String>,
    scope: Option<String>,
    days: Option<String>,
    top: Option<String>,
    made: Option<(String, String, u64, ScopeAccess)>,
    recent: bool,
    kept: bool,
    /// Seconds until the form may be used again (a refusal for too many uses): the `Retry-After` header says the same as the sentence.
    retry_after: Option<u64>,
}

/// The page, for the person's own list of tokens (read through the one function behind `planeter operator token list`).
async fn tokens_response(
    state: &AppState,
    c: &Ctx,
    user: &UserId,
    status: StatusCode,
    view: View,
) -> Response {
    let who = user.clone();
    let now = (state.now_unix)();
    let listed = authn::blocking(state, move |s| s.auth.list_live_tokens(&who, now)).await;
    let Ok(Ok(list)) = listed else {
        return notice(
            state,
            c,
            StatusCode::INTERNAL_SERVER_ERROR,
            Notice::ServerError,
            Next::Home,
            Vec::new(),
        );
    };
    let t = c.t;
    let rows: Vec<TokenRow> = list
        .iter()
        .map(|tok| TokenRow {
            id: tok.id.clone(),
            name: tok.name.clone(),
            scope: scope_word(&t, tok.scope.access),
            created: tok
                .created_at
                .map_or_else(|| t.get(Key::TokensNever), timefmt::date),
            used: tok.last_used_at.map_or_else(
                || t.get(Key::TokensNever),
                |at| {
                    t.msg(Key::TokensUsedAbout)
                        .with("time", timefmt::hour(at))
                        .text()
                },
            ),
            expires: tok
                .scope
                .expires_at
                .map_or_else(|| t.get(Key::TokensNever), timefmt::date),
            revoke_label: t.msg(Key::TokensRevokeNamed).with("name", &tok.name).text(),
        })
        .collect();
    let typed = view.typed.clone().unwrap_or_else(Typed::fresh);
    let scopes = SCOPES
        .iter()
        .map(|(value, access)| ScopeOption {
            value,
            word: scope_word(&t, *access),
            sentence: scope_sentence(&t, *access),
            extra: (*access == ScopeAccess::Full).then(|| t.get(Key::TokensScopeFullDeliver)),
            checked: typed.scope == *value,
        })
        .collect();
    let mut summary = Vec::new();
    for (target, text) in [
        ("t-name", &view.name),
        ("t-scope", &view.scope),
        ("t-days", &view.days),
    ] {
        if let Some(text) = text {
            summary.push(ErrorLine {
                target,
                text: text.clone(),
            });
        }
    }
    let made = view.made.map(|(secret, name, expires, access)| Made {
        secret,
        summary: t
            .msg(Key::TokensMadeSummary)
            .with("name", name)
            .with("date", timefmt::date(expires))
            .text(),
        scope_sentence: scope_sentence(&t, access),
    });
    let kept = view.kept.then(|| Kept {
        name: typed.name.clone(),
        scope: SCOPES
            .iter()
            .find(|(v, _)| *v == typed.scope)
            .map_or_else(String::new, |(_, a)| scope_word(&t, *a)),
        days: typed.days.clone(),
    });
    let retry_after = view.retry_after;
    let tpl = TokensTpl {
        user: c.user.clone(),
        csrf: c.csrf.clone(),
        t,
        nav: nav_for(state, &t, user, Page::Tokens).await,
        rows,
        recent: view.recent,
        recent_sentence: t
            .msg(Key::TokensRecent)
            .with("minutes", RECENT_SIGN_IN_SECS / 60)
            .text(),
        recent_href: way_back::sign_in_address(Some(WayBack::AccountTokens)),
        v: typed,
        scopes,
        name_max: TOKEN_NAME_MAX,
        days_max: TOKEN_DAYS_MAX,
        summary,
        top: view.top,
        error_name: view.name,
        error_scope: view.scope,
        error_days: view.days,
        made,
        kept,
    };
    let mut resp = render(state, status, &tpl, c);
    // A refusal says when to try again in the header too, in the seconds the sentence rounds up to minutes.
    if let Some(wait) = retry_after {
        resp.headers_mut().insert(
            axum::http::header::RETRY_AFTER,
            wait.max(1).to_string().parse().expect("a number"),
        );
    }
    resp
}

/// Whether the form's CSRF field is the cookie's (the double submit every form of the server uses).
pub(super) fn csrf_ok(headers: &HeaderMap, field: &str) -> bool {
    let cookie = get_cookie(headers, CSRF_COOKIE).unwrap_or_default();
    !cookie.is_empty() && tokens_match(&cookie, field)
}

/// `GET /account/tokens`: the list; the form when the sign-in is recent, else the sentence and the way to sign in again.
pub(super) async fn tokens_page(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let (c, user) = match own(&headers, &state, Some(WayBack::AccountTokens)).await {
        Ok(v) => v,
        Err(response) => return *response,
    };
    let now = (state.now_unix)();
    let recent = authn::session_created_at(&headers, &state)
        .await
        .is_some_and(|created| is_recent(created, now));
    tokens_response(
        &state,
        &c,
        &user,
        StatusCode::OK,
        View {
            recent,
            ..View::default()
        },
    )
    .await
}

#[derive(serde::Deserialize)]
pub(super) struct CreateForm {
    csrf: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    scope: String,
    #[serde(default)]
    days: String,
}

#[derive(serde::Deserialize)]
pub(super) struct RevokeForm {
    csrf: String,
}

/// `POST /account/tokens`: make a token. The token is shown **in this response** (no redirect, no address that shows it again).
pub(super) async fn create_submit(
    State(state): State<AppState>,
    headers: HeaderMap,
    form: Result<Form<CreateForm>, FormRejection>,
) -> Response {
    let (c, user) = match own(&headers, &state, Some(WayBack::AccountTokens)).await {
        Ok(v) => v,
        Err(response) => return *response,
    };
    let Ok(Form(f)) = form else {
        return notice(
            &state,
            &c,
            StatusCode::UNPROCESSABLE_ENTITY,
            Notice::FormIncomplete,
            Next::Home,
            Vec::new(),
        );
    };
    if !csrf_ok(&headers, &f.csrf) {
        return notice(
            &state,
            &c,
            StatusCode::FORBIDDEN,
            Notice::CsrfFailed,
            Next::Home,
            Vec::new(),
        );
    }
    let typed = Typed {
        name: f.name.clone(),
        scope: f.scope.clone(),
        days: f.days.clone(),
    };
    let now = (state.now_unix)();
    let handle = user.as_str().to_owned();
    // At most 10 uses of this form per account per hour, **a refused one included**: a form that fails is an attempt.
    let asked = handle.clone();
    let allowed = authn::blocking(&state, move |s| {
        s.auth
            .account_service()
            .map(|a| a.allow_token_creation(&asked, now))
    })
    .await;
    match allowed {
        Ok(Some(Ok(()))) => {}
        Ok(Some(Err(wait))) => {
            let minutes = wait.div_ceil(60).max(1);
            return tokens_response(
                &state,
                &c,
                &user,
                StatusCode::TOO_MANY_REQUESTS,
                View {
                    typed: Some(typed),
                    top: Some(
                        c.t.msg(Key::TokensErrorRate)
                            .with("max", TOKEN_CREATIONS_PER_HOUR)
                            .with("count", minutes)
                            .text(),
                    ),
                    retry_after: Some(wait),
                    recent: authn::session_created_at(&headers, &state)
                        .await
                        .is_some_and(|created| is_recent(created, now)),
                    ..View::default()
                },
            )
            .await;
        }
        _ => {
            return notice(
                &state,
                &c,
                StatusCode::INTERNAL_SERVER_ERROR,
                Notice::ServerError,
                Next::Home,
                Vec::new(),
            );
        }
    }
    // A recent sign-in, **checked again here**: the clock moves between the page and the form. Nothing is changed when it is not.
    let recent = authn::session_created_at(&headers, &state)
        .await
        .is_some_and(|created| is_recent(created, now));
    // The sign-in this form is made from, by the hash a store keeps of it: **the store checks it again in the transaction that makes the
    // token** (the sign-in can end between this check and that transaction: a sign-out in another tab, a password change, a disable).
    let session_hash = authn::current_session(&headers, &state)
        .await
        .map(|(_, hash)| hash);
    let (true, Some(session_hash)) = (recent, session_hash) else {
        return not_recent(&state, &c, &user, typed).await;
    };
    let t = c.t;
    let mut view = View {
        typed: Some(typed.clone()),
        recent: true,
        ..View::default()
    };
    let access = SCOPES
        .iter()
        .find(|(v, _)| *v == typed.scope)
        .map(|(_, a)| *a);
    if access.is_none() {
        view.scope = Some(t.get(Key::TokensErrorScope));
    }
    let days = typed
        .days
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|d| (1..=TOKEN_DAYS_MAX).contains(d));
    if days.is_none() {
        view.days = Some(
            t.msg(Key::TokensErrorDays)
                .with("min", 1)
                .with("max", TOKEN_DAYS_MAX)
                .text(),
        );
    }
    let (Some(access), Some(days)) = (access, days) else {
        // The name is checked by the same rules too, so that every error of the form is said at once.
        view.name = name_error(&t, &typed.name);
        return tokens_response(&state, &c, &user, StatusCode::UNPROCESSABLE_ENTITY, view).await;
    };
    let expires = now + days * 86_400;
    let (who, name) = (handle.clone(), typed.name.clone());
    // The page's own rule, as a fact for the store: the sign-in must have been made at or after this time (`is_recent`, said the other way).
    let not_before = now.saturating_sub(RECENT_SIGN_IN_SECS);
    let made = authn::blocking(&state, move |s| {
        let service = s.auth.account_service()?;
        let secret = mint_token();
        let spec = TokenSpec {
            handle: &who,
            hash: s.auth.hash_token(&secret),
            name: &name,
            access,
            repos: &[],
            expires_at: expires,
            from_session: Some(planeter_auth::SessionCheck {
                id_hash: &session_hash,
                not_before,
            }),
        };
        Some(
            service
                .create_token_for(spec, EventBy::SelfService, now)
                .map(|_| secret),
        )
    })
    .await;
    match made {
        Ok(Some(Ok(secret))) => {
            view.typed = None;
            view.made = Some((secret, typed.name, expires, access));
            tokens_response(&state, &c, &user, StatusCode::OK, view).await
        }
        // The sign-in ended (or went stale) between the check above and the transaction: the answer of a sign-in that is not recent.
        Ok(Some(Err(AccountError::SessionEnded))) => not_recent(&state, &c, &user, typed).await,
        Ok(Some(Err(AccountError::Token(e)))) => {
            match e {
                TokenError::NameTaken => view.name = Some(t.get(Key::TokenErrorNameTaken)),
                TokenError::NameEmpty | TokenError::NameTooLong | TokenError::NameUnsafe => {
                    view.name = name_error(&t, &typed.name);
                }
                TokenError::TooMany => {
                    view.top = Some(
                        t.msg(Key::TokensErrorTooMany)
                            .with("max", TOKENS_MAX)
                            .text(),
                    );
                }
                _ => {
                    view.days = Some(
                        t.msg(Key::TokensErrorDays)
                            .with("min", 1)
                            .with("max", TOKEN_DAYS_MAX)
                            .text(),
                    );
                }
            }
            tokens_response(&state, &c, &user, StatusCode::UNPROCESSABLE_ENTITY, view).await
        }
        _ => notice(
            &state,
            &c,
            StatusCode::INTERNAL_SERVER_ERROR,
            Notice::ServerError,
            Next::Home,
            Vec::new(),
        ),
    }
}

/// The answer to a form made from a sign-in that is not recent (or is no longer there): the page again, with what was typed kept, and the way
/// to sign in again. **The one answer, wherever the sign-in was found wanting** (the page's own check or the store's, in the transaction).
async fn not_recent(state: &AppState, c: &Ctx, user: &UserId, typed: Typed) -> Response {
    tokens_response(
        state,
        c,
        user,
        StatusCode::FORBIDDEN,
        View {
            typed: Some(typed),
            kept: true,
            recent: false,
            ..View::default()
        },
    )
    .await
}

/// The sentence for a name the rules refuse (the rules of `check_new_token`, the function the operator's command uses), or `None` for a name they accept.
fn name_error(t: &T, name: &str) -> Option<String> {
    use planeter_auth::{NewToken, TokenHash, check_new_token};
    use planeter_core::{RepoScope, Scope};
    let probe = NewToken {
        hash: TokenHash(String::new()),
        user: UserId::new(""),
        name: name.to_owned(),
        scope: Scope {
            access: ScopeAccess::ReadOnly,
            repos: RepoScope::All,
            expires_at: Some(1),
        },
    };
    // The expiry of the probe is in the future of `0`: only the name is under test.
    match check_new_token(&probe, 0) {
        Err(TokenError::NameEmpty) => Some(
            t.msg(Key::TokensErrorNameEmpty)
                .with("max", TOKEN_NAME_MAX)
                .text(),
        ),
        Err(TokenError::NameTooLong) => Some(
            t.msg(Key::TokensErrorNameLong)
                .with("max", TOKEN_NAME_MAX)
                .text(),
        ),
        Err(TokenError::NameUnsafe) => Some(t.get(Key::TokensErrorNameUnsafe)),
        _ => None,
    }
}

/// `POST /account/tokens/{id}/revoke`: revoke one of the person's own tokens by its **public id** (which cannot be used as a credential). The
/// token of **another account, an expired one and an unknown one** are answered exactly as the token that was revoked is: nothing tells them apart, and
/// nothing was changed.
pub(super) async fn revoke_submit(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    form: Result<Form<RevokeForm>, FormRejection>,
) -> Response {
    let (c, user) = match own(&headers, &state, Some(WayBack::AccountTokens)).await {
        Ok(v) => v,
        Err(response) => return *response,
    };
    let Ok(Form(f)) = form else {
        return notice(
            &state,
            &c,
            StatusCode::UNPROCESSABLE_ENTITY,
            Notice::FormIncomplete,
            Next::Home,
            Vec::new(),
        );
    };
    if !csrf_ok(&headers, &f.csrf) {
        return notice(
            &state,
            &c,
            StatusCode::FORBIDDEN,
            Notice::CsrfFailed,
            Next::Home,
            Vec::new(),
        );
    }
    let now = (state.now_unix)();
    let handle = user.as_str().to_owned();
    let done = authn::blocking(&state, move |s| {
        let me = UserId::new(&handle);
        // Only a token that is **the person's own and has not expired** is revoked: any other id (another account's, an expired token's, a made-up
        // one) is not looked for further and is answered the same.
        let own_live = s
            .auth
            .list_live_tokens(&me, now)
            .map(|list| list.iter().any(|t| t.id == id))
            .unwrap_or(false);
        if !own_live {
            return Some(());
        }
        let service = s.auth.account_service()?;
        // A token that was revoked a moment ago by another request is answered as one that was revoked now; any other failure is the server's.
        match service.revoke_token_of(&handle, &id, EventBy::SelfService, now) {
            Ok(_) | Err(AccountError::NoSuchToken) => Some(()),
            Err(_) => None,
        }
    })
    .await;
    match done {
        Ok(Some(())) => redirect(
            &state,
            "/account/tokens",
            c.set_csrf.iter().cloned().collect(),
        ),
        _ => notice(
            &state,
            &c,
            StatusCode::INTERNAL_SERVER_ERROR,
            Notice::ServerError,
            Next::Home,
            Vec::new(),
        ),
    }
}
