//! The way back after a sign-in (RFC 014 Amendment 2, D 5; the handoff `account-pages-tokens-handoff-v1`, decision 10): a person sent to the
//! sign-in page from a page of their own account comes back to it, through **both** sign-in paths, by a code from a **fixed list** and never by a
//! value of the request. A made-up value, an address, a path, a long string and a missing code all end on the home page; a sign-in always makes a
//! new session. Through the real router over SQLite stores and the in-process provider rig of the other sign-in tests.
//!
//! And **the answer to a successful provider callback** (RFC 014 Amendment 3, B): not a redirect but a page of planeter's own that moves on
//! by itself, because the navigation that reaches the callback may be another site's and a redirect after it would carry no `Strict`
//! cookie. What a browser does with it is `tools/browser-gate`'s to show; here is what the answer holds.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use tower::ServiceExt;

use planeter_auth::{
    Account, AccountStore, Authenticator, OidcConfig, OidcProvider, PasswordHash, PasswordHasher,
    SessionStore, Sha256TokenHasher,
};
use planeter_core::{
    FetchError, FetchRequest, HostingService, HttpsFetcher, NullAuditSink, ReadService,
};
use planeter_store::{
    InMemoryMembershipStore, InMemoryRepositoryStore, MembershipStore, RepositoryStore, UserId,
};
use planeter_store_sqlite::SqliteDb;
use planeter_store_sqlite::{SqliteAccountStore, SqliteCredentialStore, SqliteSessionStore};
use planeter_web::way_back::WayBack;
use planeter_web::{AppState, BlockingGate, ContentOrigin, PrikkGate, router};

// the structural rules of every page (RFC 012), for the page that only a provider's callback can reach
#[allow(dead_code)]
#[path = "structure/dom.rs"]
mod dom;
#[allow(dead_code)]
#[path = "structure/rules.rs"]
mod rules;

const NOW: u64 = 1_000_000;
const ISSUER: &str = "https://idp.example";
const CLIENT: &str = "planeter-client";
const CSRF: &str = "fixed-csrf-token-for-the-tests";
const KEY_PEM: &str = "-----BEGIN PRIVATE KEY-----
MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgopZeFiRGZXWvz9h4
G2WRp6WFSymfcUW7Kavsub8xSMehRANCAATQ+QQEj43jJBGpA4RYiR3l6Pnckdxw
BXaTdqRaPA7mOrNmL/VGO0eeJS9V/25SRXPdRAdaGWs75OxYcjsHqSZV
-----END PRIVATE KEY-----";
const JWK_X: &str = "0PkEBI-N4yQRqQOEWIkd5ej53JHccAV2k3akWjwO5jo";
const JWK_Y: &str = "s2Yv9UY7R54lL1X_blJFc91EB1oZazvk7FhyOwepJlU";

struct Stub;
impl PasswordHasher for Stub {
    fn hash(&self, password: &str) -> PasswordHash {
        PasswordHash(format!("h:{password}"))
    }
    fn verify(&self, password: &str, hash: &PasswordHash) -> bool {
        hash.0 == format!("h:{password}")
    }
}

#[derive(Default)]
struct Mock(Mutex<HashMap<String, Vec<u8>>>);
impl HttpsFetcher for Mock {
    fn fetch(&self, req: &FetchRequest) -> Result<Vec<u8>, FetchError> {
        self.0
            .lock()
            .unwrap()
            .get(&req.url)
            .cloned()
            .ok_or_else(|| FetchError::Transport(format!("no route for {}", req.url)))
    }
}

struct World {
    router: Router,
    fetcher: Arc<Mock>,
    sessions: Arc<SqliteSessionStore>,
}

fn world(name: &str) -> World {
    let db = SqliteDb::open_in_memory().unwrap();
    let accounts = Arc::new(SqliteAccountStore::new(db.clone()).unwrap());
    accounts
        .upsert(Account::local("alice", "Alice", Some(Stub.hash("pw"))))
        .unwrap();
    accounts
        .link_oidc(ISSUER, "user-42", UserId::new("alice"))
        .unwrap();
    let creds = Arc::new(SqliteCredentialStore::new(db.clone()).unwrap());
    let sessions = Arc::new(SqliteSessionStore::new(db).unwrap());
    let auth = Arc::new(
        Authenticator::new(accounts, creds, Arc::new(Stub), Arc::new(Sha256TokenHasher))
            .with_clock(|| NOW),
    );
    let fetcher = Arc::new(Mock::default());
    fetcher.0.lock().unwrap().insert(
        format!("{ISSUER}/.well-known/openid-configuration"),
        format!(r#"{{"issuer":"{ISSUER}","authorization_endpoint":"{ISSUER}/auth","token_endpoint":"{ISSUER}/token","jwks_uri":"{ISSUER}/jwks"}}"#).into_bytes(),
    );
    fetcher.0.lock().unwrap().insert(
        format!("{ISSUER}/jwks"),
        format!(r#"{{"keys":[{{"kty":"EC","crv":"P-256","x":"{JWK_X}","y":"{JWK_Y}","kid":"k1","alg":"ES256","use":"sig"}}]}}"#).into_bytes(),
    );
    let oidc = Arc::new(OidcProvider::new(
        OidcConfig {
            issuer: ISSUER.into(),
            client_id: CLIENT.into(),
            client_secret: None,
            redirect_uri: "https://forge.example/login/oidc/callback".into(),
        },
        fetcher.clone(),
    ));
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&root);
    let store: Arc<dyn RepositoryStore> = Arc::new(InMemoryRepositoryStore::new());
    let hosting = Arc::new(HostingService::new(root, store));
    let membership: Arc<dyn MembershipStore> = Arc::new(InMemoryMembershipStore::new());
    let read = Arc::new(ReadService::new(
        hosting,
        membership,
        Arc::new(NullAuditSink),
    ));
    let state = AppState {
        read,
        gate: Arc::new(PrikkGate::default()),
        auth_gate: Arc::new(BlockingGate::auth_default()),
        auth,
        content_origin: ContentOrigin::new("https://raw.planeter.example"),
        sessions: sessions.clone(),
        now_unix: || NOW,
        login_throttle: Arc::new(planeter_auth::LoginThrottle::default()),
        ip_throttle: Arc::new(planeter_auth::LoginThrottle::new(20, 15 * 60)),
        trusted_proxies: Arc::new(planeter_web::TrustedProxies::default()),
        oidc: Some(oidc),
        transport: None,
        creation: None,
    };
    World {
        router: router(state),
        fetcher,
        sessions,
    }
}

async fn send(w: &World, req: Request<Body>) -> axum::response::Response {
    w.router.clone().oneshot(req).await.unwrap()
}

async fn text(resp: axum::response::Response) -> String {
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn set_cookie_of(resp: &axum::response::Response, name: &str) -> Option<String> {
    resp.headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find_map(|c| {
            c.strip_prefix(&format!("{name}="))
                .map(|v| v.split(';').next().unwrap_or("").to_owned())
        })
}

fn location(resp: &axum::response::Response) -> String {
    resp.headers()
        .get(header::LOCATION)
        .map(|v| v.to_str().unwrap().to_owned())
        .unwrap_or_default()
}

/// Where a page moves on to by itself: the address of its one `<meta http-equiv="refresh">`, which must wait no time.
fn moves_to(page: &str) -> String {
    let marker = r#"<meta http-equiv="refresh" content="0; url="#;
    assert_eq!(page.matches("http-equiv").count(), 1, "{page}");
    let rest = page.split_once(marker).expect("a refresh").1;
    rest.split_once('"').unwrap().0.to_owned()
}

fn set_cookies(resp: &axum::response::Response) -> Vec<String> {
    resp.headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|v| v.to_str().unwrap().to_owned())
        .collect()
}

/// Percent-encode a form or query value (everything but unreserved characters).
fn enc(v: &str) -> String {
    let mut out = String::new();
    for b in v.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// What a person could be made to send as a way back: none of it is on the fixed list.
fn made_up() -> Vec<String> {
    vec![
        "https://evil.example/".into(),
        "//evil.example".into(),
        "/account/../x".into(),
        "/account/tokens".into(),
        "ACCOUNT-TOKENS".into(),
        "account-tokens/".into(),
        "x".repeat(5000),
        String::new(),
        "account-tokens&return=https://evil.example".into(),
    ]
}

async fn password_sign_in(w: &World, back: Option<&str>) -> axum::response::Response {
    let mut form = format!("csrf={CSRF}&username=alice&password=pw");
    if let Some(b) = back {
        form.push_str(&format!("&return={}", enc(b)));
    }
    send(
        w,
        Request::builder()
            .method("POST")
            .uri("/login")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(header::COOKIE, format!("planeter_csrf={CSRF}"))
            .body(Body::from(form))
            .unwrap(),
    )
    .await
}

/// A provider sign-in: the start (with `?return=` when `back` is given, the value encoded) and the callback. Returns the start's and the
/// callback's responses.
async fn provider_sign_in(
    w: &World,
    back: Option<&str>,
) -> (axum::response::Response, axum::response::Response) {
    provider_sign_in_with(w, back, "", &[]).await
}

/// [`provider_sign_in`] with more on the callback request: text appended to its query, and headers (a `cookie` replaces nothing: it is
/// added to the state cookie).
async fn provider_sign_in_with(
    w: &World,
    back: Option<&str>,
    more_query: &str,
    more_headers: &[(&str, &str)],
) -> (axum::response::Response, axum::response::Response) {
    let uri = match back {
        Some(b) => format!("/login/oidc?return={}", enc(b)),
        None => "/login/oidc".to_owned(),
    };
    let begin = send(w, Request::builder().uri(uri).body(Body::empty()).unwrap()).await;
    let loc = location(&begin);
    let nonce = loc
        .split_once('?')
        .unwrap()
        .1
        .split('&')
        .find_map(|kv| kv.strip_prefix("nonce=").map(str::to_owned))
        .unwrap();
    let state_cookie = set_cookie_of(&begin, "planeter_oidc_state").unwrap();
    let mut h = Header::new(Algorithm::ES256);
    h.kid = Some("k1".into());
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let token = encode(
        &h,
        &serde_json::json!({"iss": ISSUER, "sub": "user-42", "aud": CLIENT, "exp": now + 300, "iat": now, "nonce": nonce}),
        &EncodingKey::from_ec_pem(KEY_PEM.as_bytes()).unwrap(),
    )
    .unwrap();
    w.fetcher.0.lock().unwrap().insert(
        format!("{ISSUER}/token"),
        format!(r#"{{"id_token":"{token}"}}"#).into_bytes(),
    );
    let mut cookie = format!("planeter_oidc_state={state_cookie}");
    let mut request = Request::builder().uri(format!(
        "/login/oidc/callback?code=abc&state={state_cookie}{more_query}"
    ));
    for (name, value) in more_headers {
        if *name == "cookie" {
            cookie = format!("{cookie}; {value}");
        } else {
            request = request.header(*name, *value);
        }
    }
    let cb = send(
        w,
        request
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    (begin, cb)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_sign_in_page_carries_a_code_of_the_list_and_nothing_the_request_made_up() {
    let w = world("way-back-page");
    let page = text(
        send(
            &w,
            Request::builder()
                .uri("/login?return=account-tokens")
                .body(Body::empty())
                .unwrap(),
        )
        .await,
    )
    .await;
    assert!(
        page.contains(r#"<input type="hidden" name="return" value="account-tokens">"#),
        "{page}"
    );
    assert!(
        page.contains(r#"href="/login/oidc?return=account-tokens""#),
        "the provider link carries it"
    );
    let plain = text(
        send(
            &w,
            Request::builder()
                .uri("/login")
                .body(Body::empty())
                .unwrap(),
        )
        .await,
    )
    .await;
    assert!(!plain.contains("name=\"return\"") && plain.contains(r#"href="/login/oidc""#));
    for bad in made_up() {
        let uri = format!("/login?return={}", enc(&bad));
        let page =
            text(send(&w, Request::builder().uri(uri).body(Body::empty()).unwrap()).await).await;
        assert!(
            !page.contains("name=\"return\""),
            "{bad:?}: nothing is carried"
        );
        assert!(!page.contains("evil"), "{bad:?}: the value is not echoed");
        assert!(
            page.contains(r#"href="/login/oidc""#),
            "{bad:?}: the provider link is the plain one"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_password_path_ends_on_the_page_of_the_list_and_on_the_home_page_for_anything_else() {
    let w = world("way-back-password");
    let ok = password_sign_in(&w, Some("account-tokens")).await;
    assert_eq!(ok.status(), StatusCode::SEE_OTHER);
    assert_eq!(location(&ok), "/account/tokens");
    for bad in made_up() {
        let r = password_sign_in(&w, Some(&bad)).await;
        assert_eq!(r.status(), StatusCode::SEE_OTHER, "{bad:?}");
        assert_eq!(location(&r), "/", "{bad:?} goes to the home page");
        assert!(!location(&r).contains("evil"));
    }
    let none = password_sign_in(&w, None).await;
    assert_eq!(location(&none), "/", "no code: the home page");
    // A failed sign-in shows the form again with the code (a member's), so the second try still comes back.
    let failed = send(
        &w,
        Request::builder()
            .method("POST")
            .uri("/login")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(header::COOKIE, format!("planeter_csrf={CSRF}"))
            .body(Body::from(format!(
                "csrf={CSRF}&username=alice&password=wrong&return=account-tokens"
            )))
            .unwrap(),
    )
    .await;
    assert_eq!(failed.status(), StatusCode::UNAUTHORIZED);
    let page = text(failed).await;
    assert!(
        page.contains(r#"name="return" value="account-tokens""#),
        "{page}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_provider_path_ends_on_the_page_of_the_list_and_keeps_the_code_out_of_every_url() {
    let w = world("way-back-provider");
    let (begin, cb) = provider_sign_in(&w, Some("account-tokens")).await;
    assert!(
        !location(&begin).contains("account-tokens"),
        "the provider is not told: {}",
        location(&begin)
    );
    for (name, value) in begin.headers() {
        if name == header::SET_COOKIE {
            assert!(
                !value.to_str().unwrap().contains("account-tokens"),
                "no cookie carries it: {value:?}"
            );
        }
    }
    assert_eq!(cb.status(), StatusCode::OK, "{:?}", cb.headers());
    assert_eq!(location(&cb), "", "no redirect");
    assert!(set_cookie_of(&cb, "planeter_session").is_some());
    assert_eq!(moves_to(&text(cb).await), "/account/tokens");
    for bad in made_up() {
        let (_, cb) = provider_sign_in(&w, Some(&bad)).await;
        let page = text(cb).await;
        assert_eq!(moves_to(&page), "/", "{bad:?} goes to the home page");
        assert!(!page.contains("evil"), "{bad:?}: the value is not echoed");
    }
    let (_, none) = provider_sign_in(&w, None).await;
    assert_eq!(
        moves_to(&text(none).await),
        "/",
        "no code: the home page, whatever an earlier login had"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sign_in_that_returns_still_makes_a_new_session_at_both_paths() {
    let w = world("way-back-fixation");
    // A browser that arrives with a session cookie of its own (a made-up value) is given a different one, at both paths.
    let carried = "made-up-session-id-from-the-request";
    let form = format!("csrf={CSRF}&username=alice&password=pw&return=account-tokens");
    let r = send(
        &w,
        Request::builder()
            .method("POST")
            .uri("/login")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(
                header::COOKIE,
                format!("planeter_csrf={CSRF}; planeter_session={carried}"),
            )
            .body(Body::from(form))
            .unwrap(),
    )
    .await;
    let id = set_cookie_of(&r, "planeter_session").unwrap();
    assert_ne!(id, carried);
    assert_eq!(location(&r), "/account/tokens");
    let (_, cb) = provider_sign_in(&w, Some("account-tokens")).await;
    let id2 = set_cookie_of(&cb, "planeter_session").unwrap();
    assert_ne!(id2, id, "a second sign-in is another session");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_successful_callback_answers_a_page_of_planeters_own_that_moves_on_to_each_destination() {
    let w = world("signed-in-page");
    let destinations = std::iter::once((None, "/"))
        .chain(WayBack::ALL.into_iter().map(|b| (Some(b.code()), b.path())));
    for (back, to) in destinations {
        // with and without a CSRF cookie on the request: a browser withholds it from this one, and the page sets none either way
        for carried in [
            &[][..],
            &[("cookie", "planeter_csrf=the-one-the-person-has")][..],
        ] {
            let (begin, cb) = provider_sign_in_with(&w, back, "", carried).await;
            let state = set_cookies(&begin);
            assert_eq!(state.len(), 1, "{state:?}");
            assert!(
                state[0].starts_with("planeter_oidc_state=")
                    && state[0].ends_with("; Path=/; Max-Age=600; HttpOnly; Secure; SameSite=Lax"),
                "{state:?}"
            );
            assert_eq!(cb.status(), StatusCode::OK);
            assert!(!cb.headers().contains_key(header::LOCATION));
            assert_eq!(cb.headers()[header::CACHE_CONTROL], "no-store");
            assert_eq!(cb.headers()[header::REFERRER_POLICY], "no-referrer");
            let cookies = set_cookies(&cb);
            assert_eq!(
                cookies.len(),
                2,
                "the session and the cleared state, no other: {cookies:?}"
            );
            assert!(
                cookies[0].starts_with("planeter_session=")
                    && cookies[0].ends_with("; HttpOnly; Secure; SameSite=Strict"),
                "{cookies:?}"
            );
            assert_eq!(
                cookies[1],
                "planeter_oidc_state=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Lax"
            );
            let page = text(cb).await;
            assert_eq!(moves_to(&page), to);
            for wanted in [
                "<title>Signed in · planeter</title>".to_owned(),
                "<h1>Signed in</h1>".to_owned(),
                "<p>You are signed in.</p>".to_owned(),
                format!(r#"<a href="{to}">Continue</a>"#),
            ] {
                assert!(page.contains(&wanted), "{wanted}: {page}");
            }
            for absent in [
                "<script",
                "style=",
                "<style",
                "<form",
                "csrf",
                "href=\"/login\"",
            ] {
                assert!(!page.contains(absent), "{absent}: {page}");
            }
            let found = rules::check(&dom::parse(&page));
            assert!(found.is_empty(), "{found:?}\n{page}");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_page_that_moves_on_is_in_the_readers_language() {
    planeter_web::catalog::enable_preview_languages("ja").expect("ja is previewable");
    let w = world("signed-in-page-languages");
    // the language cookie is `Lax`, so it comes with the navigation; `Accept-Language` does too
    for header in [("accept-language", "ja"), ("cookie", "planeter_lang=ja")] {
        let (_, cb) = provider_sign_in_with(&w, None, "", &[header]).await;
        assert_eq!(cb.headers()[header::CONTENT_LANGUAGE], "ja");
        let page = text(cb).await;
        for wanted in [
            r#"<html lang="ja""#,
            "<h1>ログインしました</h1>",
            "<p>ログインしています。</p>",
            r#"<a href="/">続ける</a>"#,
        ] {
            assert!(page.contains(wanted), "{header:?} {wanted}: {page}");
        }
        let found = rules::check(&dom::parse(&page));
        assert!(found.is_empty(), "{found:?}\n{page}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn where_the_page_moves_on_to_is_never_taken_from_the_callback_request() {
    let w = world("signed-in-page-request");
    let more = "&return=account-tokens&next=https%3A%2F%2Fevil.example%2F&url=%2F%2Fevil.example&redirect_uri=%2Faccount%2Ftokens";
    let (_, cb) = provider_sign_in_with(
        &w,
        None,
        more,
        &[("referer", "https://evil.example/account/tokens")],
    )
    .await;
    assert_eq!(cb.status(), StatusCode::OK);
    let page = text(cb).await;
    assert_eq!(moves_to(&page), "/");
    assert!(
        !page.contains("evil") && !page.contains("/account/tokens"),
        "{page}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sign_in_again_from_the_tokens_page_comes_back_to_the_form_through_the_page() {
    let w = world("signed-in-page-tokens");
    let get = |uri: &str, session: &str| {
        Request::builder()
            .uri(uri)
            .header(header::COOKIE, format!("planeter_session={session}"))
            .body(Body::empty())
            .unwrap()
    };
    let form = r#"action="/account/tokens""#;
    // a sign-in made an hour ago: no form, and a link to sign in again
    let old = w
        .sessions
        .create(UserId::new("alice"), NOW - 3600, NOW + 3600)
        .unwrap();
    let page = text(send(&w, get("/account/tokens", &old.id.0)).await).await;
    assert!(!page.contains(form), "{page}");
    assert!(
        page.contains(r#"href="/login?return=account-tokens""#),
        "{page}"
    );
    // the sign-in page's provider link, the callback, and where its page moves on to
    let (_, cb) = provider_sign_in(&w, Some("account-tokens")).await;
    let new = set_cookie_of(&cb, "planeter_session").unwrap();
    let to = moves_to(&text(cb).await);
    assert_eq!(to, "/account/tokens");
    let page = text(send(&w, get(&to, &new)).await).await;
    assert!(page.contains(form), "{page}");
}
