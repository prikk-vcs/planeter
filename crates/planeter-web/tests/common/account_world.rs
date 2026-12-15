//! A server's worth of accounts for the tests of a person's own pages (`/account/**`): the real router over **SQLite stores** (as the server
//! runs), two people (`alice`, `bob`), a token of each scope for alice, a session of each, the clock pinned, and the helpers that send a
//! request as each kind of caller. Shared by `account_pages.rs` and the tests of the pages that follow it.

#![allow(dead_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use tower::ServiceExt;

use planeter_auth::{
    Account, AccountService, Authenticator, PasswordHash, PasswordHasher, Sha256TokenHasher,
    TokenHasher, TokenRecord,
};
use planeter_core::{HostingService, NullAuditSink, ReadService, RepoScope, Scope, ScopeAccess};
use planeter_store::UserId;
use planeter_store_sqlite::Stores;
use planeter_web::{AppState, BlockingGate, ContentOrigin, PrikkGate, router};

pub const NOW: u64 = 1_000_000;
pub const CSRF: &str = "fixed-csrf-token-for-the-tests";

/// A password hasher that is not one (the tests do not pay for Argon2id): `h:` and the password.
#[derive(Default)]
pub struct Plain;
impl PasswordHasher for Plain {
    fn hash(&self, password: &str) -> PasswordHash {
        PasswordHash(format!("h:{password}"))
    }
    fn verify(&self, password: &str, hash: &PasswordHash) -> bool {
        hash.0 == format!("h:{password}")
    }
}

pub struct World {
    pub router: Router,
    /// The sign-in's own throttle, the one `POST /login` uses: a test can ask whether an account's sign-in is locked.
    pub login_throttle: Arc<planeter_auth::LoginThrottle>,
    pub accounts: planeter_store_sqlite::SqliteAccountStore,
    pub sessions: planeter_store_sqlite::SqliteSessionStore,
    pub service: Arc<AccountService>,
    pub db: Stores,
}

/// The token a test presents: `tok-{user}-{scope}` (`scope` is `read-only`, `write` or `full`).
pub fn token_secret(user: &str, scope: &str) -> String {
    format!("tok-{user}-{scope}")
}

pub fn world(name: &str) -> World {
    build(name, true, Arc::new(Plain), None)
}

/// The same server with **local passwords off** (`PLANETER_LOCAL_PASSWORDS=off`): a password is kept and cannot sign anyone in.
pub fn world_passwords_off(name: &str) -> World {
    build(name, false, Arc::new(Plain), None)
}

/// The slots of the authentication gate of a world made by [`world_with_hasher`]: **the test's own number**, not the machine's. A stale-answer
/// test runs a second sign-in *inside* the first one's `verify`, so it needs two slots at once; the gate of a server has `min(CPUs, 4)`, and
/// on one CPU (a capped run) the second would wait for the first and be refused with 503.
pub const NESTED_SIGN_IN_SLOTS: usize = 4;

/// [`world`] with a hasher of the test's own, used by the sign-in and by the account service (the stale-answer tests put a second act
/// inside its `verify`), and an authentication gate of [`NESTED_SIGN_IN_SLOTS`] slots whatever the machine has.
pub fn world_with_hasher(name: &str, hasher: Arc<dyn PasswordHasher>) -> World {
    build(name, true, hasher, Some(NESTED_SIGN_IN_SLOTS))
}

fn build(
    name: &str,
    local_passwords: bool,
    hasher: Arc<dyn PasswordHasher>,
    auth_slots: Option<usize>,
) -> World {
    let mem = Stores::open_in_memory().unwrap();
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let _ = NEXT.fetch_add(1, Ordering::Relaxed);
    let db = Stores::open_in_memory().unwrap();
    let accounts = db.account_setup();
    let creds = db.credentials.clone();
    let seed = db.credential_setup();
    let sessions = db.session_setup();
    for user in ["alice", "bob"] {
        accounts
            .upsert(Account::local(
                user,
                &format!("{user} the person"),
                Some(hasher.hash("pw")),
            ))
            .unwrap();
    }
    // carol signs in only through the provider: no password.
    accounts
        .upsert(Account::local("carol", "carol the person", None))
        .unwrap();
    for (user, scope, access) in [
        ("alice", "read-only", ScopeAccess::ReadOnly),
        ("alice", "write", ScopeAccess::Write),
        ("alice", "full", ScopeAccess::Full),
        ("bob", "full", ScopeAccess::Full),
    ] {
        seed.add_token(TokenRecord {
            id: String::new(),
            name: format!("{scope} token"),
            created_at: None,
            last_used_at: None,
            hash: Sha256TokenHasher.hash(&token_secret(user, scope)),
            user: UserId::new(user),
            scope: Scope {
                access,
                repos: RepoScope::All,
                expires_at: None,
            },
        })
        .unwrap();
    }
    let service = Arc::new(AccountService::new(
        db.account_ops.clone(),
        hasher.clone(),
        Arc::new(planeter_web::creation::is_reserved),
    ));
    let auth = Arc::new(
        Authenticator::new(
            Arc::new(accounts.clone()),
            creds,
            hasher,
            Arc::new(Sha256TokenHasher),
        )
        .with_clock(|| NOW)
        .with_local_passwords(local_passwords)
        .with_account_service(service.clone()),
    );
    let root = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&root);
    let store = mem.repositories.clone();
    let hosting = Arc::new(
        HostingService::new(root, store as Arc<dyn planeter_store::RepositoryStore>)
            .with_sandbox(planeter_prikk::Sandbox::Unconfined),
    );
    let membership: Arc<dyn planeter_store::MembershipStore> = mem.memberships.clone();
    let read = Arc::new(ReadService::new(
        hosting,
        membership,
        Arc::new(NullAuditSink),
    ));
    let login_throttle = Arc::new(planeter_auth::LoginThrottle::default());
    let state = AppState {
        read,
        gate: Arc::new(PrikkGate::default()),
        auth_gate: Arc::new(match auth_slots {
            Some(slots) => BlockingGate::new(slots, std::time::Duration::from_secs(5)),
            None => BlockingGate::auth_default(),
        }),
        auth,
        content_origin: ContentOrigin::new("https://raw.planeter.example"),
        sessions: Arc::new(sessions.clone()),
        now_unix: || NOW,
        login_throttle: login_throttle.clone(),
        ip_throttle: Arc::new(planeter_auth::LoginThrottle::new(20, 15 * 60)),
        trusted_proxies: Arc::new(planeter_web::TrustedProxies::default()),
        oidc: None,
        transport: None,
        creation: None,
    };
    World {
        router: router(state),
        login_throttle,
        accounts,
        sessions,
        service,
        db,
    }
}

/// A new sign-in of `user`, made now: the cookie value.
pub fn sign_in(w: &World, user: &str) -> String {
    w.sessions
        .create_unchecked(UserId::new(user), NOW, NOW + 3600)
        .unwrap()
        .id
        .0
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Reply {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

pub async fn send(w: &World, req: Request<Body>) -> Reply {
    let resp = w.router.clone().oneshot(req).await.unwrap();
    let (parts, body) = resp.into_parts();
    let bytes = axum::body::to_bytes(body, 1 << 20).await.unwrap();
    Reply {
        status: parts.status,
        headers: parts
            .headers
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_owned()))
            .collect(),
        body: String::from_utf8_lossy(&bytes).into_owned(),
    }
}

/// Who sends a request.
#[derive(Clone, Debug)]
pub enum Caller {
    Anonymous,
    /// A bearer token (the secret).
    Token(String),
    /// A session cookie (the value).
    Session(String),
}

/// A request as `who`, with the CSRF cookie always present (a form needs it; a page ignores it). `form` is the body of a POST
/// (`application/x-www-form-urlencoded`); `lang` sets `Accept-Language`.
pub fn request(
    method: &str,
    uri: &str,
    who: &Caller,
    form: Option<&str>,
    lang: Option<&str>,
) -> Request<Body> {
    let mut b = Request::builder().method(method).uri(uri);
    let mut cookie = format!("planeter_csrf={CSRF}");
    match who {
        Caller::Anonymous => {}
        Caller::Token(secret) => b = b.header(header::AUTHORIZATION, format!("Bearer {secret}")),
        Caller::Session(id) => cookie.push_str(&format!("; planeter_session={id}")),
    }
    b = b.header(header::COOKIE, cookie);
    if let Some(l) = lang {
        b = b.header(header::ACCEPT_LANGUAGE, l);
    }
    match form {
        Some(f) => b
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(f.to_owned()))
            .unwrap(),
        None => b.body(Body::empty()).unwrap(),
    }
}
