//! The password page of a person's own account (RFC 014 D-9; the handoff `account-pages-rest-handoff-v1`, decisions 1 and 2): `/account/password`.
//! The form in both languages; a wrong current password changes nothing; every rule of the new password said at once; a change keeps the sign-in
//! that made it and ends every other one (and none of another account's), writes its event, leaves the tokens alone; no recent sign-in is
//! needed; the CSRF check; the ten uses an hour (a refused one counted) with `429` and `Retry-After`; **a wrong current password does not
//! feed the sign-in's throttle**; the page that does not apply (passwords off, an account with none) is a plain page and never a 404; no password
//! comes back in any response. The real router over SQLite stores; no prikk.

#[path = "common/account_world.rs"]
mod account_world;

use account_world::{
    Caller, NOW, World, request, send, sign_in, token_secret, world, world_passwords_off,
};
use planeter_auth::{AccountEventKind, AccountEventStore, AccountStore, EventBy, SessionStore};
use planeter_store::UserId;

const NEW: &str = "a-new-password-of-the-person-7";

fn form(current: &str, new: &str, again: &str) -> String {
    format!(
        "csrf={}&current={}&new={}&again={}",
        account_world::CSRF,
        enc(current),
        enc(new),
        enc(again)
    )
}

/// Percent-encoding of what a form field carries (enough for the tests' passwords).
fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

async fn post(w: &World, who: &Caller, body: &str, lang: &str) -> account_world::Reply {
    send(
        w,
        request("POST", "/account/password", who, Some(body), Some(lang)),
    )
    .await
}

async fn get(w: &World, who: &Caller, lang: &str) -> account_world::Reply {
    send(
        w,
        request("GET", "/account/password", who, None, Some(lang)),
    )
    .await
}

fn stored(w: &World, user: &str) -> String {
    w.accounts
        .get(&UserId::new(user))
        .unwrap()
        .unwrap()
        .password
        .map(|p| p.0)
        .unwrap_or_default()
}

fn events(w: &World, user: &str) -> Vec<(AccountEventKind, EventBy, String)> {
    planeter_store_sqlite::SqliteAccountEventStore::new(w.db.clone())
        .unwrap()
        .all(user)
        .unwrap()
        .into_iter()
        .map(|e| (e.kind, e.by, e.detail))
        .collect()
}

fn live(w: &World, cookie: &str) -> bool {
    w.sessions
        .get(&planeter_auth::SessionId(cookie.to_owned()), NOW)
        .unwrap()
        .is_some()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_form_has_three_labelled_fields_in_both_languages_and_blocks_nothing() {
    let w = world("password-page-form");
    let alice = Caller::Session(sign_in(&w, "alice"));
    for (lang, h1, current, new, again, submit) in [
        (
            "en",
            "Password",
            "Current password",
            "New password",
            "New password again",
            "Change the password",
        ),
        (
            "ja",
            "パスワード",
            "現在のパスワード",
            "新しいパスワード",
            "新しいパスワード（もう一度）",
            "パスワードを変更する",
        ),
    ] {
        let r = get(&w, &alice, lang).await;
        assert_eq!(r.status.as_u16(), 200, "{lang}");
        assert_eq!(r.body.matches("<h1").count(), 1, "one h1 ({lang})");
        assert!(r.body.contains(&format!("<h1>{h1}</h1>")), "{lang}");
        for (id, label) in [("p-current", current), ("p-new", new), ("p-again", again)] {
            assert!(
                r.body
                    .contains(&format!("<label for=\"{id}\">{label}</label>")),
                "{lang}: {id} has its label"
            );
        }
        assert!(r.body.contains("id=\"p-current\" name=\"current\" type=\"password\" autocomplete=\"current-password\""), "{lang}");
        assert!(
            r.body.contains(
                "id=\"p-new\" name=\"new\" type=\"password\" autocomplete=\"new-password\""
            ),
            "{lang}"
        );
        assert!(
            r.body.contains(
                "id=\"p-again\" name=\"again\" type=\"password\" autocomplete=\"new-password\""
            ),
            "{lang}"
        );
        assert!(r.body.contains(&format!(">{submit}</button>")), "{lang}");
        assert!(r.body.contains("name=\"csrf\""), "{lang}: the CSRF field");
        // Paste is not blocked, no script, nothing that stops a password manager.
        for banned in [
            "<script",
            "onpaste",
            "oncopy",
            "ondrop",
            "autocomplete=\"off\"",
            "readonly",
        ] {
            assert!(!r.body.contains(banned), "{lang}: {banned}");
        }
        assert!(
            r.body.contains("12") && r.body.contains("128"),
            "{lang}: the rule's numbers are said"
        );
        assert!(r.body.contains("aria-current=\"page\""), "{lang}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wrong_current_password_changes_nothing_and_says_so() {
    let w = world("password-page-wrong-current");
    let session = sign_in(&w, "alice");
    let other = sign_in(&w, "alice");
    let before = (stored(&w, "alice"), events(&w, "alice"));
    for (lang, sentence) in [
        ("en", "The current password is not right."),
        ("ja", "現在のパスワードが違います。"),
    ] {
        let r = post(
            &w,
            &Caller::Session(session.clone()),
            &form("not-the-password", NEW, NEW),
            lang,
        )
        .await;
        assert_eq!(r.status.as_u16(), 422, "{lang}");
        assert!(r.body.contains(sentence), "{lang}: {}", r.body);
        assert!(
            r.body.contains("role=\"alert\""),
            "{lang}: an error summary"
        );
        assert!(
            r.body.contains("href=\"#p-current\""),
            "{lang}: the summary links to the field"
        );
    }
    assert_eq!(
        (stored(&w, "alice"), events(&w, "alice")),
        before,
        "nothing was written"
    );
    assert!(live(&w, &session) && live(&w, &other), "no sign-in ended");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_error_of_the_form_is_said_at_once_and_nothing_is_changed() {
    let w = world("password-page-rules");
    let session = Caller::Session(sign_in(&w, "alice"));
    let before = (stored(&w, "alice"), events(&w, "alice"));
    // (the new password, the again, the sentence in English that must be there)
    let long = "x".repeat(129);
    let cases: Vec<(&str, String, String, &str)> = vec![
        (
            "short",
            "short-pw-1".into(),
            "short-pw-1".into(),
            "too short. Use at least 12 characters.",
        ),
        (
            "long",
            long.clone(),
            long.clone(),
            "too long. Use at most 128 characters.",
        ),
        (
            "common",
            "1qaz2wsx3edc".into(),
            "1qaz2wsx3edc".into(),
            "one of the most common passwords",
        ),
        (
            "differ",
            NEW.into(),
            format!("{NEW}x"),
            "The two new passwords are not the same.",
        ),
    ];
    for (name, new, again, sentence) in cases {
        let r = post(&w, &session, &form("pw", &new, &again), "en").await;
        assert_eq!(r.status.as_u16(), 422, "{name}");
        assert!(r.body.contains(sentence), "{name}: {}", r.body);
        assert!(
            !r.body.contains("The current password is not right."),
            "{name}: the current one was right"
        );
    }
    // The new password equal to the handle (a handle of 12 or more characters is needed: that account is made for it).
    use planeter_auth::{Account, PasswordHasher as _};
    w.accounts
        .upsert(Account::local(
            "alice-the-person",
            "Alice",
            Some(account_world::Plain.hash("pw")),
        ))
        .unwrap();
    let handle_session = Caller::Session(
        w.sessions
            .create(UserId::new("alice-the-person"), NOW, NOW + 3600)
            .unwrap()
            .id
            .0,
    );
    let r = post(
        &w,
        &handle_session,
        &form("pw", "Alice-The-Person", "Alice-The-Person"),
        "en",
    )
    .await;
    assert_eq!(r.status.as_u16(), 422);
    assert!(r.body.contains("the same as your username"), "{}", r.body);
    // Everything wrong at once: the three fields each say theirs.
    let r = post(&w, &session, &form("wrong", "short", "different"), "en").await;
    assert_eq!(r.status.as_u16(), 422);
    for sentence in [
        "The current password is not right.",
        "The new password is too short.",
        "The two new passwords are not the same.",
    ] {
        assert!(r.body.contains(sentence), "{sentence}");
    }
    assert_eq!(
        r.body.matches("<li><a href=\"#p-").count(),
        3,
        "three lines in the summary"
    );
    assert_eq!(
        (stored(&w, "alice"), events(&w, "alice")),
        before,
        "nothing was written"
    );
    // A password in Japanese is counted in characters (12 of them pass, 11 do not).
    let ja12 = "あ".repeat(6) + &"い".repeat(6);
    let ja11 = "あ".repeat(11);
    assert_eq!(
        post(&w, &session, &form("pw", &ja11, &ja11), "ja")
            .await
            .status
            .as_u16(),
        422
    );
    assert_eq!(
        post(&w, &session, &form("pw", &ja12, &ja12), "ja")
            .await
            .status
            .as_u16(),
        200
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_keeps_this_sign_in_ends_the_others_and_leaves_tokens_and_other_accounts_alone() {
    let w = world("password-page-change");
    let mine = sign_in(&w, "alice");
    let other1 = sign_in(&w, "alice");
    let other2 = sign_in(&w, "alice");
    let bobs = sign_in(&w, "bob");
    let r = post(
        &w,
        &Caller::Session(mine.clone()),
        &form("pw", NEW, NEW),
        "en",
    )
    .await;
    assert_eq!(r.status.as_u16(), 200, "{}", r.body);
    assert!(
        r.body.contains(
            "Your password was changed. 2 other sign-ins ended. Your tokens are not touched."
        ),
        "{}",
        r.body
    );
    // The stored hash is the new password's, and the old one is gone.
    assert_eq!(stored(&w, "alice"), format!("h:{NEW}"));
    assert!(live(&w, &mine), "the sign-in that changed it stays");
    assert!(
        !live(&w, &other1) && !live(&w, &other2),
        "every other one ends"
    );
    assert!(live(&w, &bobs), "another account's sign-in is not touched");
    // The sign-in that stays still opens the person's pages; an ended one is sent to sign in.
    assert_eq!(
        get(&w, &Caller::Session(mine.clone()), "en")
            .await
            .status
            .as_u16(),
        200
    );
    let gone = get(&w, &Caller::Session(other1), "en").await;
    assert_eq!(gone.status.as_u16(), 303);
    assert!(gone.header("location").unwrap().starts_with("/login"));
    // Tokens are not touched: a token still authenticates (it is refused these pages with 403, not treated as nobody with 303).
    let token = get(&w, &Caller::Token(token_secret("alice", "full")), "en").await;
    assert_eq!(token.status.as_u16(), 403, "the token still works");
    // The event: by the person, with the count.
    let last = events(&w, "alice").pop().unwrap();
    assert_eq!(
        last,
        (
            AccountEventKind::PasswordChanged,
            EventBy::SelfService,
            "2".to_owned()
        )
    );
    // The new password signs in, the old does not (the sign-in's own form).
    let login = |password: &str| {
        request(
            "POST",
            "/login",
            &Caller::Anonymous,
            Some(&format!(
                "csrf={}&username=alice&password={}",
                account_world::CSRF,
                enc(password)
            )),
            Some("en"),
        )
    };
    assert_eq!(send(&w, login("pw")).await.status.as_u16(), 401);
    assert_eq!(send(&w, login(NEW)).await.status.as_u16(), 303);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_result_says_none_ended_when_there_is_no_other_sign_in_and_speaks_japanese() {
    let w = world("password-page-result");
    let mine = Caller::Session(sign_in(&w, "alice"));
    let r = post(&w, &mine, &form("pw", NEW, NEW), "ja").await;
    assert_eq!(r.status.as_u16(), 200, "{}", r.body);
    assert!(
        r.body.contains("パスワードを変更しました。ほかのログイン中の状態 0 件が終わりました。トークンには手を加えていません。"),
        "{}",
        r.body
    );
    assert!(
        !r.body.contains("type=\"password\""),
        "the result has no form"
    );
    let last = events(&w, "alice").pop().unwrap();
    assert_eq!(last.2, "0");
    let one = sign_in(&w, "alice");
    let _ = one;
    let r = post(
        &w,
        &mine,
        &form(NEW, "another-new-password-8", "another-new-password-8"),
        "en",
    )
    .await;
    assert!(
        r.body.contains(
            "Your password was changed. 1 other sign-in ended. Your tokens are not touched."
        ),
        "the singular: {}",
        r.body
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_recent_sign_in_is_needed_a_session_of_any_age_may_change_it() {
    let w = world("password-page-any-age");
    // Made two days ago, still valid.
    let old = w
        .sessions
        .create(UserId::new("alice"), NOW - 2 * 86_400, NOW + 3600)
        .unwrap()
        .id
        .0;
    let r = post(&w, &Caller::Session(old), &form("pw", NEW, NEW), "en").await;
    assert_eq!(r.status.as_u16(), 200, "{}", r.body);
    assert_eq!(stored(&w, "alice"), format!("h:{NEW}"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_csrf_field_is_checked_and_an_incomplete_form_is_refused_before_anything_is_looked_at()
{
    let w = world("password-page-csrf");
    let alice = Caller::Session(sign_in(&w, "alice"));
    let before = (stored(&w, "alice"), events(&w, "alice"));
    for body in [
        format!("csrf=wrong&current=pw&new={NEW}&again={NEW}"),
        format!("current=pw&new={NEW}&again={NEW}"),
    ] {
        let r = post(&w, &alice, &body, "en").await;
        assert!(
            r.status.as_u16() == 403 || r.status.as_u16() == 422,
            "{}: {}",
            body,
            r.status
        );
        assert_ne!(r.status.as_u16(), 200);
    }
    let r = post(
        &w,
        &alice,
        &format!("csrf=wrong&current=pw&new={NEW}&again={NEW}"),
        "en",
    )
    .await;
    assert_eq!(
        r.status.as_u16(),
        403,
        "a wrong CSRF field is the CSRF refusal"
    );
    assert_eq!((stored(&w, "alice"), events(&w, "alice")), before);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ten_uses_an_hour_a_refused_one_counted_then_429_with_retry_after_for_that_account_only() {
    let w = world("password-page-limit");
    let alice = Caller::Session(sign_in(&w, "alice"));
    let bob = Caller::Session(sign_in(&w, "bob"));
    for i in 0..10 {
        let r = post(&w, &alice, &form("wrong", NEW, NEW), "en").await;
        assert_eq!(r.status.as_u16(), 422, "use {i}: a refused one counts");
    }
    // The eleventh is refused whatever it carries, even the right current password: nothing is changed.
    let r = post(&w, &alice, &form("pw", NEW, NEW), "en").await;
    assert_eq!(r.status.as_u16(), 429, "{}", r.body);
    let wait: u64 = r
        .header("retry-after")
        .expect("Retry-After")
        .parse()
        .unwrap();
    assert!((1..=3600).contains(&wait), "{wait}");
    assert!(
        r.body
            .contains("You have used this form 10 times in the last hour. Try again in"),
        "{}",
        r.body
    );
    assert_eq!(stored(&w, "alice"), "h:pw", "nothing was changed");
    assert_eq!(r.header("cache-control"), Some("no-store"));
    let ja = post(&w, &alice, &form("pw", NEW, NEW), "ja").await;
    assert_eq!(ja.status.as_u16(), 429);
    assert!(
        ja.body
            .contains("この 1 時間にこのフォームを使った回数が 10 回になりました。"),
        "{}",
        ja.body
    );
    // Another account has its own count.
    let r = post(&w, &bob, &form("pw", NEW, NEW), "en").await;
    assert_eq!(r.status.as_u16(), 200, "{}", r.body);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ten_wrong_current_passwords_do_not_lock_the_sign_in() {
    let w = world("password-page-no-throttle");
    let alice = Caller::Session(sign_in(&w, "alice"));
    for _ in 0..10 {
        let r = post(&w, &alice, &form("wrong", NEW, NEW), "en").await;
        assert_eq!(r.status.as_u16(), 422);
    }
    // The sign-in's own throttle was not fed: it is open, and the real person signs in with the right password.
    assert!(
        w.login_throttle.check("alice", NOW).is_ok(),
        "the throttle is not locked"
    );
    let login = request(
        "POST",
        "/login",
        &Caller::Anonymous,
        Some(&format!(
            "csrf={}&username=alice&password=pw",
            account_world::CSRF
        )),
        Some("en"),
    );
    let r = send(&w, login).await;
    assert_eq!(
        r.status.as_u16(),
        303,
        "the sign-in is not locked: {}",
        r.body
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_password_that_does_not_apply_is_a_plain_page_and_never_a_404_and_changes_nothing() {
    // An account with no password (carol), on a server with passwords on.
    let w = world("password-page-no-password");
    let carol = Caller::Session(sign_in(&w, "carol"));
    for (lang, sentence) in [
        (
            "en",
            "This account signs in through the sign-in provider, so it has no password to change here. If you need one, ask the person who runs this server.",
        ),
        (
            "ja",
            "このアカウントはログインのプロバイダー経由でログインするため、ここで変更するパスワードはありません。必要な場合は、このサーバーを運用している人に頼んでください。",
        ),
    ] {
        let r = get(&w, &carol, lang).await;
        assert_eq!(r.status.as_u16(), 200, "{lang}");
        assert!(r.body.contains(sentence), "{lang}: {}", r.body);
        assert!(!r.body.contains("type=\"password\""), "{lang}: no form");
        assert_eq!(r.body.matches("<h1").count(), 1);
        // A POST changes nothing and is answered with the same page.
        let p = post(&w, &carol, &form("", NEW, NEW), lang).await;
        assert_eq!(p.status.as_u16(), 200, "{lang}");
        assert!(p.body.contains(sentence));
    }
    assert_eq!(stored(&w, "carol"), "", "carol still has no password");
    assert!(events(&w, "carol").is_empty(), "and no event was written");
    // Passwords off on the server: alice has one, and cannot use it to sign in, so there is nothing to change.
    let w = world_passwords_off("password-page-passwords-off");
    let alice = Caller::Session(sign_in(&w, "alice"));
    for (lang, sentence) in [
        ("en", "This server does not use passwords to sign in."),
        (
            "ja",
            "このサーバーは、ログインにパスワードを使っていません。",
        ),
    ] {
        let r = get(&w, &alice, lang).await;
        assert_eq!(r.status.as_u16(), 200, "{lang}");
        assert!(r.body.contains(sentence), "{lang}");
        assert!(!r.body.contains("type=\"password\""));
        let p = post(&w, &alice, &form("pw", NEW, NEW), lang).await;
        assert_eq!(p.status.as_u16(), 200);
        assert!(p.body.contains(sentence));
    }
    assert_eq!(
        stored(&w, "alice"),
        "h:pw",
        "the kept password is untouched"
    );
    assert!(events(&w, "alice").is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_link_to_the_page_is_in_the_navigation_only_when_it_applies() {
    let link = "href=\"/account/password\"";
    let w = world("password-page-nav");
    for (user, shown) in [("alice", true), ("carol", false)] {
        let r = send(
            &w,
            request(
                "GET",
                "/account",
                &Caller::Session(sign_in(&w, user)),
                None,
                Some("en"),
            ),
        )
        .await;
        assert_eq!(r.body.contains(link), shown, "{user}: {}", r.body);
        let t = send(
            &w,
            request(
                "GET",
                "/account/tokens",
                &Caller::Session(sign_in(&w, user)),
                None,
                Some("en"),
            ),
        )
        .await;
        assert_eq!(
            t.body.contains(link),
            shown,
            "{user}: the tokens page's navigation says the same"
        );
    }
    let off = world_passwords_off("password-page-nav-off");
    let r = send(
        &off,
        request(
            "GET",
            "/account",
            &Caller::Session(sign_in(&off, "alice")),
            None,
            Some("en"),
        ),
    )
    .await;
    assert!(!r.body.contains(link), "passwords off: no link");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_password_is_ever_sent_back_and_both_headers_are_on_every_status() {
    let w = world("password-page-no-echo-and-headers");
    let alice = Caller::Session(sign_in(&w, "alice"));
    let secret_current = "canary-current-zebra-1";
    let secret_new = "canary-new-quartz-plinth-2";
    let mut statuses = std::collections::BTreeSet::new();
    let mut check = |label: &str, r: &account_world::Reply| {
        statuses.insert(r.status.as_u16());
        assert_eq!(r.header("cache-control"), Some("no-store"), "{label}");
        assert_eq!(r.header("referrer-policy"), Some("no-referrer"), "{label}");
        for secret in [secret_current, secret_new, "h:pw", "h:canary"] {
            assert!(
                !r.body.contains(secret),
                "{label}: the page repeats a password"
            );
        }
        for (k, v) in &r.headers {
            for secret in [secret_current, secret_new] {
                assert!(
                    !v.contains(secret),
                    "{label}: header {k} repeats a password"
                );
            }
        }
    };
    check("200 page", &get(&w, &alice, "en").await);
    check("303 anonymous", &get(&w, &Caller::Anonymous, "en").await);
    check(
        "403 token",
        &get(&w, &Caller::Token(token_secret("alice", "full")), "en").await,
    );
    // 422: a wrong current one and a different pair.
    check(
        "422",
        &post(
            &w,
            &alice,
            &form(secret_current, secret_new, "different"),
            "en",
        )
        .await,
    );
    check(
        "405",
        &send(
            &w,
            request("PUT", "/account/password", &alice, None, Some("en")),
        )
        .await,
    );
    // 200 (changed): the result does not repeat the new password.
    let r = post(&w, &alice, &form("pw", secret_new, secret_new), "en").await;
    assert_eq!(r.status.as_u16(), 200);
    check("200 changed", &r);
    // 429: nine more uses, then the tenth over.
    for _ in 0..9 {
        let _ = post(
            &w,
            &alice,
            &form(secret_current, secret_new, secret_new),
            "en",
        )
        .await;
    }
    let r = post(&w, &alice, &form(secret_new, secret_new, secret_new), "en").await;
    check("429", &r);
    for s in [200u16, 303, 403, 405, 422, 429] {
        assert!(statuses.contains(&s), "the cases reach {s}: {statuses:?}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_token_of_any_scope_reaches_neither_the_page_nor_the_change() {
    let w = world("password-page-tokens");
    for scope in ["read-only", "write", "full"] {
        let who = Caller::Token(token_secret("alice", scope));
        assert_eq!(get(&w, &who, "en").await.status.as_u16(), 403, "{scope}");
        let p = post(&w, &who, &form("pw", NEW, NEW), "en").await;
        assert_eq!(p.status.as_u16(), 403, "{scope}");
        assert!(p.body.contains("a person signed in with a browser"));
    }
    assert_eq!(stored(&w, "alice"), "h:pw");
    assert!(events(&w, "alice").is_empty());
}
