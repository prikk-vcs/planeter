//! OIDC sign-in through the web layer (WEB-05 / RFC 002 T2): redirect → callback → session, driven via
//! `ServiceExt::oneshot` against a mock fetcher — no network, no prikk. The ID token is signed with a
//! throwaway P-256 key whose JWK the mock JWKS serves.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use tower::ServiceExt;

use planeter_auth::{
    Account, AccountStore, AuthError, Authenticator, InMemoryAccountStore, InMemoryCredentialStore,
    InMemorySessionStore, InsecureStubHasher, OidcConfig, OidcProvider, PasswordHash, SessionStore,
};
use planeter_core::{
    FetchError, FetchRequest, HostingService, HttpsFetcher, NullAuditSink, ReadService,
};
use planeter_store::{
    InMemoryMembershipStore, InMemoryRepositoryStore, MembershipStore, RepositoryStore, UserId,
};
use planeter_store_sqlite::SqliteDb;
use planeter_store_sqlite::{SqliteAccountStore, SqliteSessionStore};
use planeter_web::{AppState, ContentOrigin, router};

const ISSUER: &str = "https://idp.example";
const CLIENT: &str = "planeter-client";
// The key itself is a fixture (a published package carries no private key, even a throw-away one).
fn test_key_pem() -> String {
    std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/oidc-test-key.pem"
    ))
    .expect(
        "the throw-away test key: tests/fixtures/oidc-test-key.pem is not in a published package",
    )
}
const JWK_X: &str = "0PkEBI-N4yQRqQOEWIkd5ej53JHccAV2k3akWjwO5jo";
const JWK_Y: &str = "s2Yv9UY7R54lL1X_blJFc91EB1oZazvk7FhyOwepJlU";

#[derive(Default)]
struct MockFetcher {
    routes: Mutex<HashMap<String, Vec<u8>>>,
}
impl MockFetcher {
    fn set(&self, url: &str, body: String) {
        self.routes
            .lock()
            .unwrap()
            .insert(url.to_owned(), body.into_bytes());
    }
}
impl HttpsFetcher for MockFetcher {
    fn fetch(&self, req: &FetchRequest) -> Result<Vec<u8>, FetchError> {
        self.routes
            .lock()
            .unwrap()
            .get(&req.url)
            .cloned()
            .ok_or_else(|| FetchError::Transport(format!("no route for {}", req.url)))
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn signed_id_token(nonce: &str, sub: &str) -> String {
    let mut h = Header::new(Algorithm::ES256);
    h.kid = Some("k1".into());
    encode(
        &h,
        &serde_json::json!({"iss": ISSUER, "sub": sub, "aud": CLIENT, "exp": now() + 300, "iat": now(), "nonce": nonce}),
        &EncodingKey::from_ec_pem(test_key_pem().as_bytes()).unwrap(),
    )
    .unwrap()
}

/// An app with OIDC configured against the mock provider; `alice` is linked to subject `user-42`.
fn app(subdir: &str) -> (AppState, Arc<MockFetcher>) {
    let (state, fetcher, _) = app_with_accounts(subdir);
    (state, fetcher)
}

/// [`app`], and the account store behind it (so a test can disable an account).
fn app_with_accounts(subdir: &str) -> (AppState, Arc<MockFetcher>, Arc<InMemoryAccountStore>) {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(subdir);
    let _ = std::fs::remove_dir_all(&root);
    let store: Arc<dyn RepositoryStore> = Arc::new(InMemoryRepositoryStore::new());
    let hosting = Arc::new(HostingService::new(root, store));
    let membership: Arc<dyn MembershipStore> = Arc::new(InMemoryMembershipStore::new());
    let read = Arc::new(ReadService::new(
        hosting,
        membership,
        Arc::new(NullAuditSink),
    ));
    let accounts = Arc::new(InMemoryAccountStore::new());
    accounts
        .upsert(Account {
            created_at: None,
            disabled: None,
            password_changed_at: None,
            user: UserId::new("alice"),
            display_name: "Alice".into(),
            email: None,
            password: None,
        })
        .unwrap();
    accounts
        .link_oidc(ISSUER, "user-42", UserId::new("alice"))
        .unwrap();
    let hasher = Arc::new(InsecureStubHasher);
    let auth = Arc::new(Authenticator::new(
        accounts.clone(),
        Arc::new(InMemoryCredentialStore::new()),
        hasher.clone(),
        hasher,
    ));
    let fetcher = Arc::new(MockFetcher::default());
    fetcher.set(
        "https://idp.example/.well-known/openid-configuration",
        format!(r#"{{"issuer":"{ISSUER}","authorization_endpoint":"https://idp.example/auth","token_endpoint":"https://idp.example/token","jwks_uri":"https://idp.example/jwks"}}"#),
    );
    fetcher.set(
        "https://idp.example/jwks",
        format!(r#"{{"keys":[{{"kty":"EC","crv":"P-256","x":"{JWK_X}","y":"{JWK_Y}","kid":"k1","alg":"ES256","use":"sig"}}]}}"#),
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
    let state = AppState {
        read,
        gate: Arc::new(planeter_web::PrikkGate::default()),
        auth_gate: Arc::new(planeter_web::BlockingGate::auth_default()),
        auth,
        content_origin: ContentOrigin::new("https://raw.planeter.example"),
        sessions: Arc::new(InMemorySessionStore::new()),
        now_unix: || 1_000_000,
        login_throttle: Arc::new(planeter_auth::LoginThrottle::default()),
        ip_throttle: Arc::new(planeter_auth::LoginThrottle::new(20, 15 * 60)),
        trusted_proxies: Arc::new(planeter_web::TrustedProxies::default()),
        oidc: Some(oidc),
        transport: None,
        creation: None,
    };
    (state, fetcher, accounts)
}

async fn send(r: &axum::Router, req: Request<Body>) -> Response {
    r.clone().oneshot(req).await.unwrap()
}

fn cookie_value(resp: &Response, name: &str) -> Option<String> {
    resp.headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|c| c.starts_with(&format!("{name}=")))
        .map(|c| {
            c.split(';')
                .next()
                .unwrap()
                .split_once('=')
                .unwrap()
                .1
                .to_owned()
        })
}

fn query_param(url: &str, name: &str) -> Option<String> {
    url.split_once('?')?.1.split('&').find_map(|kv| {
        kv.split_once('=')
            .filter(|(k, _)| *k == name)
            .map(|(_, v)| v.to_owned())
    })
}

#[tokio::test]
async fn oidc_redirect_callback_and_session() {
    let (state, fetcher) = app("web-oidc");
    let r = router(state);

    // The login page advertises SSO.
    let page = send(
        &r,
        Request::builder()
            .uri("/login")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let body = axum::body::to_bytes(page.into_body(), 1 << 20)
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&body).contains("/login/oidc"));

    // Begin: 303 to the provider with PKCE, and the opaque state in an HttpOnly cookie.
    let begin = send(
        &r,
        Request::builder()
            .uri("/login/oidc")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(begin.status(), StatusCode::SEE_OTHER);
    let location = begin
        .headers()
        .get(header::LOCATION)
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    assert!(location.starts_with("https://idp.example/auth?"));
    assert!(location.contains("code_challenge_method=S256"));
    let state_cookie = cookie_value(&begin, "planeter_oidc_state").expect("state cookie");
    let state_param = query_param(&location, "state").unwrap();
    assert_eq!(state_cookie, state_param);
    let nonce = query_param(&location, "nonce").unwrap();

    // The provider will answer the token exchange with an ID token bound to that nonce.
    fetcher.set(
        "https://idp.example/token",
        format!(r#"{{"id_token":"{}"}}"#, signed_id_token(&nonce, "user-42")),
    );

    // A callback with a mismatched state is refused.
    let bad = send(
        &r,
        Request::builder()
            .uri("/login/oidc/callback?code=abc&state=forged")
            .header(
                header::COOKIE,
                format!("planeter_oidc_state={state_cookie}"),
            )
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);

    // The real callback signs alice in.
    let cb = send(
        &r,
        Request::builder()
            .uri(format!(
                "/login/oidc/callback?code=abc&state={state_cookie}"
            ))
            .header(
                header::COOKIE,
                format!("planeter_oidc_state={state_cookie}"),
            )
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(cb.status(), StatusCode::OK, "{:?}", cb.headers());
    let session = cookie_value(&cb, "planeter_session").expect("session cookie");
    assert!(!session.is_empty());

    // The state was one-shot: replaying the callback is refused.
    let replay = send(
        &r,
        Request::builder()
            .uri(format!(
                "/login/oidc/callback?code=abc&state={state_cookie}"
            ))
            .header(
                header::COOKIE,
                format!("planeter_oidc_state={state_cookie}"),
            )
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(replay.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn unlinked_subject_is_refused() {
    let (state, fetcher) = app("web-oidc-unlinked");
    let r = router(state);
    let begin = send(
        &r,
        Request::builder()
            .uri("/login/oidc")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let location = begin
        .headers()
        .get(header::LOCATION)
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    let st = cookie_value(&begin, "planeter_oidc_state").unwrap();
    let nonce = query_param(&location, "nonce").unwrap();
    fetcher.set(
        "https://idp.example/token",
        format!(
            r#"{{"id_token":"{}"}}"#,
            signed_id_token(&nonce, "nobody-7")
        ),
    );
    let cb = send(
        &r,
        Request::builder()
            .uri(format!("/login/oidc/callback?code=abc&state={st}"))
            .header(header::COOKIE, format!("planeter_oidc_state={st}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(cb.status(), StatusCode::UNAUTHORIZED);
    assert!(cookie_value(&cb, "planeter_session").is_none());
}

/// Begin a sign-in, let the provider vouch for `subject`, and return the callback's answer (status, `Set-Cookie` names, body text).
async fn verified_callback(
    r: &axum::Router,
    fetcher: &MockFetcher,
    subject: &str,
    lang: &str,
) -> (StatusCode, Vec<String>, String) {
    let begin = send(
        r,
        Request::builder()
            .uri("/login/oidc")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let location = begin
        .headers()
        .get(header::LOCATION)
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    let state_cookie = cookie_value(&begin, "planeter_oidc_state").expect("state cookie");
    let nonce = query_param(&location, "nonce").unwrap();
    fetcher.set(
        "https://idp.example/token",
        format!(r#"{{"id_token":"{}"}}"#, signed_id_token(&nonce, subject)),
    );
    let cb = send(
        r,
        Request::builder()
            .uri(format!(
                "/login/oidc/callback?code=abc&state={state_cookie}"
            ))
            .header(header::ACCEPT_LANGUAGE, lang)
            .header(
                header::COOKIE,
                format!("planeter_oidc_state={state_cookie}"),
            )
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let status = cb.status();
    let cookies: Vec<String> = cb
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .map(|c| c.split('=').next().unwrap_or("").to_owned())
        .collect();
    let body = axum::body::to_bytes(cb.into_body(), 1 << 20).await.unwrap();
    (status, cookies, String::from_utf8_lossy(&body).into_owned())
}

#[tokio::test]
async fn a_verified_identity_whose_account_is_disabled_is_told_so_plainly_and_gets_no_session() {
    // RFC 014 D-6: the provider has just proved who this is, so the refusal says what is true and what to do. (A password sign-in does
    // not: it answers as for any bad credential.)
    let (state, fetcher, accounts) = app_with_accounts("web-oidc-disabled");
    let r = router(state);
    accounts
        .disable(&UserId::new("alice"), "left the project", 1)
        .unwrap();
    let (status, cookies, body) = verified_callback(&r, &fetcher, "user-42", "en").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(
        body.contains("This account has been disabled. Ask the person who runs this server."),
        "{body}"
    );
    assert!(
        !cookies.iter().any(|c| c == "planeter_session"),
        "no session: {cookies:?}"
    );
    // The reason the operator wrote is not shown to the person (it is the operator's note, not a message).
    assert!(!body.contains("left the project"));
    // In Japanese.
    let (status, _, body) = verified_callback(&r, &fetcher, "user-42", "ja").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(
        body.contains("このアカウントは無効になっています。このサーバーを運用している人に問い合わせてください。"),
        "{body}"
    );
    // Enabled again: the same identity signs in.
    accounts.enable(&UserId::new("alice")).unwrap();
    let (status, cookies, _) = verified_callback(&r, &fetcher, "user-42", "en").await;
    assert_eq!(status, StatusCode::OK);
    assert!(cookies.iter().any(|c| c == "planeter_session"));
}

#[tokio::test]
async fn an_identity_with_no_account_is_told_it_is_not_linked_in_the_same_plain_words() {
    // The existing notice, checked for plainness and kept: one sentence says what is true (this identity is not linked) and one what to do.
    let (state, fetcher, _) = app_with_accounts("web-oidc-unlinked");
    let r = router(state);
    let (status, cookies, body) = verified_callback(&r, &fetcher, "user-unknown", "en").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(
        body.contains("This single sign-on identity is not linked to a planeter account. Ask the person who runs this server."),
        "{body}"
    );
    assert!(!cookies.iter().any(|c| c == "planeter_session"));
    let (_, _, ja) = verified_callback(&r, &fetcher, "user-unknown", "ja").await;
    assert!(
        ja.contains("このシングルサインオンの ID は、planeter のアカウントに連携されていません。このサーバーを運用している人に問い合わせてください。"),
        "{ja}"
    );
}

/// An account store that disables the account **after** it has been read once: the provider's answer has been checked against an active
/// account, and the disable lands before the session is made.
struct DisablesAfterRead {
    inner: SqliteAccountStore,
    armed: AtomicBool,
}

impl AccountStore for DisablesAfterRead {
    fn get(&self, user: &UserId) -> Result<Option<Account>, AuthError> {
        let read = self.inner.get(user)?;
        if self.armed.swap(false, Ordering::SeqCst) {
            assert!(self.inner.disable(user, "left the project", 1)?);
        }
        Ok(read)
    }
    fn upsert(&self, account: Account) -> Result<(), AuthError> {
        self.inner.upsert(account)
    }
    fn set_password_hash(
        &self,
        user: &UserId,
        old: &PasswordHash,
        new: PasswordHash,
    ) -> Result<bool, AuthError> {
        self.inner.set_password_hash(user, old, new)
    }
    fn disable(&self, user: &UserId, reason: &str, at: u64) -> Result<bool, AuthError> {
        self.inner.disable(user, reason, at)
    }
    fn enable(&self, user: &UserId) -> Result<bool, AuthError> {
        self.inner.enable(user)
    }
    fn link_oidc(&self, issuer: &str, subject: &str, user: UserId) -> Result<(), AuthError> {
        self.inner.link_oidc(issuer, subject, user)
    }
    fn lookup_oidc(&self, issuer: &str, subject: &str) -> Result<Option<UserId>, AuthError> {
        self.inner.lookup_oidc(issuer, subject)
    }
}

/// IS-117: a disable between the provider's answer and the session leaves no session (and none after `enable`).
#[tokio::test]
async fn a_disable_between_the_providers_answer_and_the_session_leaves_no_session() {
    let (mut state, fetcher) = app("web-oidc-stale");
    let db = SqliteDb::open_in_memory().unwrap();
    let inner = SqliteAccountStore::new(db.clone()).unwrap();
    inner
        .upsert(Account::local("alice", "Alice", None))
        .unwrap();
    inner
        .link_oidc(ISSUER, "user-42", UserId::new("alice"))
        .unwrap();
    let accounts = Arc::new(DisablesAfterRead {
        inner,
        armed: AtomicBool::new(true),
    });
    let sessions = Arc::new(SqliteSessionStore::new(db).unwrap());
    let hasher = Arc::new(InsecureStubHasher);
    state.auth = Arc::new(Authenticator::new(
        accounts.clone(),
        Arc::new(InMemoryCredentialStore::new()),
        hasher.clone(),
        hasher,
    ));
    state.sessions = sessions.clone();
    let r = router(state);

    let (status, cookies, body) = verified_callback(&r, &fetcher, "user-42", "en").await;
    assert!(!accounts.armed.load(Ordering::SeqCst), "the disable ran");
    let alice = UserId::new("alice");
    assert!(
        sessions.list(&alice, 1_000_000).unwrap().is_empty(),
        "no session: {status}"
    );
    assert!(
        !cookies.iter().any(|c| c == "planeter_session"),
        "{cookies:?}"
    );
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(
        body.contains("This account has been disabled. Ask the person who runs this server."),
        "{body}"
    );
    assert!(accounts.enable(&alice).unwrap());
    assert!(sessions.list(&alice, 1_000_000).unwrap().is_empty());
}
