//! The sign-ins page of a person's own account (RFC 014 D-9; Amendment 2, A and D 6-9; the handoff `account-pages-rest-handoff-v1`, decision 3):
//! `/account/sessions`.
//!
//! The person sees their own sign-ins: **when each started, about when it was last used (to the hour), when it ends**, and which one is **this
//! one** (said in words, not only by colour), and ends **another** one (`End`) or **all the others** (`End all other sign-ins`, present only when
//! there is another). Signing in again is the undo, so there is no confirmation page. Nothing else is shown and nothing else is kept: **no
//! browser label, no address, no place**.
//!
//! **A word on the path.** `/account/sessions/{id}/end` names **a sign-in of the person** by its public handle (16 random bytes, never the cookie's
//! value and never a credential), scoped in the SQL statement itself to the person's account. It is **not an account's name**: no path under
//! `/account` has the handle of an account in it. A handle of another account, of a sign-in that has ended, an unknown one and the sign-in
//! that is asking are all answered **alike** (the redirect to the list) and change nothing.
//!
//! The current sign-in has no End button: signing out is the header's.

use askama::Template;
use axum::extract::rejection::FormRejection;
use axum::extract::{Form, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use planeter_auth::EventBy;
use planeter_store::UserId;

use super::account_pages::{NavLink, Page, csrf_ok, nav_for, own};
use super::{Next, Notice, Who, notice, redirect, render};
use crate::api::AppState;
use crate::authn;
use crate::catalog::{Key, T};
use crate::timefmt;

struct Row {
    started: String,
    used: String,
    ends: String,
    /// The current one: said in words, with no End button.
    this: bool,
    end_label: String,
    handle: String,
}

#[derive(Template)]
#[template(path = "sessions.html")]
struct SessionsTpl {
    user: Option<Who>,
    csrf: String,
    t: T,
    nav: Vec<NavLink>,
    rows: Vec<Row>,
    others: bool,
}

#[derive(serde::Deserialize)]
pub(super) struct EndForm {
    csrf: String,
}

/// `GET /account/sessions`: the person's own sign-ins, newest first (at most 50, the store's own bound).
pub(super) async fn sessions_page(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let (c, user) = match own(&headers, &state, None).await {
        Ok(v) => v,
        Err(response) => return *response,
    };
    let now = (state.now_unix)();
    let who = user.clone();
    let listed = authn::blocking(&state, move |s| s.sessions.list(&who, now)).await;
    let Ok(Ok(list)) = listed else {
        return server_error(&state, &c);
    };
    let this = authn::current_session(&headers, &state)
        .await
        .map(|(handle, _)| handle);
    let t = c.t;
    let rows: Vec<Row> = list
        .iter()
        .map(|s| {
            let started = timefmt::minute(s.created_at);
            Row {
                this: this.as_deref() == Some(s.handle.as_str()),
                used: t
                    .msg(Key::SigninsUsed)
                    .with("time", timefmt::hour(s.last_used_at))
                    .text(),
                ends: timefmt::minute(s.expires_at),
                end_label: t.msg(Key::SigninsEndNamed).with("time", &started).text(),
                started,
                handle: s.handle.clone(),
            }
        })
        .collect();
    let others = rows.iter().any(|r| !r.this);
    let tpl = SessionsTpl {
        user: c.user.clone(),
        csrf: c.csrf.clone(),
        t,
        nav: nav_for(&state, &t, &user, Page::SignIns).await,
        rows,
        others,
    };
    render(&state, StatusCode::OK, &tpl, &c)
}

fn server_error(state: &AppState, c: &super::Ctx) -> Response {
    notice(
        state,
        c,
        StatusCode::INTERNAL_SERVER_ERROR,
        Notice::ServerError,
        Next::Home,
        Vec::new(),
    )
}

/// The form of both `End` and `End all other sign-ins`: nothing but the CSRF field. The answer is always the list again.
async fn checked(
    headers: &HeaderMap,
    state: &AppState,
    form: Result<Form<EndForm>, FormRejection>,
) -> Result<(super::Ctx, UserId, String), Box<Response>> {
    let (c, user) = own(headers, state, None).await?;
    let Ok(Form(f)) = form else {
        return Err(Box::new(notice(
            state,
            &c,
            StatusCode::UNPROCESSABLE_ENTITY,
            Notice::FormIncomplete,
            Next::Home,
            Vec::new(),
        )));
    };
    if !csrf_ok(headers, &f.csrf) {
        return Err(Box::new(notice(
            state,
            &c,
            StatusCode::FORBIDDEN,
            Notice::CsrfFailed,
            Next::Home,
            Vec::new(),
        )));
    }
    // The sign-in that asks. Without one (it cannot be, `own` has just found it) nothing is ended: fail closed.
    let keep = authn::current_session(headers, state)
        .await
        .map(|(_, hash)| hash);
    match keep {
        Some(hash) => Ok((c, user, hash)),
        None => {
            let back = redirect(
                state,
                "/account/sessions",
                c.set_csrf.iter().cloned().collect(),
            );
            Err(Box::new(back))
        }
    }
}

/// `POST /account/sessions/{id}/end`: end **another** sign-in of the person, named by its public handle. Every handle that is not another live
/// sign-in of the person's own is answered as one that was (the list again) and changes nothing.
pub(super) async fn end_submit(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    form: Result<Form<EndForm>, FormRejection>,
) -> Response {
    let (c, user, keep) = match checked(&headers, &state, form).await {
        Ok(v) => v,
        Err(response) => return *response,
    };
    let now = (state.now_unix)();
    let handle = user.as_str().to_owned();
    // A handle is 22 characters; a longer one is not one, and is not looked for.
    let done = if id.len() > 64 {
        Some(false)
    } else {
        authn::blocking(&state, move |s| {
            s.auth.account_service().map(|service| {
                service
                    .end_session(&handle, &id, &keep, EventBy::SelfService, now)
                    .is_ok()
            })
        })
        .await
        .ok()
        .flatten()
    };
    match done {
        // Whether it ended, or was not there to end, the answer is the same; only a failure of the store is the server's.
        Some(true) | Some(false) => redirect(
            &state,
            "/account/sessions",
            c.set_csrf.iter().cloned().collect(),
        ),
        None => server_error(&state, &c),
    }
}

/// `POST /account/sessions/end-others`: end every sign-in of the person but this one.
pub(super) async fn end_others_submit(
    State(state): State<AppState>,
    headers: HeaderMap,
    form: Result<Form<EndForm>, FormRejection>,
) -> Response {
    let (c, user, keep) = match checked(&headers, &state, form).await {
        Ok(v) => v,
        Err(response) => return *response,
    };
    let now = (state.now_unix)();
    let handle = user.as_str().to_owned();
    let done = authn::blocking(&state, move |s| {
        s.auth
            .account_service()
            .map(|service| service.end_other_sessions(&handle, &keep, EventBy::SelfService, now))
    })
    .await;
    match done {
        Ok(Some(Ok(_))) => redirect(
            &state,
            "/account/sessions",
            c.set_csrf.iter().cloned().collect(),
        ),
        _ => server_error(&state, &c),
    }
}
