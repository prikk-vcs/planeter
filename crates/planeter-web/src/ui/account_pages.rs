//! A person's own account (RFC 014 Amendment 2, D; D-8): the pages under `/account`, for the person signed in with a browser and for nobody
//! else.
//!
//! **One door, [`own`].** Every handler of this module starts with it. It finds the account from the **session** (never from the request: no
//! path, query or form field names an account), asks the one `authorize(ManageOwnAccount)` about that account, and answers the five ways of the
//! handoff: anonymous is sent to the sign-in page (and the page says nothing), a token of any scope is refused with the page that says these
//! pages are for a person signed in with a browser, a disabled account's session is gone (so it is anonymous), and the person's own session
//! gets the page. The CSRF check of a form is the handler's next step ([`csrf_ok`]).

use askama::Template;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use planeter_core::{AccessContext, AccountResource, Action, Decision, Resource, authorize};
use planeter_store::UserId;

use super::{Ctx, Next, Notice, Who, ctx, notice, redirect, render};
use crate::account_words::{state_word, yes_no};
use crate::api::AppState;
use crate::authn;
use crate::catalog::{Key, T};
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
}

/// The navigation, the same on every account page, with the current one marked.
pub(super) fn nav(t: &T, current: Page) -> Vec<NavLink> {
    [(Page::Overview, "/account", Key::AccountNavOverview)]
        .into_iter()
        .map(|(page, href, label)| NavLink {
            href,
            label: t.get(label),
            current: page == current,
        })
        .collect()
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
        nav: nav(&c.t, Page::Overview),
        handle,
        display_name: row.display_name,
        state: state_word(&c.t, row.disabled),
        password: yes_no(&c.t, row.has_password),
        provider: yes_no(&c.t, row.identities > 0),
    };
    render(&state, StatusCode::OK, &tpl, &c)
}
