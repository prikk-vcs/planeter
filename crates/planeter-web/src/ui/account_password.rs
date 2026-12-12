//! The password page of a person's own account (RFC 014 D-9; the handoff `account-pages-rest-handoff-v1`, decisions 1 and 2): `/account/password`.
//!
//! A person changes the password they sign in with. Three fields (the current one, the new one, the new one again), no script, paste is not
//! blocked. **The current password is verified by the sign-in's own verification** (`Authenticator::verify_password`: constant work, on the
//! blocking pool, through the auth gate: IS-24, IS-31); the new one is checked by `check_new_password`, the function `planeter operator account
//! set-password` uses; the change is `AccountService::change_password`, made only while the account is as it was verified (IS-117), which ends **every other** sign-in of the account in the same
//! transaction and **keeps the one making the change**. No recent sign-in is needed: the current password is the proof.
//!
//! **A wrong current password does not feed the sign-in's throttle** (`login_throttle`, which locks an account's *sign-in* after consecutive
//! failures). The page is reached only by a signed-in session, so the form's own limit (10 uses an hour per account, a refused one counted, `429`
//! with `Retry-After`) bounds guessing by a thief of a session, and feeding the sign-in throttle would let a stolen session lock the real person
//! out of signing in. A test shows that ten wrong current passwords leave the sign-in open.
//!
//! The route answers when it does not apply (local passwords off; an account with no password) with a plain page (200) and one sentence, never a
//! 404: a person with a bookmark must not be confused. Nothing is changed then, whatever a POST carries.

use askama::Template;
use axum::extract::rejection::FormRejection;
use axum::extract::{Form, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use planeter_auth::password::{PASSWORD_MAX, PASSWORD_MIN, PasswordError, check_new_password};
use planeter_auth::{AuthError, PASSWORD_FORM_USES_PER_HOUR};
use planeter_store::UserId;

use super::account_pages::{NavLink, Page, csrf_ok, nav_for, own, password_applies};
use super::{Ctx, Next, Notice, Who, busy_page, notice, render};
use crate::api::AppState;
use crate::authn;
use crate::catalog::{Key, T};
use crate::gate::GateError;

struct ErrorLine {
    target: &'static str,
    text: String,
}

#[derive(Template)]
#[template(path = "password.html")]
struct PasswordTpl {
    user: Option<Who>,
    csrf: String,
    t: T,
    nav: Vec<NavLink>,
    min: usize,
    max: usize,
    /// The one sentence of a page that does not apply: nothing else is shown.
    not_applicable: Option<String>,
    /// The result of a change that was made.
    done: Option<String>,
    summary: Vec<ErrorLine>,
    top: Option<String>,
    error_current: Option<String>,
    error_new: Option<String>,
    error_again: Option<String>,
}

/// What a rendering carries besides the form.
#[derive(Default)]
struct View {
    not_applicable: Option<String>,
    done: Option<String>,
    top: Option<String>,
    current: Option<String>,
    new: Option<String>,
    again: Option<String>,
    /// Seconds until the form may be used again (a refusal for too many uses): the `Retry-After` header says the same as the sentence.
    retry_after: Option<u64>,
}

async fn respond(
    state: &AppState,
    c: &Ctx,
    user: &UserId,
    status: StatusCode,
    view: View,
) -> Response {
    let mut summary = Vec::new();
    for (target, text) in [
        ("p-current", &view.current),
        ("p-new", &view.new),
        ("p-again", &view.again),
    ] {
        if let Some(text) = text {
            summary.push(ErrorLine {
                target,
                text: text.clone(),
            });
        }
    }
    let retry_after = view.retry_after;
    let tpl = PasswordTpl {
        user: c.user.clone(),
        csrf: c.csrf.clone(),
        t: c.t,
        nav: nav_for(state, &c.t, user, Page::Password).await,
        min: PASSWORD_MIN,
        max: PASSWORD_MAX,
        not_applicable: view.not_applicable,
        done: view.done,
        summary,
        top: view.top,
        error_current: view.current,
        error_new: view.new,
        error_again: view.again,
    };
    let mut resp = render(state, status, &tpl, c);
    if let Some(wait) = retry_after {
        resp.headers_mut().insert(
            axum::http::header::RETRY_AFTER,
            wait.max(1).to_string().parse().expect("a number"),
        );
    }
    resp
}

/// The plain page of a password that does not apply, **or `None` when it does** (the sentence says which of the two reasons).
async fn not_applicable(state: &AppState, c: &Ctx, user: &UserId) -> Option<String> {
    if !authn::local_passwords(state) {
        return Some(c.t.get(Key::PasswordNaOff));
    }
    if !password_applies(state, user).await {
        return Some(c.t.get(Key::PasswordNaNone));
    }
    None
}

#[derive(serde::Deserialize)]
pub(super) struct ChangeForm {
    csrf: String,
    #[serde(default)]
    current: String,
    #[serde(default)]
    new: String,
    #[serde(default)]
    again: String,
}

/// `GET /account/password`: the form, or the one sentence of why there is no password to change here.
pub(super) async fn password_page(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let (c, user) = match own(&headers, &state, None).await {
        Ok(v) => v,
        Err(response) => return *response,
    };
    let view = View {
        not_applicable: not_applicable(&state, &c, &user).await,
        ..View::default()
    };
    respond(&state, &c, &user, StatusCode::OK, view).await
}

/// The sentence for a new password the rules refuse (`check_new_password`, the function the operator's command uses).
fn rule_error(t: &T, e: PasswordError) -> String {
    match e {
        PasswordError::TooShort => t
            .msg(Key::PasswordErrorShort)
            .with("min", PASSWORD_MIN)
            .text(),
        PasswordError::TooLong => t
            .msg(Key::PasswordErrorLong)
            .with("max", PASSWORD_MAX)
            .text(),
        PasswordError::IsHandle => t.get(Key::PasswordErrorHandle),
        PasswordError::TooCommon => t.get(Key::PasswordErrorCommon),
    }
}

/// What the one gated job found.
enum Verdict {
    /// The current password is not the account's.
    Wrong,
    /// The current password is right, and the form was refused for what it says about the new one: nothing was changed.
    Refused,
    /// Changed; this many other sign-ins ended.
    Changed(usize),
    /// The store could not say, or could not write.
    Failed,
}

/// `POST /account/password`: change it.
pub(super) async fn password_submit(
    State(state): State<AppState>,
    headers: HeaderMap,
    form: Result<Form<ChangeForm>, FormRejection>,
) -> Response {
    let (c, user) = match own(&headers, &state, None).await {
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
    // A password that does not apply is the plain page whatever the form says, and nothing is changed or counted.
    if let Some(sentence) = not_applicable(&state, &c, &user).await {
        let view = View {
            not_applicable: Some(sentence),
            ..View::default()
        };
        return respond(&state, &c, &user, StatusCode::OK, view).await;
    }
    let now = (state.now_unix)();
    let handle = user.as_str().to_owned();
    // At most 10 uses of this form per account per hour, **a refused one included**. Not the sign-in's throttle (see the module documentation).
    let asked = handle.clone();
    let allowed = authn::blocking(&state, move |s| {
        s.auth
            .account_service()
            .map(|a| a.allow_password_form(&asked, now))
    })
    .await;
    match allowed {
        Ok(Some(Ok(()))) => {}
        Ok(Some(Err(wait))) => {
            let minutes = wait.div_ceil(60).max(1);
            let view = View {
                top: Some(
                    c.t.msg(Key::PasswordErrorRate)
                        .with("max", PASSWORD_FORM_USES_PER_HOUR)
                        .n(minutes)
                        .text(),
                ),
                retry_after: Some(wait),
                ..View::default()
            };
            return respond(&state, &c, &user, StatusCode::TOO_MANY_REQUESTS, view).await;
        }
        _ => return server_error(&state, &c),
    }
    // The rules of the new password and the equality of the two, said at once with whatever else is wrong.
    let t = c.t;
    let mut view = View::default();
    let checked = check_new_password(&f.new, &handle);
    let new_ok = match &checked {
        Ok(_) => true,
        Err(e) => {
            view.new = Some(rule_error(&t, *e));
            false
        }
    };
    if f.new != f.again {
        view.again = Some(t.get(Key::PasswordErrorDiffer));
    }
    let proceed = new_ok && f.new == f.again;
    // The current password is verified **always** (with the sign-in's own verification, through the auth gate), so that what the form says
    // about the new one does not decide whether the work is done; it is changed only when everything is right.
    let (who, current) = (handle.clone(), f.current.clone());
    let keep = authn::current_session(&headers, &state)
        .await
        .map(|(_, hash)| hash);
    let new_password = checked.ok();
    let job = authn::blocking_gated(&state, move |s| {
        let proof = match s.auth.verify_password(&who, &current) {
            Ok(proof) => proof,
            Err(AuthError::BadCredentials) => return Verdict::Wrong,
            Err(_) => return Verdict::Failed,
        };
        let (true, Some(new_password), Some(keep)) = (proceed, new_password, keep) else {
            return Verdict::Refused;
        };
        match s.auth.account_service() {
            Some(service) => match service.change_password(&proof, &new_password, now, Some(&keep))
            {
                Ok(Some(n)) => Verdict::Changed(n),
                // The password was set again, or the account disabled, after the current one was verified: it is not right now.
                Ok(None) => Verdict::Wrong,
                Err(_) => Verdict::Failed,
            },
            None => Verdict::Failed,
        }
    })
    .await;
    let verdict = match job {
        Ok(v) => v,
        Err(GateError::Busy) => {
            let wait = state.auth_gate.wait().as_secs().max(1);
            return busy_page(&state, &c, "/account/password", wait);
        }
        Err(GateError::Aborted) => return server_error(&state, &c),
    };
    match verdict {
        Verdict::Changed(n) => {
            let view = View {
                done: Some(t.msg(Key::PasswordDone).n(n as u64).text()),
                ..View::default()
            };
            respond(&state, &c, &user, StatusCode::OK, view).await
        }
        Verdict::Wrong => {
            view.current = Some(t.get(Key::PasswordErrorCurrent));
            respond(&state, &c, &user, StatusCode::UNPROCESSABLE_ENTITY, view).await
        }
        Verdict::Refused => {
            respond(&state, &c, &user, StatusCode::UNPROCESSABLE_ENTITY, view).await
        }
        Verdict::Failed => server_error(&state, &c),
    }
}

fn server_error(state: &AppState, c: &Ctx) -> Response {
    notice(
        state,
        c,
        StatusCode::INTERNAL_SERVER_ERROR,
        Notice::ServerError,
        Next::Home,
        Vec::new(),
    )
}
