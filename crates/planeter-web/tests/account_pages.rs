//! A person's own pages (`/account/**`, RFC 014 Amendment 2, D; the handoff `account-pages-tokens-handoff-v1`, decisions 1–5, 14): the five
//! answers for **every** route of the class and every kind of caller (the table), the two headers on every response and every status, no
//! OpenAPI path, the reserved word, and the overview itself in both languages. The real router over SQLite stores; no prikk.

#[path = "common/account_world.rs"]
mod account_world;

use std::collections::BTreeSet;

use account_world::{Caller, NOW, World, request, send, sign_in, token_secret, world};
use planeter_auth::AccountStore as _;
use planeter_core::Action;
use planeter_web::routes::Class;

/// Every route of the registry whose class is the person's own account, with its methods.
fn account_routes() -> Vec<(String, Vec<&'static str>)> {
    planeter_web::registry()
        .table()
        .iter()
        .filter(|e| matches!(e.class, Class::Authorized(Action::ManageOwnAccount)))
        .map(|e| (e.path.to_owned(), e.methods.to_vec()))
        .collect()
}

/// A route pattern made concrete (a made-up public id where the route names a token).
fn concrete(pattern: &str) -> String {
    pattern.replace("{id}", "0123456789abcdef")
}

#[test]
fn the_class_and_the_path_go_together() {
    // Every route under `/account` has the class, and every route of the class is under `/account`: a route registered without the class (or a
    // route of the class outside the path) is found here.
    let reg = planeter_web::registry();
    let mut under = BTreeSet::new();
    let mut classed = BTreeSet::new();
    for e in reg.table() {
        if planeter_web::headers::is_account_path(e.path) {
            under.insert(e.path);
        }
        if matches!(e.class, Class::Authorized(Action::ManageOwnAccount)) {
            classed.insert(e.path);
        }
    }
    assert!(under.contains("/account"), "the overview is registered");
    assert_eq!(
        under, classed,
        "the routes under /account and the routes of the class ManageOwnAccount are the same"
    );
    // No path of the class names a person: nothing but the route's own words and a token's public id.
    for p in &classed {
        assert!(
            !p.contains("{owner}")
                && !p.contains("{handle}")
                && !p.contains("{user}")
                && !p.contains("{name}"),
            "{p} names an account in its path"
        );
    }
}

/// The five answers, for every route and every method, as a table (printed with `--nocapture`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_five_answers_for_every_account_route_and_every_caller() {
    let w = world("account-pages-five-answers");
    let routes = account_routes();
    assert!(!routes.is_empty());
    let alice = sign_in(&w, "alice");
    // bob is disabled after his session was made: the old session is the "disabled account's old session".
    let bobs_old = sign_in(&w, "bob");
    assert!(
        w.accounts
            .disable(&planeter_store::UserId::new("bob"), "test", NOW)
            .unwrap()
    );
    let callers: Vec<(&str, Caller)> = vec![
        ("anonymous", Caller::Anonymous),
        (
            "read-only token",
            Caller::Token(token_secret("alice", "read-only")),
        ),
        ("write token", Caller::Token(token_secret("alice", "write"))),
        ("full token", Caller::Token(token_secret("alice", "full"))),
        ("disabled account's old session", Caller::Session(bobs_old)),
        (
            "disabled account's token",
            Caller::Token(token_secret("bob", "full")),
        ),
        ("the person's session", Caller::Session(alice)),
    ];
    let mut table = String::from("route | method | caller | status | where\n");
    for (pattern, methods) in &routes {
        let uri = concrete(pattern);
        for m in methods {
            for (label, who) in &callers {
                // A form is sent with its CSRF field; what a refusal of the form itself looks like is the next test.
                let mut form = (*m == "POST").then_some(format!("csrf={}", account_world::CSRF));
                if *m == "POST" && pattern == "/account/tokens" {
                    // A form that is whole: the person's answer is the token, shown once. (Each caller makes a new name: a name is unique.)
                    form = form.map(|f| {
                        format!(
                            "{f}&name=five-{}&scope=read-only&days=30",
                            label.replace(' ', "-").replace('\'', "")
                        )
                    });
                }
                if *m == "POST" && pattern == "/account/password" {
                    // A form that is whole and right: the person's answer is the change (the sign-in that makes it stays).
                    form = form.map(|f| format!("{f}&current=pw&new=a-new-password-of-five-7&again=a-new-password-of-five-7"));
                }
                let r = send(&w, request(m, &uri, who, form.as_deref(), Some("en"))).await;
                let loc = r.header("location").unwrap_or("").to_owned();
                table.push_str(&format!(
                    "{pattern} | {m} | {label} | {} | {loc}\n",
                    r.status.as_u16()
                ));
                match *label {
                    "anonymous" | "disabled account's old session" | "disabled account's token" => {
                        assert_eq!(r.status.as_u16(), 303, "{m} {pattern} as {label}");
                        assert!(
                            loc.starts_with("/login"),
                            "{m} {pattern} as {label}: sent to {loc}"
                        );
                        assert!(
                            !r.body.contains("alice") && !r.body.contains("bob"),
                            "the redirect says nothing about the account"
                        );
                    }
                    "read-only token" | "write token" | "full token" => {
                        assert_eq!(r.status.as_u16(), 403, "{m} {pattern} as {label}");
                        assert!(
                            r.body.contains("a person signed in with a browser"),
                            "{m} {pattern} as {label}: the page says what the pages are for: {}",
                            r.body
                        );
                    }
                    _ => {
                        // The person is answered: a page, or (a revoke of a token that is not there) the list again.
                        assert!(
                            r.status.is_success() || r.status.as_u16() == 303,
                            "{m} {pattern} as the person: {} {}",
                            r.status,
                            r.body
                        );
                    }
                }
                // Both headers, whatever the status.
                assert_eq!(
                    r.header("cache-control"),
                    Some("no-store"),
                    "{m} {pattern} as {label}"
                );
                assert_eq!(
                    r.header("referrer-policy"),
                    Some("no-referrer"),
                    "{m} {pattern} as {label}"
                );
            }
        }
    }
    if let Ok(path) = std::env::var("FIVE_ANSWERS_TABLE") {
        std::fs::write(path, &table).unwrap();
    }
    println!("{table}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_response_under_account_has_both_headers_whatever_the_status() {
    let w = world("account-pages-headers");
    let alice = sign_in(&w, "alice");
    let mut seen = BTreeSet::new();
    let cases: Vec<(&str, &str, Caller)> = vec![
        ("GET", "/account", Caller::Session(alice.clone())), // 200
        ("GET", "/account", Caller::Anonymous),              // 303
        (
            "GET",
            "/account",
            Caller::Token(token_secret("alice", "full")),
        ), // 403
        (
            "GET",
            "/account/zzz-no-such-page",
            Caller::Session(alice.clone()),
        ), // 404
        ("GET", "/account/zzz-no-such-page", Caller::Anonymous), // 404
        ("POST", "/account", Caller::Session(alice.clone())), // 405
        ("PUT", "/account", Caller::Anonymous),              // 405
        ("GET", "/account/", Caller::Session(alice)),        // whatever it is
    ];
    for (m, uri, who) in cases {
        let r = send(
            &w,
            request(m, uri, &who, (m == "POST").then_some(""), Some("en")),
        )
        .await;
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
    for s in [200u16, 303, 403, 404, 405] {
        assert!(seen.contains(&s), "the cases reach {s}: {seen:?}");
    }
    // The layer is by path: another page keeps the policy it had (a repository page is private, not no-store).
    let r = send(
        &w,
        request("GET", "/", &Caller::Anonymous, None, Some("en")),
    )
    .await;
    assert_ne!(r.header("cache-control"), Some("no-store"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_pages_are_not_an_api_no_openapi_path_begins_with_account() {
    let w = world("account-pages-openapi");
    let r = send(
        &w,
        request(
            "GET",
            "/api/v1/openapi.json",
            &Caller::Anonymous,
            None,
            None,
        ),
    )
    .await;
    assert!(r.status.is_success());
    let doc: serde_json::Value = serde_json::from_str(&r.body).unwrap();
    let paths = doc["paths"].as_object().expect("the document has paths");
    assert!(!paths.is_empty());
    for p in paths.keys() {
        assert!(
            !p.starts_with("/account"),
            "{p} is an OpenAPI path under /account"
        );
        assert!(!p.contains("/account"), "{p} names an account page");
    }
    // The pages have no JSON either: asked for JSON, the overview is still the page (or a refusal), never a JSON body.
    let alice = sign_in(&w, "alice");
    let mut req = request("GET", "/account", &Caller::Session(alice), None, None);
    req.headers_mut()
        .insert("accept", "application/json".parse().unwrap());
    let r = send(&w, req).await;
    assert!(
        r.header("content-type")
            .unwrap_or("")
            .starts_with("text/html")
    );
}

#[test]
fn account_is_a_word_of_the_server_and_a_new_handle_may_not_be_it() {
    use planeter_core::creation::{HandleError, check_new_handle};
    use planeter_web::creation::{is_reserved, reserved_from, reserved_words};
    assert!(reserved_words().contains("account"));
    assert_eq!(
        check_new_handle("account", &is_reserved),
        Err(HandleError::Reserved)
    );
    assert!(check_new_handle("accountant", &is_reserved).is_ok());
    // The word comes from the route: without the route the word is not reserved (this is what fails if the route is not registered).
    let reg = planeter_web::registry();
    let all: Vec<&str> = reg.table().iter().map(|e| e.path).collect();
    assert!(reserved_from(&all).contains("account"));
    let without: Vec<&str> = all
        .iter()
        .copied()
        .filter(|p| !p.starts_with("/account"))
        .collect();
    assert!(
        !reserved_from(&without).contains("account"),
        "with no route under /account the word is free: the reservation is the route's"
    );
}

#[test]
fn the_service_refuses_to_make_an_account_named_account_and_reports_an_existing_one_without_renaming_it()
 {
    let w = world("account-pages-reserved");
    let refused = w.service.create_account(
        "account",
        "Account",
        None,
        planeter_auth::EventBy::Operator,
        NOW,
    );
    assert!(
        matches!(
            &refused,
            Err(planeter_auth::AccountError::Handle(
                planeter_core::creation::HandleError::Reserved
            ))
        ),
        "{refused:?}"
    );
    // An account that existed before the word was the server's (made by the store, which has no such rule).
    use planeter_auth::{Account, AccountStore};
    w.accounts
        .upsert(Account::local("account", "Before", None))
        .unwrap();
    assert_eq!(
        w.service.reserved_handles().unwrap(),
        vec!["account".to_owned()]
    );
    // It is not renamed: it is still there under its handle, and it still works.
    let shown = w
        .service
        .show_account("account", 0)
        .unwrap()
        .expect("still there");
    assert_eq!(shown.row.handle, "account");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_overview_says_who_the_person_is_and_how_the_account_signs_in_in_both_languages() {
    let w = world("account-pages-overview");
    let alice = sign_in(&w, "alice");
    for (lang, h1, nav, password_label, yes, state_label, active) in [
        (
            "en",
            "Your account",
            "Your account pages",
            "Password",
            "yes",
            "State",
            "active",
        ),
        (
            "ja",
            "あなたのアカウント",
            "あなたのアカウントのページ",
            "パスワード",
            "あり",
            "状態",
            "有効",
        ),
    ] {
        let r = send(
            &w,
            request(
                "GET",
                "/account",
                &Caller::Session(alice.clone()),
                None,
                Some(lang),
            ),
        )
        .await;
        assert_eq!(r.status.as_u16(), 200);
        assert_eq!(r.body.matches("<h1").count(), 1, "one h1 ({lang})");
        assert!(
            r.body.contains(&format!("<h1>{h1}</h1>")),
            "{lang}: {}",
            r.body
        );
        assert!(
            r.body
                .contains(&format!("<nav class=\"account\" aria-label=\"{nav}\"")),
            "{lang}: the navigation is labelled"
        );
        assert!(
            r.body.contains("aria-current=\"page\""),
            "the current page is marked"
        );
        assert!(r.body.contains("<bdi>alice</bdi>"), "the handle ({lang})");
        assert!(r.body.contains("alice the person"), "the name ({lang})");
        assert!(
            r.body
                .contains(&format!("<dt>{password_label}</dt>\n<dd>{yes}</dd>")),
            "{lang}: a password, yes"
        );
        assert!(
            r.body
                .contains(&format!("<dt>{state_label}</dt>\n<dd>{active}</dd>")),
            "{lang}: active"
        );
        assert!(!r.body.contains("<script"), "no script ({lang})");
        assert!(
            !r.body.contains("h:pw") && !r.body.contains("tok-alice"),
            "no hash and no secret"
        );
    }
    // A provider link turns the second answer to yes.
    use planeter_auth::AccountStore;
    let before = send(
        &w,
        request(
            "GET",
            "/account",
            &Caller::Session(alice.clone()),
            None,
            Some("en"),
        ),
    )
    .await;
    assert!(
        before
            .body
            .contains("Sign-in provider linked</dt>\n<dd>no</dd>")
    );
    w.accounts
        .link_oidc(
            "https://issuer.example",
            "subject-1",
            planeter_store::UserId::new("alice"),
        )
        .unwrap();
    let after = send(
        &w,
        request("GET", "/account", &Caller::Session(alice), None, Some("en")),
    )
    .await;
    assert!(
        after
            .body
            .contains("Sign-in provider linked</dt>\n<dd>yes</dd>"),
        "{}",
        after.body
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_header_has_one_link_to_the_account_for_a_signed_in_person_and_its_name_is_the_same_for_everybody()
 {
    let w: World = world("account-pages-header-link");
    let alice = sign_in(&w, "alice");
    let bob = sign_in(&w, "bob");
    let link_text = |body: &str| -> String {
        let i = body
            .find("<a href=\"/account\">")
            .expect("the link is there")
            + "<a href=\"/account\">".len();
        body[i..i + body[i..].find("</a>").unwrap()].to_owned()
    };
    let a = send(
        &w,
        request("GET", "/", &Caller::Session(alice), None, Some("en")),
    )
    .await;
    let b = send(
        &w,
        request("GET", "/", &Caller::Session(bob), None, Some("en")),
    )
    .await;
    assert_eq!(a.body.matches("href=\"/account\"").count(), 1, "one link");
    assert_eq!(link_text(&a.body), "Your account");
    assert_eq!(
        link_text(&a.body),
        link_text(&b.body),
        "the same name of the link for everybody"
    );
    let anon = send(
        &w,
        request("GET", "/", &Caller::Anonymous, None, Some("en")),
    )
    .await;
    assert!(
        !anon.body.contains("href=\"/account\""),
        "an anonymous visitor is offered no link"
    );
    let ja = send(
        &w,
        request(
            "GET",
            "/",
            &Caller::Session(sign_in(&w, "alice")),
            None,
            Some("ja"),
        ),
    )
    .await;
    assert_eq!(link_text(&ja.body), "あなたのアカウント");
}
