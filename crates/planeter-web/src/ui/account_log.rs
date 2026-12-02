//! The log page of a person's own account (RFC 014 D-7; the handoff `account-pages-rest-handoff-v1`, decision 4): `/account/log`.
//!
//! The newest **50** events of the account, newest first, each as **the one sentence `render_event` writes** (the same function the operator's
//! commands use, in the reader's language), with its date and who did it in words. No script, no paging: 50 is the whole page, and one sentence says
//! that older events are kept and the operator can read them. An event whose stored detail cannot be read is the plain sentence of its kind, never
//! raw text (`render_event`'s own rule). **No secret, no id, no address, ever**: an event holds data and never those (see `planeter_auth::events`),
//! and the page shows what `render_event` makes of that data and nothing else of the row.

use askama::Template;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use planeter_auth::OWN_LOG_EVENTS;

use super::account_pages::{NavLink, Page, nav_for, own};
use super::{Next, Notice, Who, notice, render};
use crate::account_events::{by_word, render_event};
use crate::api::AppState;
use crate::authn;
use crate::catalog::{Key, T};
use crate::timefmt;

struct Row {
    when: String,
    what: String,
    who: String,
}

#[derive(Template)]
#[template(path = "log.html")]
struct LogTpl {
    user: Option<Who>,
    csrf: String,
    t: T,
    nav: Vec<NavLink>,
    rows: Vec<Row>,
    /// Exactly the page's whole: there may be older events.
    older: bool,
    max: usize,
}

/// `GET /account/log`: the person's own log.
pub(super) async fn log_page(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let (c, user) = match own(&headers, &state, None).await {
        Ok(v) => v,
        Err(response) => return *response,
    };
    let handle = user.as_str().to_owned();
    let read = authn::blocking(&state, move |s| {
        s.auth
            .account_service()
            .map(|service| service.recent_events(&handle))
    })
    .await;
    let Ok(Some(Ok(events))) = read else {
        return notice(
            &state,
            &c,
            StatusCode::INTERNAL_SERVER_ERROR,
            Notice::ServerError,
            Next::Home,
            Vec::new(),
        );
    };
    let t = c.t;
    let older = events.len() >= OWN_LOG_EVENTS;
    let rows = events
        .iter()
        .map(|e| Row {
            when: timefmt::minute(e.at),
            what: render_event(&t, e),
            who: by_word(&t, e.by),
        })
        .collect();
    let tpl = LogTpl {
        user: c.user.clone(),
        csrf: c.csrf.clone(),
        nav: nav_for(&state, &t, &user, Page::Log).await,
        t,
        rows,
        older,
        max: OWN_LOG_EVENTS,
    };
    render(&state, StatusCode::OK, &tpl, &c)
}
