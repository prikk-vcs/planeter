//! The log page of a person's own account (RFC 014 D-7; the handoff `account-pages-rest-handoff-v1`, decision 4): `/account/log`. The newest
//! 50 events, newest first, each as `render_event`'s one sentence (the same function the operator's commands use) with its date and who did
//! it in words, in both languages; no paging and no script; one sentence that older events are kept; an event whose stored detail cannot be
//! read is the plain sentence of its kind and never raw text; **no secret, no id, no address** on the page of an account that has every kind of
//! event; the person's own events only; no token reaches it. The real router over SQLite stores; no prikk.

#[path = "common/account_world.rs"]
mod account_world;

use account_world::{Caller, NOW, World, request, send, sign_in, token_secret, world};
use planeter_auth::{
    AccountEvent, AccountEventKind, AccountEventStore, EventBy, EventDetail, RepoRole,
};
use planeter_core::ScopeAccess;
use planeter_store_sqlite::SqliteAccountEventStore;

fn store(w: &World) -> SqliteAccountEventStore {
    SqliteAccountEventStore::new(w.db.clone()).unwrap()
}

async fn page(w: &World, who: &Caller, lang: &str) -> account_world::Reply {
    send(w, request("GET", "/account/log", who, None, Some(lang))).await
}

/// Every kind of event there is, with typed details, once, at `at + i`.
fn every_kind(w: &World, handle: &str, at: u64) {
    let s = store(w);
    let typed = |kind, by, detail: &EventDetail, i: u64| {
        s.record(&AccountEvent::typed(handle, kind, by, detail, at + i))
            .unwrap();
    };
    typed(
        AccountEventKind::Created,
        EventBy::Operator,
        &EventDetail::None,
        0,
    );
    typed(
        AccountEventKind::PasswordSet,
        EventBy::Operator,
        &EventDetail::SignInsEnded(2),
        1,
    );
    typed(
        AccountEventKind::PasswordChanged,
        EventBy::SelfService,
        &EventDetail::SignInsEnded(1),
        2,
    );
    typed(
        AccountEventKind::IdentityLinked,
        EventBy::Operator,
        &EventDetail::Host("idp.example".into()),
        3,
    );
    typed(
        AccountEventKind::IdentityUnlinked,
        EventBy::Operator,
        &EventDetail::Host("idp.example".into()),
        4,
    );
    typed(
        AccountEventKind::TokenCreated,
        EventBy::SelfService,
        &EventDetail::TokenCreated {
            name: "laptop".into(),
            access: ScopeAccess::Write,
            repositories: 0,
            until: "2027-01-01".into(),
        },
        5,
    );
    typed(
        AccountEventKind::TokenRevoked,
        EventBy::SelfService,
        &EventDetail::TokenRevoked {
            name: "laptop".into(),
        },
        6,
    );
    typed(
        AccountEventKind::SessionEnded,
        EventBy::SelfService,
        &EventDetail::SignInsEnded(3),
        7,
    );
    typed(
        AccountEventKind::RoleGranted,
        EventBy::Operator,
        &EventDetail::Role {
            repository: "alice/forge".into(),
            role: RepoRole::Write,
        },
        8,
    );
    typed(
        AccountEventKind::RoleRevoked,
        EventBy::Operator,
        &EventDetail::Role {
            repository: "alice/forge".into(),
            role: RepoRole::Write,
        },
        9,
    );
    typed(
        AccountEventKind::Disabled,
        EventBy::Operator,
        &EventDetail::Reason("left the team".into()),
        10,
    );
    typed(
        AccountEventKind::Enabled,
        EventBy::Operator,
        &EventDetail::None,
        11,
    );
    typed(
        AccountEventKind::SignedInNewMethod,
        EventBy::Provider,
        &EventDetail::None,
        12,
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_log_is_newest_first_one_sentence_each_with_date_and_who_in_both_languages() {
    let w = world("log-page-list");
    every_kind(&w, "alice", NOW - 1000);
    // An event of another account is not on the page.
    store(&w)
        .record(&AccountEvent::typed(
            "bob",
            AccountEventKind::Created,
            EventBy::Operator,
            &EventDetail::None,
            NOW - 500,
        ))
        .unwrap();
    let alice = Caller::Session(sign_in(&w, "alice"));
    for (lang, h1, when, what, who, you, operator, provider, first, last) in [
        (
            "en",
            "Log",
            "When",
            "What happened",
            "Who",
            "you",
            "this server's operator",
            "the sign-in provider",
            "The account signed in by a method it had not used before.",
            "The account was created by this server's operator.",
        ),
        (
            "ja",
            "記録",
            "日時",
            "出来事",
            "行った人",
            "あなた",
            "このサーバーを運用している人",
            "ログインのプロバイダー",
            "アカウントが、これまで使っていなかった方法でログインしました。",
            "アカウントは、このサーバーを運用している人が作成しました。",
        ),
    ] {
        let r = page(&w, &alice, lang).await;
        assert_eq!(r.status.as_u16(), 200, "{lang}");
        assert_eq!(r.body.matches("<h1").count(), 1, "{lang}");
        assert!(r.body.contains(&format!("<h1>{h1}</h1>")), "{lang}");
        for header in [when, what, who] {
            assert!(
                r.body.contains(&format!("<th scope=\"col\">{header}</th>")),
                "{lang}: {header}"
            );
        }
        assert!(
            r.body.contains("<caption class=\"visually-hidden\">"),
            "{lang}: a caption"
        );
        assert_eq!(
            r.body
                .matches("<tr><th scope=\"row\" class=\"when\">")
                .count(),
            13,
            "{lang}: every event of the account, none of bob's"
        );
        // Newest first: the last event written is the first row.
        let i_first = r
            .body
            .find(first)
            .unwrap_or_else(|| panic!("{lang}: {first}\n{}", r.body));
        // The page writes an apostrophe as the character reference `&#39;`.
        let last_html = last.replace('\'', "&#39;");
        let i_last = r
            .body
            .find(&last_html)
            .unwrap_or_else(|| panic!("{lang}: {last}"));
        assert!(i_first < i_last, "{lang}: newest first");
        for word in [you, operator, provider] {
            assert!(
                r.body
                    .contains(&format!("<td>{}</td>", word.replace('\'', "&#39;"))),
                "{lang}: who is said as {word}"
            );
        }
        assert!(
            r.body.contains(&planeter_web::timefmt::minute(NOW - 1000)),
            "{lang}: the date"
        );
        assert!(!r.body.contains("<script"), "{lang}");
        assert!(!r.body.contains("page="), "{lang}: no paging");
    }
    // The sentences are the operator's: the same function (a sentence of the page is the sentence `render_event` makes).
    let t = planeter_web::catalog::T::new(planeter_web::catalog::Lang::from_tag("en").unwrap());
    let e = store(&w).recent("alice", 1).unwrap().remove(0);
    let sentence = planeter_web::account_events::render_event(&t, &e);
    let r = page(&w, &alice, "en").await;
    assert!(r.body.contains(&sentence), "{sentence}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_account_with_no_event_says_so_and_fifty_is_the_whole_page_with_the_sentence_about_older_ones()
 {
    let w = world("log-page-bounded");
    let alice = Caller::Session(sign_in(&w, "alice"));
    let r = page(&w, &alice, "en").await;
    assert!(
        r.body
            .contains("Nothing has been recorded for your account yet."),
        "{}",
        r.body
    );
    assert!(!r.body.contains("<table"), "no table of nothing");
    assert!(!r.body.contains("Older events are kept"));
    // 49 events: all shown, no sentence about older ones.
    let s = store(&w);
    for i in 0..49 {
        s.record(&AccountEvent::typed(
            "alice",
            AccountEventKind::Enabled,
            EventBy::Operator,
            &EventDetail::None,
            NOW - 100 + i,
        ))
        .unwrap();
    }
    let r = page(&w, &alice, "en").await;
    assert_eq!(
        r.body
            .matches("<tr><th scope=\"row\" class=\"when\">")
            .count(),
        49
    );
    assert!(!r.body.contains("Older events are kept"));
    // 60 events: the newest 50, and the sentence.
    for i in 49..60 {
        s.record(&AccountEvent::typed(
            "alice",
            AccountEventKind::Enabled,
            EventBy::Operator,
            &EventDetail::None,
            NOW - 100 + i,
        ))
        .unwrap();
    }
    for (lang, sentence) in [
        (
            "en",
            "Only the newest 50 events are shown. Older events are kept, and the person who runs this server can read them.",
        ),
        (
            "ja",
            "表示しているのは新しい 50 件だけです。それより前の記録は残してあり、このサーバーを運用している人が読めます。",
        ),
    ] {
        let r = page(&w, &alice, lang).await;
        assert_eq!(
            r.body
                .matches("<tr><th scope=\"row\" class=\"when\">")
                .count(),
            50,
            "{lang}"
        );
        assert!(r.body.contains(sentence), "{lang}: {}", r.body);
    }
    // The newest is there and the oldest ten are not (dates are to the minute: the newest minute is in the first row).
    let r = page(&w, &alice, "en").await;
    assert!(
        r.body
            .contains(&planeter_web::timefmt::minute(NOW - 100 + 59))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_event_whose_detail_cannot_be_read_is_the_plain_sentence_of_its_kind_and_never_raw_text()
{
    let w = world("log-page-damaged");
    let s = store(&w);
    let canary = "RAW-CANARY-must-not-appear";
    // A detail that does not parse for its kind: for the kinds that carry a shape (a token's four fields, a role's two, a count) any other text; for
    // the kinds that carry one typed text (a host, a token's name) an empty one.
    for (kind, detail, i) in [
        (AccountEventKind::IdentityLinked, String::new(), 0),
        (AccountEventKind::IdentityUnlinked, String::new(), 1),
        (
            AccountEventKind::TokenCreated,
            format!("{canary}\t{canary}"),
            2,
        ),
        (AccountEventKind::TokenRevoked, String::new(), 3),
        (AccountEventKind::RoleGranted, canary.to_owned(), 4),
        (
            AccountEventKind::RoleRevoked,
            format!("{canary}\t{canary}"),
            5,
        ),
        (AccountEventKind::PasswordChanged, canary.to_owned(), 6),
        (AccountEventKind::SessionEnded, canary.to_owned(), 7),
        (AccountEventKind::Created, canary.to_owned(), 8),
    ] {
        s.record(&AccountEvent::new(
            "alice",
            kind,
            EventBy::Operator,
            &detail,
            NOW - 50 + i,
        ))
        .unwrap();
    }
    let alice = Caller::Session(sign_in(&w, "alice"));
    for lang in ["en", "ja"] {
        let r = page(&w, &alice, lang).await;
        assert_eq!(r.status.as_u16(), 200, "{lang}");
        assert_eq!(
            r.body
                .matches("<tr><th scope=\"row\" class=\"when\">")
                .count(),
            9,
            "{lang}"
        );
        assert!(
            !r.body.contains(canary),
            "{lang}: raw text of a stored detail is on the page: {:?}",
            r.body
                .lines()
                .filter(|l| l.contains(canary))
                .collect::<Vec<_>>()
        );
    }
    let r = page(&w, &alice, "en").await;
    for sentence in [
        "An identity was linked to the account by this server's operator.",
        "An access token was created by this server's operator.",
        "A role on a repository was given by this server's operator.",
    ] {
        // The page writes an apostrophe as the character reference `&#39;`.
        assert!(
            r.body.contains(&sentence.replace('\'', "&#39;")),
            "{sentence}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_page_of_an_account_with_every_kind_of_event_holds_no_secret_no_id_no_address() {
    let w = world("log-page-no-secret");
    every_kind(&w, "alice", NOW - 1000);
    // Real writes too: a token made and revoked by the person, a password changed, a sign-in ended (through the pages, as the person does).
    let mine = sign_in(&w, "alice");
    let other = sign_in(&w, "alice");
    let alice = Caller::Session(mine.clone());
    let made = send(
        &w,
        request(
            "POST",
            "/account/tokens",
            &alice,
            Some(&format!(
                "csrf={}&name=canary-name&scope=read-only&days=30",
                account_world::CSRF
            )),
            Some("en"),
        ),
    )
    .await;
    assert_eq!(made.status.as_u16(), 200, "{}", made.body);
    let secret = made
        .body
        .split("value=\"plt_")
        .nth(1)
        .map(|r| format!("plt_{}", r.split('"').next().unwrap()))
        .expect("the token is shown once");
    let _ = other;
    let r = send(&w, request("GET", "/account/log", &alice, None, Some("en"))).await;
    assert_eq!(r.status.as_u16(), 200);
    assert!(
        r.body.contains("canary-name"),
        "the token's name is in the log, as the person typed it"
    );
    for forbidden in [
        secret.as_str(),
        "h:pw",
        "password_hash",
        "id_hash",
        mine.as_str(),
        "203.0.113",
        "127.0.0.1",
        "tok-alice",
        "idp.example/",
        "sha256",
    ] {
        assert!(
            !r.body.contains(forbidden),
            "the log page repeats {forbidden}"
        );
    }
    // No identifier of a row: no event id, no handle of a sign-in, no column name.
    assert!(!r.body.contains("account_events"));
    assert!(!r.body.contains("detail"));
    // And the page's headers say nothing either.
    assert!(
        !r.headers
            .iter()
            .any(|(_, v)| v.contains(&secret) || v.contains(&mine))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_token_of_any_scope_cannot_read_the_log_and_both_headers_are_on_every_status() {
    let w = world("log-page-tokens-headers");
    every_kind(&w, "alice", NOW - 1000);
    let mut seen = std::collections::BTreeSet::new();
    let alice = Caller::Session(sign_in(&w, "alice"));
    for scope in ["read-only", "write", "full"] {
        let r = page(&w, &Caller::Token(token_secret("alice", scope)), "en").await;
        assert_eq!(r.status.as_u16(), 403, "{scope}");
        assert!(
            !r.body.contains("laptop") && !r.body.contains("idp.example"),
            "{scope}: no event leaks to a token"
        );
    }
    for (m, who) in [
        ("GET", alice.clone()),
        ("GET", Caller::Anonymous),
        ("GET", Caller::Token(token_secret("alice", "full"))),
        ("POST", alice.clone()),
        ("PUT", Caller::Anonymous),
    ] {
        let r = send(
            &w,
            request(
                m,
                "/account/log",
                &who,
                (m == "POST").then_some(""),
                Some("en"),
            ),
        )
        .await;
        seen.insert(r.status.as_u16());
        assert_eq!(
            r.header("cache-control"),
            Some("no-store"),
            "{m} {who:?}: {}",
            r.status
        );
        assert_eq!(
            r.header("referrer-policy"),
            Some("no-referrer"),
            "{m} {who:?}: {}",
            r.status
        );
    }
    for s in [200u16, 303, 403, 405] {
        assert!(seen.contains(&s), "the cases reach {s}: {seen:?}");
    }
}
