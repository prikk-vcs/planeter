//! The sign-ins page of a person's own account (RFC 014 D-9; Amendment 2, A and D 6-9; the handoff `account-pages-rest-handoff-v1`, decision 3):
//! `/account/sessions`. The list (when it started, about when last used, when it ends, which one is this one in words), **End** for another by
//! its public handle and **End all other sign-ins**, the current sign-in with no button, the answers that are alike for a handle of another
//! account, of an ended sign-in, an unknown one and the asking one, the events written in the same step, the CSRF check, the bound of 50, and
//! no secret, no cookie value, no address on the page. The real router over SQLite stores; no prikk.

#[path = "common/account_world.rs"]
mod account_world;

use account_world::{Caller, NOW, World, request, send, sign_in, token_secret, world};
use planeter_auth::{AccountEventKind, AccountEventStore, EventBy, SessionId, SessionStore};
use planeter_store::UserId;

fn csrf() -> String {
    format!("csrf={}", account_world::CSRF)
}

async fn page(w: &World, who: &Caller, lang: &str) -> account_world::Reply {
    send(
        w,
        request("GET", "/account/sessions", who, None, Some(lang)),
    )
    .await
}

async fn end(w: &World, who: &Caller, handle: &str) -> account_world::Reply {
    send(
        w,
        request(
            "POST",
            &format!("/account/sessions/{handle}/end"),
            who,
            Some(&csrf()),
            Some("en"),
        ),
    )
    .await
}

async fn end_others(w: &World, who: &Caller) -> account_world::Reply {
    send(
        w,
        request(
            "POST",
            "/account/sessions/end-others",
            who,
            Some(&csrf()),
            Some("en"),
        ),
    )
    .await
}

fn make(w: &World, user: &str, created: u64) -> planeter_auth::Session {
    w.sessions
        .create(UserId::new(user), created, NOW + 3600)
        .unwrap()
}

fn live(w: &World, cookie: &str) -> bool {
    w.sessions
        .get(&SessionId(cookie.to_owned()), NOW)
        .unwrap()
        .is_some()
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

/// What "changes nothing" compares: every sign-in of the two accounts (handle and the three times) and every event of both.
fn dump(w: &World) -> Vec<String> {
    let mut out = Vec::new();
    for user in ["alice", "bob", "carol"] {
        let listed = w.sessions.list(&UserId::new(user), NOW).unwrap();
        out.push(format!("{user}: {listed:?}"));
        out.push(format!("{user}: {:?}", events(w, user)));
    }
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_list_has_the_three_times_marks_this_sign_in_in_words_and_gives_it_no_button() {
    let w = world("sessions-page-list");
    let first = make(&w, "alice", NOW - 7200);
    let mine = make(&w, "alice", NOW - 60);
    let bobs = make(&w, "bob", NOW - 30);
    for (lang, h1, started, used, ends, this, end_others_label, caption) in [
        (
            "en",
            "Sign-ins",
            "Started",
            "Last used",
            "Ends",
            "This is the sign-in you are using now.",
            "End all other sign-ins",
            "Your sign-ins",
        ),
        (
            "ja",
            "ログイン中の状態",
            "始まった日時",
            "最後に使った日時",
            "終わる日時",
            "今使っているログイン中の状態です。",
            "ほかのログイン中の状態をすべて終わらせる",
            "あなたのログイン中の状態",
        ),
    ] {
        let r = page(&w, &Caller::Session(mine.id.0.clone()), lang).await;
        assert_eq!(r.status.as_u16(), 200, "{lang}");
        assert_eq!(r.body.matches("<h1").count(), 1, "{lang}");
        assert!(r.body.contains(&format!("<h1>{h1}</h1>")), "{lang}");
        assert!(
            r.body.contains(&format!(
                "<caption class=\"visually-hidden\">{caption}</caption>"
            )),
            "{lang}: a caption"
        );
        for header in [started, used, ends] {
            assert!(
                r.body.contains(&format!("<th scope=\"col\">{header}</th>")),
                "{lang}: {header}"
            );
        }
        // Two rows: this one (in words, no button) and the other (a button by its public handle).
        assert_eq!(
            r.body.matches("<tr><th scope=\"row\">").count(),
            2,
            "{lang}"
        );
        assert!(
            r.body.contains(&format!("<strong>{this}</strong>")),
            "{lang}: this one is marked in words"
        );
        assert_eq!(r.body.matches("<strong>").count(), 1);
        assert!(
            !r.body
                .contains(&format!("/account/sessions/{}/end", mine.handle)),
            "{lang}: this one has no End"
        );
        assert!(
            r.body.contains(&format!(
                "action=\"/account/sessions/{}/end\"",
                first.handle
            )),
            "{lang}: the other has"
        );
        assert!(
            r.body.contains(&format!(">{end_others_label}</button>")),
            "{lang}: End all other sign-ins"
        );
        assert!(r.body.contains("action=\"/account/sessions/end-others\""));
        // The times, to the minute for start and end, to the hour for the last use.
        assert!(r.body.contains(&timefmt_minute(NOW - 7200)), "{lang}");
        assert!(r.body.contains(&timefmt_minute(NOW + 3600)), "{lang}");
        assert!(r.body.contains(&timefmt_hour(NOW - 7200)), "{lang}");
        // Bob's sign-in is not there.
        assert!(!r.body.contains(&bobs.handle), "{lang}");
        assert!(!r.body.contains("<script"), "{lang}");
    }
}

fn timefmt_minute(unix: u64) -> String {
    planeter_web::timefmt::minute(unix)
}
fn timefmt_hour(unix: u64) -> String {
    planeter_web::timefmt::hour(unix)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn with_no_other_sign_in_there_is_no_end_all_and_a_sentence_says_so() {
    let w = world("sessions-page-alone");
    let mine = make(&w, "alice", NOW);
    let r = page(&w, &Caller::Session(mine.id.0), "en").await;
    assert!(r.body.contains("You have no other sign-ins."), "{}", r.body);
    assert!(!r.body.contains("end-others"));
    assert!(!r.body.contains("End all other sign-ins"));
    assert_eq!(r.body.matches("<tr><th scope=\"row\">").count(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_page_keeps_and_shows_no_browser_no_address_no_place_and_no_secret() {
    let w = world("sessions-page-no-secret");
    let mine = make(&w, "alice", NOW);
    let other = make(&w, "alice", NOW - 10);
    let mut req = request(
        "GET",
        "/account/sessions",
        &Caller::Session(mine.id.0.clone()),
        None,
        Some("en"),
    );
    req.headers_mut()
        .insert("user-agent", "CanaryBrowser/9.9".parse().unwrap());
    req.headers_mut()
        .insert("x-forwarded-for", "203.0.113.77".parse().unwrap());
    let r = send(&w, req).await;
    assert_eq!(r.status.as_u16(), 200);
    for secret in [
        mine.id.0.as_str(),
        other.id.0.as_str(),
        mine.id.hash().as_str(),
        other.id.hash().as_str(),
        "CanaryBrowser",
        "203.0.113.77",
    ] {
        assert!(!r.body.contains(secret), "the page repeats {secret}");
        assert!(
            !r.headers.iter().any(|(_, v)| v.contains(secret)),
            "a header repeats {secret}"
        );
    }
    // What a store can list of a sign-in is these four fields and no more (an exhaustive pattern: a fifth field is a compile error here).
    let listed = w.sessions.list(&UserId::new("alice"), NOW).unwrap();
    assert_eq!(listed.len(), 2);
    for planeter_auth::SessionListing {
        handle: _,
        created_at: _,
        expires_at: _,
        last_used_at: _,
    } in listed
    {}
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn end_ends_another_sign_in_by_its_handle_keeps_this_one_and_writes_one_event() {
    let w = world("sessions-page-end");
    let mine = make(&w, "alice", NOW - 10);
    let other = make(&w, "alice", NOW - 20);
    let third = make(&w, "alice", NOW - 30);
    let r = end(&w, &Caller::Session(mine.id.0.clone()), &other.handle).await;
    assert_eq!(r.status.as_u16(), 303);
    assert_eq!(r.header("location"), Some("/account/sessions"));
    assert!(
        live(&w, &mine.id.0) && live(&w, &third.id.0),
        "the others stay"
    );
    assert!(!live(&w, &other.id.0), "that one ended");
    assert_eq!(
        events(&w, "alice"),
        vec![(
            AccountEventKind::SessionEnded,
            EventBy::SelfService,
            "1".to_owned()
        )]
    );
    // The list no longer has it.
    let r = page(&w, &Caller::Session(mine.id.0), "en").await;
    assert!(!r.body.contains(&other.handle));
    assert!(r.body.contains(&third.handle));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_handle_of_another_account_an_ended_one_an_unknown_one_and_this_one_are_answered_alike_and_change_nothing()
 {
    let w = world("sessions-page-alike");
    let mine = make(&w, "alice", NOW - 10);
    let ended = make(&w, "alice", NOW - 20);
    w.sessions.delete(&ended.id).unwrap();
    let bobs = make(&w, "bob", NOW - 30);
    let alice = Caller::Session(mine.id.0.clone());
    let before = dump(&w);
    let mut answers = Vec::new();
    for handle in [
        bobs.handle.as_str(),
        ended.handle.as_str(),
        "no-such-handle-0123456",
        mine.handle.as_str(), // this one: ending it is signing out, which is not this
        &"x".repeat(100),
        "%27%20OR%201%3D1",
    ] {
        let r = end(&w, &alice, handle).await;
        assert_eq!(dump(&w), before, "{handle}: nothing changed");
        answers.push((
            handle.to_owned(),
            r.status.as_u16(),
            r.header("location").map(str::to_owned),
            r.body,
        ));
    }
    let first = &answers[0];
    for a in &answers {
        assert_eq!(
            (a.1, &a.2, &a.3),
            (first.1, &first.2, &first.3),
            "{} is answered alike",
            a.0
        );
    }
    assert_eq!(first.1, 303);
    assert!(live(&w, &bobs.id.0) && live(&w, &mine.id.0));
    // And a handle that did end something is answered the same way too (the list again): nothing tells them apart.
    let other = make(&w, "alice", NOW - 40);
    let done = end(&w, &alice, &other.handle).await;
    assert_eq!(
        (
            done.status.as_u16(),
            done.header("location").map(str::to_owned),
            done.body
        ),
        (first.1, first.2.clone(), first.3.clone())
    );
    assert!(!live(&w, &other.id.0));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn end_others_ends_all_but_this_one_with_one_event_that_counts_them_and_none_when_none() {
    let w = world("sessions-page-end-others");
    let mine = make(&w, "alice", NOW - 10);
    let o1 = make(&w, "alice", NOW - 20);
    let o2 = make(&w, "alice", NOW - 30);
    let bobs = make(&w, "bob", NOW - 40);
    let alice = Caller::Session(mine.id.0.clone());
    let r = end_others(&w, &alice).await;
    assert_eq!(r.status.as_u16(), 303);
    assert_eq!(r.header("location"), Some("/account/sessions"));
    assert!(live(&w, &mine.id.0), "this one is kept");
    assert!(!live(&w, &o1.id.0) && !live(&w, &o2.id.0));
    assert!(live(&w, &bobs.id.0), "another account's is not touched");
    assert_eq!(
        events(&w, "alice"),
        vec![(
            AccountEventKind::SessionEnded,
            EventBy::SelfService,
            "2".to_owned()
        )]
    );
    // Again: nothing to end, nothing written, the same answer.
    let before = dump(&w);
    let again = end_others(&w, &alice).await;
    assert_eq!(again.status.as_u16(), 303);
    assert_eq!(dump(&w), before);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_form_checks_the_csrf_field_and_an_incomplete_one_is_refused() {
    let w = world("sessions-page-csrf");
    let mine = make(&w, "alice", NOW - 10);
    let other = make(&w, "alice", NOW - 20);
    let alice = Caller::Session(mine.id.0.clone());
    let before = dump(&w);
    for uri in [
        format!("/account/sessions/{}/end", other.handle),
        "/account/sessions/end-others".to_owned(),
    ] {
        let wrong = send(
            &w,
            request("POST", &uri, &alice, Some("csrf=wrong"), Some("en")),
        )
        .await;
        assert_eq!(wrong.status.as_u16(), 403, "{uri}");
        let missing = send(&w, request("POST", &uri, &alice, Some(""), Some("en"))).await;
        assert!(
            missing.status.as_u16() == 422 || missing.status.as_u16() == 403,
            "{uri}: {}",
            missing.status
        );
    }
    assert_eq!(dump(&w), before, "nothing changed");
    assert!(live(&w, &other.id.0));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_list_is_bounded_at_fifty() {
    let w = world("sessions-page-fifty");
    let mut last = None;
    for i in 0..55 {
        last = Some(make(&w, "alice", NOW - 1000 + i));
    }
    let r = page(&w, &Caller::Session(last.unwrap().id.0), "en").await;
    assert_eq!(r.body.matches("<tr><th scope=\"row\">").count(), 50);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_token_of_any_scope_reaches_none_of_the_three_routes_and_both_headers_are_on_every_status()
 {
    let w = world("sessions-page-tokens-headers");
    let mine = make(&w, "alice", NOW);
    let other = make(&w, "alice", NOW - 5);
    let before = dump(&w);
    for scope in ["read-only", "write", "full"] {
        let who = Caller::Token(token_secret("alice", scope));
        assert_eq!(page(&w, &who, "en").await.status.as_u16(), 403, "{scope}");
        assert_eq!(
            end(&w, &who, &other.handle).await.status.as_u16(),
            403,
            "{scope}"
        );
        assert_eq!(end_others(&w, &who).await.status.as_u16(), 403, "{scope}");
    }
    assert_eq!(dump(&w), before, "nothing changed");
    let alice = Caller::Session(mine.id.0);
    let ok_body = csrf();
    let mut seen = std::collections::BTreeSet::new();
    for (m, uri, who, body) in [
        ("GET", "/account/sessions".to_owned(), alice.clone(), None),
        (
            "GET",
            "/account/sessions".to_owned(),
            Caller::Anonymous,
            None,
        ),
        (
            "GET",
            "/account/sessions".to_owned(),
            Caller::Token(token_secret("alice", "full")),
            None,
        ),
        (
            "POST",
            "/account/sessions/end-others".to_owned(),
            alice.clone(),
            Some("csrf=wrong"),
        ),
        (
            "POST",
            "/account/sessions/end-others".to_owned(),
            alice.clone(),
            Some(ok_body.as_str()),
        ),
        ("PUT", "/account/sessions".to_owned(), alice.clone(), None),
        (
            "GET",
            "/account/sessions/end-others".to_owned(),
            alice.clone(),
            None,
        ),
        (
            "GET",
            format!("/account/sessions/{}/end", other.handle),
            alice,
            None,
        ),
    ] {
        let r = send(&w, request(m, &uri, &who, body, Some("en"))).await;
        seen.insert(r.status.as_u16());
        assert_eq!(
            r.header("cache-control"),
            Some("no-store"),
            "{m} {uri} {who:?}: {}",
            r.status
        );
        assert_eq!(
            r.header("referrer-policy"),
            Some("no-referrer"),
            "{m} {uri} {who:?}: {}",
            r.status
        );
    }
    for s in [200u16, 303, 403, 405] {
        assert!(seen.contains(&s), "the cases reach {s}: {seen:?}");
    }
    let _ = sign_in;
}
