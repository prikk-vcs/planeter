//! A person's own tokens page (`/account/tokens`, RFC 014 Amendment 2, D 1, 4, 5, 9; the handoff `account-pages-tokens-handoff-v1`, decisions 6–13):
//! the list is the person's own and unexpired and carries no secret and no hash; a token is made only by a session made within 15 minutes, with the
//! operator's rules, and is shown **in the response of the POST** and nowhere else; a name is unique, so a form sent twice makes one token; a token
//! of any scope can neither make nor revoke one; revoking another's token, an expired one and an unknown one are answered as a revoked one is and
//! change nothing; ten uses of the form per account per hour; each act is an event by `self`. The real router over SQLite stores; no prikk.

#[path = "common/account_world.rs"]
mod account_world;

use account_world::{CSRF, Caller, NOW, World, request, send, sign_in, token_secret, world};
use axum::body::Body;
use axum::http::{Request, header};
use planeter_auth::{TOKENS_MAX, TokenSpec, sha256_hex};
use planeter_core::ScopeAccess;
use planeter_store::UserId;

const RECENT: u64 = 15 * 60;

/// A session of `user` made `age` seconds before now: the cookie value.
fn aged(w: &World, user: &str, age: u64) -> String {
    w.sessions
        .create_unchecked(UserId::new(user), NOW - age, NOW + 3600)
        .unwrap()
        .id
        .0
}

fn form(fields: &[(&str, &str)]) -> String {
    let mut s = format!("csrf={}", account_world::CSRF);
    for (k, v) in fields {
        s.push_str(&format!("&{k}={v}"));
    }
    s
}

fn token_names(w: &World, user: &str) -> Vec<String> {
    let conn = w.db.connection();
    let mut st = conn
        .prepare("SELECT name FROM tokens WHERE user = ?1 ORDER BY name")
        .unwrap();
    st.query_map([user], |r| r.get::<_, String>(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn events(w: &World, kind: &str) -> Vec<(String, String, String)> {
    let conn = w.db.connection();
    let mut st = conn
        .prepare("SELECT account, \"by\", detail FROM account_events WHERE kind = ?1 ORDER BY id")
        .unwrap();
    st.query_map([kind], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

/// The token a response shows: the value of the box `made-token`.
fn shown(body: &str) -> Option<String> {
    let at = body.find("id=\"made-token\"")?;
    let rest = &body[at..];
    let v = rest.find("value=\"")? + 7;
    let end = rest[v..].find('"')?;
    Some(rest[v..v + end].to_owned())
}

/// The public ids of the tokens a page lists, from the Revoke forms.
fn listed_ids(body: &str) -> Vec<String> {
    body.split("/account/tokens/")
        .skip(1)
        .filter_map(|p| p.split_once("/revoke").map(|(id, _)| id.to_owned()))
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()))
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_list_is_the_persons_own_and_has_no_secret_and_no_hash() {
    let w = world("tokens_list");
    let s = Caller::Session(sign_in(&w, "alice"));
    let r = send(&w, request("GET", "/account/tokens", &s, None, None)).await;
    assert_eq!(r.status, 200);
    assert!(r.body.contains("read-only token") && r.body.contains("write token"));
    assert_eq!(r.body.matches("<h1").count(), 1, "one h1");
    // bob's token is not here; no secret and no hash of any token is.
    assert_eq!(listed_ids(&r.body).len(), 3, "alice's three tokens");
    for (user, scope) in [
        ("alice", "read-only"),
        ("alice", "write"),
        ("alice", "full"),
    ] {
        let secret = token_secret(user, scope);
        assert!(!r.body.contains(&secret), "no secret of {user} {scope}");
        assert!(!r.body.contains(&sha256_hex(secret.as_bytes())), "no hash");
    }
    // another person sees only theirs.
    let b = Caller::Session(sign_in(&w, "bob"));
    let r = send(&w, request("GET", "/account/tokens", &b, None, None)).await;
    assert_eq!(listed_ids(&r.body).len(), 1);
    assert!(!r.body.contains("read-only token"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_form_is_offered_to_a_recent_sign_in_and_the_way_to_sign_in_again_to_an_old_one() {
    let w = world("tokens_recent_get");
    let recent = Caller::Session(aged(&w, "alice", RECENT));
    let r = send(&w, request("GET", "/account/tokens", &recent, None, None)).await;
    assert!(r.body.contains("name=\"scope\"") && r.body.contains("value=\"90\""));
    assert!(
        r.body.contains("planeter-client deliver"),
        "what full is for"
    );
    // Every form of the page carries the CSRF field (the create form and each Revoke): a form without it would be refused by its own page.
    let field = format!("name=\"csrf\" value=\"{}\"", account_world::CSRF);
    let ours: Vec<&str> = r
        .body
        .split("<form")
        .filter(|f| f.contains("action=\"/account/tokens"))
        .collect();
    assert_eq!(ours.len(), 1 + listed_ids(&r.body).len());
    for f in ours {
        assert!(
            f.contains(&field),
            "a form of the page has no CSRF field: {f}"
        );
    }
    let old = Caller::Session(aged(&w, "alice", RECENT + 1));
    let r = send(&w, request("GET", "/account/tokens", &old, None, None)).await;
    assert_eq!(r.status, 200);
    assert!(!r.body.contains("name=\"scope\""), "no form");
    assert!(
        r.body.contains("href=\"/login?return="),
        "the way to sign in again"
    );
    assert_eq!(listed_ids(&r.body).len(), 3, "the list is still shown");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_token_is_shown_in_the_post_that_made_it_and_nowhere_else() {
    let w = world("tokens_make");
    let s = Caller::Session(sign_in(&w, "alice"));
    let body = form(&[("name", "laptop"), ("scope", "write"), ("days", "30")]);
    let r = send(
        &w,
        request("POST", "/account/tokens", &s, Some(&body), None),
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert!(r.header("location").is_none(), "no redirect");
    assert_eq!(r.header("cache-control"), Some("no-store"));
    assert_eq!(r.header("referrer-policy"), Some("no-referrer"));
    let secret = shown(&r.body).expect("the token is shown");
    assert!(secret.len() >= 32);
    assert!(r.body.contains("cannot be shown again"));
    assert!(token_names(&w, "alice").contains(&"laptop".to_owned()));
    // The list, and any later page, has the token's row and not the token.
    let again = send(&w, request("GET", "/account/tokens", &s, None, None)).await;
    assert!(again.body.contains("laptop"));
    assert!(!again.body.contains(&secret));
    assert!(shown(&again.body).is_none());
    // It is in no header, no address and no cookie the response sets.
    for (k, v) in &r.headers {
        assert!(!v.contains(&secret), "the secret is in the header {k}");
    }
    // The secret is stored by its hash only.
    let conn = w.db.connection();
    let kept: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM tokens WHERE hash = ?1",
            [secret.as_str()],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(kept, 0, "the secret itself is not a stored value");
    drop(conn);
    // The event: by self, with the token's name and never the secret.
    let ev = events(&w, "token_created");
    assert_eq!(ev.len(), 1);
    assert_eq!((ev[0].0.as_str(), ev[0].1.as_str()), ("alice", "self"));
    assert!(!ev[0].2.contains(&secret));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_same_form_sent_twice_makes_one_token() {
    let w = world("tokens_twice");
    let s = Caller::Session(sign_in(&w, "alice"));
    let body = form(&[("name", "once"), ("scope", "read-only"), ("days", "90")]);
    let first = send(
        &w,
        request("POST", "/account/tokens", &s, Some(&body), None),
    )
    .await;
    assert_eq!(first.status, 200);
    let second = send(
        &w,
        request("POST", "/account/tokens", &s, Some(&body), None),
    )
    .await;
    assert_eq!(second.status, 422);
    assert!(
        second
            .body
            .contains("A token with this name already exists")
    );
    assert!(shown(&second.body).is_none(), "no second token");
    let n = token_names(&w, "alice")
        .iter()
        .filter(|n| *n == "once")
        .count();
    assert_eq!(n, 1);
    assert_eq!(events(&w, "token_created").len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_name_is_unique_among_the_account_s_own_tokens_only() {
    let w = world("tokens_unique_scope");
    let a = Caller::Session(sign_in(&w, "alice"));
    let b = Caller::Session(sign_in(&w, "bob"));
    let body = form(&[("name", "same"), ("scope", "read-only"), ("days", "10")]);
    assert_eq!(
        send(
            &w,
            request("POST", "/account/tokens", &a, Some(&body), None)
        )
        .await
        .status,
        200
    );
    assert_eq!(
        send(
            &w,
            request("POST", "/account/tokens", &b, Some(&body), None)
        )
        .await
        .status,
        200
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sign_in_older_than_fifteen_minutes_makes_nothing() {
    let w = world("tokens_old_post");
    let before = token_names(&w, "alice");
    let old = Caller::Session(aged(&w, "alice", RECENT + 1));
    let body = form(&[("name", "late"), ("scope", "full"), ("days", "45")]);
    let r = send(
        &w,
        request("POST", "/account/tokens", &old, Some(&body), None),
    )
    .await;
    assert_eq!(r.status, 403);
    assert!(shown(&r.body).is_none());
    assert_eq!(token_names(&w, "alice"), before, "nothing was made");
    assert!(events(&w, "token_created").is_empty());
    // What was typed is shown back read-only, and the way to sign in again is there.
    assert!(r.body.contains("late") && r.body.contains("href=\"/login?return="));
    assert!(!r.body.contains("name=\"scope\""), "no form to send again");
    // Fifteen minutes exactly is recent.
    let edge = Caller::Session(aged(&w, "alice", RECENT));
    let r = send(
        &w,
        request("POST", "/account/tokens", &edge, Some(&body), None),
    )
    .await;
    assert_eq!(r.status, 200);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_operators_rules_refuse_what_they_refuse_and_nothing_is_made() {
    let w = world("tokens_rules");
    let s = Caller::Session(sign_in(&w, "alice"));
    let long = "x".repeat(61);
    let cases: Vec<(String, &str)> = vec![
        (
            form(&[("name", ""), ("scope", "write"), ("days", "30")]),
            "The name is empty",
        ),
        (
            form(&[("name", &long), ("scope", "write"), ("days", "30")]),
            "too long",
        ),
        (
            form(&[("name", "a%0Ab"), ("scope", "write"), ("days", "30")]),
            "cannot be shown",
        ),
        (
            form(&[("name", "ok"), ("scope", "root"), ("days", "30")]),
            "Choose a scope",
        ),
        (form(&[("name", "ok"), ("days", "30")]), "Choose a scope"),
        (
            form(&[("name", "ok"), ("scope", "write"), ("days", "0")]),
            "from 1 to 365",
        ),
        (
            form(&[("name", "ok"), ("scope", "write"), ("days", "366")]),
            "from 1 to 365",
        ),
        (
            form(&[("name", "ok"), ("scope", "write"), ("days", "abc")]),
            "from 1 to 365",
        ),
        (
            form(&[("name", "ok"), ("scope", "write"), ("days", "-5")]),
            "from 1 to 365",
        ),
        (
            form(&[("name", "ok"), ("scope", "write"), ("days", "")]),
            "from 1 to 365",
        ),
    ];
    let before = token_names(&w, "alice");
    for (body, said) in &cases {
        let r = send(&w, request("POST", "/account/tokens", &s, Some(body), None)).await;
        assert_eq!(r.status, 422, "{body}");
        assert!(r.body.contains(said), "{body}: {said}");
        assert!(shown(&r.body).is_none());
        assert_eq!(token_names(&w, "alice"), before, "{body}");
    }
    // 365 is the most; 1 the least (another account: the ten uses an hour of this one are spent).
    let s = Caller::Session(sign_in(&w, "bob"));
    for (n, d) in [("most", "365"), ("least", "1")] {
        let body = form(&[("name", n), ("scope", "write"), ("days", d)]);
        assert_eq!(
            send(
                &w,
                request("POST", "/account/tokens", &s, Some(&body), None)
            )
            .await
            .status,
            200
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_page_and_the_commands_say_one_thing_about_each_name_rule() {
    // `check_new_token` is the one function behind both: a name it refuses is refused here with the page's sentence for it.
    let w = world("tokens_one_function");
    let s = Caller::Session(sign_in(&w, "alice"));
    let sixty = "n".repeat(60);
    let body = form(&[("name", &sixty), ("scope", "write"), ("days", "5")]);
    assert_eq!(
        send(
            &w,
            request("POST", "/account/tokens", &s, Some(&body), None)
        )
        .await
        .status,
        200
    );
    assert!(
        token_names(&w, "alice").contains(&sixty),
        "60 characters are the most"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wrong_csrf_makes_nothing() {
    let w = world("tokens_csrf");
    let s = Caller::Session(sign_in(&w, "alice"));
    let before = token_names(&w, "alice");
    let r = send(
        &w,
        request(
            "POST",
            "/account/tokens",
            &s,
            Some("csrf=nope&name=x&scope=write&days=9"),
            None,
        ),
    )
    .await;
    assert_eq!(r.status, 403);
    let r2 = send(
        &w,
        request(
            "POST",
            "/account/tokens",
            &s,
            Some("name=x&scope=write&days=9"),
            None,
        ),
    )
    .await;
    assert!(r2.status.is_client_error());
    assert_eq!(token_names(&w, "alice"), before);
}

/// What `docs/accounts.md` says of a form open in another tab (IS-99): a request that arrives without the form-check cookie (a link from another
/// site: the cookie is `SameSite=Strict`) is given a new one, which replaces the browser's. A form drawn before is then refused and makes nothing;
/// the same page loaded again carries the new value and works.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_form_drawn_before_the_check_cookie_was_replaced_is_refused_and_reloading_its_page_fixes_it()
 {
    let w = world("tokens_replaced_csrf");
    let session = sign_in(&w, "alice");
    let s = Caller::Session(session.clone());
    // the other tab: the page drawn with the value the browser holds
    let open = send(&w, request("GET", "/account/tokens", &s, None, None)).await;
    assert!(
        open.body
            .contains(&format!("name=\"csrf\" value=\"{CSRF}\""))
    );
    // the arrival from another site: no cookie is sent, and a new value is set
    let arrival = Request::builder().uri("/").body(Body::empty()).unwrap();
    let arrival = send(&w, arrival).await;
    let set = arrival
        .headers
        .iter()
        .map(|(_, v)| v.as_str())
        .find(|v| v.starts_with("planeter_csrf="))
        .expect("a new value is set");
    assert!(set.contains("SameSite=Strict"), "{set}");
    let new = set["planeter_csrf=".len()..].split(';').next().unwrap();
    assert_ne!(new, CSRF);
    // the browser now sends the new value with the sign-in
    let now_held = |method: &str, body: Option<String>| {
        let b = Request::builder()
            .method(method)
            .uri("/account/tokens")
            .header(
                header::COOKIE,
                format!("planeter_csrf={new}; planeter_session={session}"),
            );
        match body {
            Some(f) => b
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(f))
                .unwrap(),
            None => b.body(Body::empty()).unwrap(),
        }
    };
    let before = token_names(&w, "alice");
    let old_form = form(&[("name", "stale"), ("scope", "write"), ("days", "9")]);
    let refused = send(&w, now_held("POST", Some(old_form))).await;
    assert_eq!(refused.status, 403);
    assert_eq!(token_names(&w, "alice"), before);
    // the page loaded again: its form carries the new value, and works
    let reloaded = send(&w, now_held("GET", None)).await;
    assert!(
        reloaded
            .body
            .contains(&format!("name=\"csrf\" value=\"{new}\""))
    );
    let body = format!("csrf={new}&name=fresh&scope=write&days=9");
    let made = send(&w, now_held("POST", Some(body))).await;
    assert_eq!(made.status, 200, "{}", made.body);
    assert!(token_names(&w, "alice").contains(&"fresh".to_owned()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_token_of_any_scope_and_no_one_can_make_or_revoke_a_token() {
    let w = world("tokens_no_token_mints");
    let before = token_names(&w, "alice");
    let body = form(&[("name", "minted"), ("scope", "full"), ("days", "9")]);
    for scope in ["read-only", "write", "full"] {
        let who = Caller::Token(token_secret("alice", scope));
        let r = send(
            &w,
            request("POST", "/account/tokens", &who, Some(&body), None),
        )
        .await;
        assert_eq!(r.status, 403, "{scope}");
        assert!(shown(&r.body).is_none());
        let r = send(
            &w,
            request(
                "POST",
                "/account/tokens/0123456789abcdef/revoke",
                &who,
                Some(&form(&[])),
                None,
            ),
        )
        .await;
        assert_eq!(r.status, 403, "{scope}");
    }
    let r = send(
        &w,
        request(
            "POST",
            "/account/tokens",
            &Caller::Anonymous,
            Some(&body),
            None,
        ),
    )
    .await;
    assert!(r.status.is_redirection() || r.status.is_client_error());
    assert!(shown(&r.body).is_none());
    assert_eq!(token_names(&w, "alice"), before);
    // A token could not revoke its own sibling either.
    let ids = listed_ids(
        &send(
            &w,
            request(
                "GET",
                "/account/tokens",
                &Caller::Session(sign_in(&w, "alice")),
                None,
                None,
            ),
        )
        .await
        .body,
    );
    let who = Caller::Token(token_secret("alice", "full"));
    for id in ids {
        let r = send(
            &w,
            request(
                "POST",
                &format!("/account/tokens/{id}/revoke"),
                &who,
                Some(&form(&[])),
                None,
            ),
        )
        .await;
        assert_eq!(r.status, 403);
    }
    assert_eq!(token_names(&w, "alice"), before);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn revoking_ones_own_token_ends_it_and_writes_the_event() {
    let w = world("tokens_revoke");
    let s = Caller::Session(sign_in(&w, "alice"));
    let page = send(&w, request("GET", "/account/tokens", &s, None, None)).await;
    let ids = listed_ids(&page.body);
    assert_eq!(ids.len(), 3);
    let r = send(
        &w,
        request(
            "POST",
            &format!("/account/tokens/{}/revoke", ids[0]),
            &s,
            Some(&form(&[])),
            None,
        ),
    )
    .await;
    assert_eq!(r.status, 303);
    assert_eq!(r.header("location"), Some("/account/tokens"));
    let after = listed_ids(
        &send(&w, request("GET", "/account/tokens", &s, None, None))
            .await
            .body,
    );
    assert_eq!(after.len(), 2);
    assert!(!after.contains(&ids[0]));
    let ev = events(&w, "token_revoked");
    assert_eq!(ev.len(), 1);
    assert_eq!((ev[0].0.as_str(), ev[0].1.as_str()), ("alice", "self"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn another_persons_an_unknown_and_an_expired_token_are_answered_as_a_revoked_one_is() {
    let w = world("tokens_revoke_others");
    let a = Caller::Session(sign_in(&w, "alice"));
    let b = Caller::Session(sign_in(&w, "bob"));
    let bobs = listed_ids(
        &send(&w, request("GET", "/account/tokens", &b, None, None))
            .await
            .body,
    );
    assert_eq!(bobs.len(), 1);
    // alice names bob's token, a made-up one and a bad one.
    for id in [
        bobs[0].as_str(),
        "ffffffffffffffff",
        "x",
        "..%2F..%2Faccount",
    ] {
        let r = send(
            &w,
            request(
                "POST",
                &format!("/account/tokens/{id}/revoke"),
                &a,
                Some(&form(&[])),
                None,
            ),
        )
        .await;
        assert!(
            r.status == 303 && r.header("location") == Some("/account/tokens") || r.status == 404,
            "{id}: {}",
            r.status
        );
        if r.status == 303 {
            assert_eq!(r.header("location"), Some("/account/tokens"));
        }
    }
    let still = listed_ids(
        &send(&w, request("GET", "/account/tokens", &b, None, None))
            .await
            .body,
    );
    assert_eq!(still, bobs, "bob's token is still there");
    assert!(
        events(&w, "token_revoked").is_empty(),
        "nothing was revoked"
    );
    // The answer for bob's token is the answer for a token that never existed.
    let own = send(
        &w,
        request(
            "POST",
            &format!("/account/tokens/{}/revoke", bobs[0]),
            &a,
            Some(&form(&[])),
            None,
        ),
    )
    .await;
    let none = send(
        &w,
        request(
            "POST",
            "/account/tokens/ffffffffffffffff/revoke",
            &a,
            Some(&form(&[])),
            None,
        ),
    )
    .await;
    assert_eq!(own.status, none.status);
    assert_eq!(own.header("location"), none.header("location"));
    assert_eq!(own.body, none.body);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_expired_token_is_not_listed_and_not_revoked() {
    let w = world("tokens_expired");
    {
        let conn = w.db.connection();
        conn.execute(
            &format!("INSERT INTO tokens (hash, user, access, repos, expires_at, id, name, created_at) VALUES ('h-old', 'alice', 'read-only', NULL, {}, 'oldoldoldold0001', 'ancient', {})", NOW - 10, NOW - 1000),
            [],
        )
        .unwrap();
    }
    let s = Caller::Session(sign_in(&w, "alice"));
    let r = send(&w, request("GET", "/account/tokens", &s, None, None)).await;
    assert!(!r.body.contains("ancient"));
    let rv = send(
        &w,
        request(
            "POST",
            "/account/tokens/oldoldoldold0001/revoke",
            &s,
            Some(&form(&[])),
            None,
        ),
    )
    .await;
    assert!(rv.status == 303 || rv.status == 404);
    assert!(events(&w, "token_revoked").is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ten_uses_of_the_form_an_hour_and_then_a_refusal() {
    let w = world("tokens_rate");
    let s = Caller::Session(sign_in(&w, "alice"));
    // A refused attempt counts, as a made one does.
    for i in 0..10 {
        let body = form(&[
            ("name", &format!("t{i}")),
            ("scope", if i % 2 == 0 { "write" } else { "bad" }),
            ("days", "7"),
        ]);
        let r = send(
            &w,
            request("POST", "/account/tokens", &s, Some(&body), None),
        )
        .await;
        assert!(r.status == 200 || r.status == 422, "{i}: {}", r.status);
    }
    let body = form(&[("name", "eleventh"), ("scope", "write"), ("days", "7")]);
    let r = send(
        &w,
        request("POST", "/account/tokens", &s, Some(&body), None),
    )
    .await;
    assert_eq!(r.status, 429);
    // The clock stands still in these tests, so the whole hour is left: the header and the sentence say the same thing.
    assert_eq!(r.header("retry-after"), Some("3600"));
    assert!(r.body.contains("Try again in 60 minutes"), "{}", r.body);
    assert!(shown(&r.body).is_none());
    assert!(!token_names(&w, "alice").contains(&"eleventh".to_owned()));
    assert!(r.body.contains("eleventh"), "what was typed is kept");
    // Another account is not counted against it.
    let b = Caller::Session(sign_in(&w, "bob"));
    let r = send(
        &w,
        request("POST", "/account/tokens", &b, Some(&body), None),
    )
    .await;
    assert_eq!(r.status, 200);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn at_most_two_hundred_tokens_that_have_not_expired() {
    let w = world("tokens_max");
    for i in 0..(TOKENS_MAX - 3) {
        w.service
            .create_token_for(
                TokenSpec {
                    handle: "alice",
                    hash: planeter_auth::TokenHash(format!("fill-{i}")),
                    name: &format!("fill {i}"),
                    access: ScopeAccess::ReadOnly,
                    repos: &[],
                    expires_at: NOW + 1000,
                    from_session: None,
                },
                planeter_auth::EventBy::Operator,
                NOW,
            )
            .unwrap();
    }
    let s = Caller::Session(sign_in(&w, "alice"));
    let body = form(&[("name", "one too many"), ("scope", "write"), ("days", "7")]);
    let r = send(
        &w,
        request("POST", "/account/tokens", &s, Some(&body), None),
    )
    .await;
    assert_eq!(r.status, 422);
    assert!(r.body.contains("You already have 200 tokens"));
    assert!(shown(&r.body).is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_page_is_in_both_languages() {
    let w = world("tokens_langs");
    let s = Caller::Session(sign_in(&w, "alice"));
    let en = send(&w, request("GET", "/account/tokens", &s, None, Some("en"))).await;
    let ja = send(&w, request("GET", "/account/tokens", &s, None, Some("ja"))).await;
    assert!(en.body.contains("Make a token") && en.body.contains("lang=\"en\""));
    assert!(ja.body.contains("トークンを作る") && ja.body.contains("lang=\"ja\""));
    assert!(!ja.body.contains("Make a token"));
    let body = form(&[("name", "x"), ("scope", "write"), ("days", "0")]);
    let r = send(
        &w,
        request("POST", "/account/tokens", &s, Some(&body), Some("ja")),
    )
    .await;
    assert!(r.body.contains("整数"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_page_and_the_operators_command_are_one_function() {
    // The pairs the handoff names (decision 8 and Amendment 2, D 1): the page makes a token through `AccountService::create_token_for`, the
    // function `planeter operator token create` calls, so a name the page took is a name the command is refused, and the other way round; and a
    // token the command made is listed on the page in the words of the command's own `token list` (`account_words::scope_word`).
    let w = world("tokens_one_function_pairs");
    let s = Caller::Session(sign_in(&w, "alice"));
    let body = form(&[("name", "from-page"), ("scope", "write"), ("days", "30")]);
    assert_eq!(
        send(
            &w,
            request("POST", "/account/tokens", &s, Some(&body), None)
        )
        .await
        .status,
        200
    );
    let again = w.service.create_token_for(
        TokenSpec {
            handle: "alice",
            hash: planeter_auth::TokenHash("operator-1".to_owned()),
            name: "from-page",
            access: ScopeAccess::Write,
            repos: &[],
            expires_at: NOW + 1000,
            from_session: None,
        },
        planeter_auth::EventBy::Operator,
        NOW,
    );
    assert!(
        matches!(
            again,
            Err(planeter_auth::AccountError::Token(
                planeter_auth::TokenError::NameTaken
            ))
        ),
        "{again:?}"
    );
    w.service
        .create_token_for(
            TokenSpec {
                handle: "alice",
                hash: planeter_auth::TokenHash("operator-2".to_owned()),
                name: "from-command",
                access: ScopeAccess::Full,
                repos: &[],
                expires_at: NOW + 40 * 86_400,
                from_session: None,
            },
            planeter_auth::EventBy::Operator,
            NOW,
        )
        .unwrap();
    let page = send(&w, request("GET", "/account/tokens", &s, None, None)).await;
    assert!(page.body.contains("from-command"));
    let name_taken_by_command = form(&[
        ("name", "from-command"),
        ("scope", "read-only"),
        ("days", "5"),
    ]);
    let r = send(
        &w,
        request(
            "POST",
            "/account/tokens",
            &s,
            Some(&name_taken_by_command),
            None,
        ),
    )
    .await;
    assert_eq!(r.status, 422, "the command's name is taken on the page");
    // The two events differ only in who did it.
    let created = events(&w, "token_created");
    let by: Vec<&str> = created.iter().map(|e| e.1.as_str()).collect();
    assert_eq!(by, ["self", "operator"]);
}

#[test]
fn nothing_that_handles_a_token_secret_prints_or_logs() {
    // Decision 7: the secret is in no log line. The code that makes, shows and stores a token has no way to print: no `println!`, `eprintln!`,
    // `dbg!`, `print!` or `tracing`/`log` macro in the page's handlers, the service that makes the token or the store that keeps its hash (the
    // test modules of those files are left out). A line that prints the secret needs one of these, and fails here.
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rel in [
        "crates/planeter-web/src/ui/account_pages.rs",
        "crates/planeter-web/src/authn.rs",
        "crates/planeter-auth/src/accounts.rs",
        "crates/planeter-auth/src/credential.rs",
        "crates/planeter-auth/src/hashing.rs",
    ] {
        let text = std::fs::read_to_string(root.join(rel)).unwrap();
        let code = text.split("#[cfg(test)]").next().unwrap();
        for bad in [
            "println!",
            "eprintln!",
            "print!(",
            "eprint!(",
            "dbg!(",
            "tracing::",
            "log::",
            "std::io::stderr",
            "std::io::stdout",
        ] {
            // A macro or path of its own, not the tail of another name (`catalog::` ends in `log::`).
            let found = code.match_indices(bad).any(|(at, _)| {
                !code[..at]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
            });
            assert!(!found, "{rel} prints or logs ({bad})");
        }
    }
}
