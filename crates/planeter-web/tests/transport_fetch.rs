//! RFC 004 part 2: advertise and fetch over HTTP, with **real prikk** (the tests self-skip, printing why, without
//! it). The router is driven directly; the export runs prikk for real (unconfined, except the one test that
//! needs bubblewrap and the real sandbox with the spool-out mount).

#[path = "common/exec_wait.rs"]
mod exec_wait;
#[path = "../../planeter-transport/tests/support/lease_gate.rs"]
mod lease_gate;
#[path = "../../planeter-prikk/tests/common/sandbox_gate.rs"]
mod sandbox_gate;
#[path = "common/wait_until.rs"]
mod wait_until;
#[allow(dead_code)]
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use http_body_util_shim::collect;
use tower::ServiceExt;

use planeter_auth::{Authenticator, InsecureStubHasher, TokenHasher, TokenRecord};
use planeter_core::{
    HostingService, LeaseClass, LeaseManager, NullAuditSink, ReadService, RepoScope, Scope,
    ScopeAccess, new_boot_id,
};
use planeter_store::{
    MembershipStore, Owner, RepoId, RepositoryRecord, RepositoryStore, RevisionStore, Role,
    Subject, UserId, Visibility,
};
use planeter_store_sqlite::Stores;
use planeter_transport::{ExportConfig, ExportService, Kind, Metrics, Spool};
use planeter_web::{AppState, ContentOrigin, RateLimiter, TransportRuntime, router};

/// Collect a response body (the axum body is a stream; no extra crate is needed).
mod http_body_util_shim {
    use axum::body::Body;
    pub async fn collect(body: Body) -> Vec<u8> {
        axum::body::to_bytes(body, 1 << 30).await.unwrap().to_vec()
    }
}

static NOW: AtomicU64 = AtomicU64::new(1_000_000);
/// The tests that move the clock (the rate-limit windows) take turns.
static CLOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
fn now() -> u64 {
    NOW.load(Ordering::Relaxed)
}

fn have(tool: &str) -> bool {
    Command::new(tool)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("transport-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Run prikk in `dir` with the key directory `keys`.
fn prikk(dir: &Path, keys: &Path, args: &[&str]) {
    let st = Command::new("prikk")
        .args(args)
        .current_dir(dir)
        .env("HOME", keys)
        .env("XDG_CONFIG_HOME", keys)
        .output()
        .unwrap();
    assert!(
        st.status.success(),
        "prikk {args:?}: {}",
        String::from_utf8_lossy(&st.stderr)
    );
}

/// A sealed repository with a branch, a tag and a few files, built with a key directory of its own.
fn sealed_repo(base: &Path, name: &str) -> PathBuf {
    let repo = base.join(name);
    let keys = base.join(format!("{name}-keys"));
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&keys).unwrap();
    prikk(&repo, &keys, &["setup"]);
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::write(repo.join("README.md"), b"# Hello\n\nA readme.\n").unwrap();
    std::fs::write(repo.join("src/main.rs"), b"fn main() {}\n").unwrap();
    // Some bulk, so a Range has something to slice.
    std::fs::write(
        repo.join("data.bin"),
        (0..200_000u32)
            .map(|i| (i % 251) as u8)
            .collect::<Vec<u8>>(),
    )
    .unwrap();
    prikk(&repo, &keys, &["commit", "--from-worktree", "-m", "init"]);
    prikk(&repo, &keys, &["seal", "--allow-no-audit"]);
    prikk(&repo, &keys, &["branch", "create", "heads/dev"]);
    prikk(
        &repo,
        &keys,
        &["tag", "create", "tags/v1", "--target", "heads/main"],
    );
    repo
}

struct Fx {
    router: Router,
    export: Arc<ExportService>,
    revisions: Arc<dyn planeter_store::RevisionStore>,
    leases: Arc<LeaseManager>,
    spool_dir: PathBuf,
    open_path: PathBuf,
    metrics: Arc<Metrics>,
    store: Arc<dyn planeter_store::RepositoryStore>,
    /// The grants of the world, to revoke one through the real store (RFC 016 Amendment 1 R-3).
    stores: Stores,
    /// The stand-in that holds a lease at the moment the test chooses.
    gate: Arc<lease_gate::LeaseGate>,
}

struct Opts {
    binary: Option<PathBuf>,
    config: ExportConfig,
    ip_limit: u32,
    principal_limit: u32,
    sandbox: planeter_prikk::Sandbox,
    transport: bool,
    /// The read memory budget of the gate, in bytes (none: the default gate).
    gate_budget: Option<u64>,
}

impl Default for Opts {
    fn default() -> Self {
        Opts {
            binary: None,
            config: ExportConfig {
                lease_wait: Duration::from_secs(3),
                ..ExportConfig::default()
            },
            ip_limit: 10_000,
            principal_limit: 10_000,
            sandbox: planeter_prikk::Sandbox::Unconfined,
            transport: true,
            gate_budget: None,
        }
    }
}

/// `alice/open` (public), `alice/app` (private), `alice/recv` (a repository that only *received* a ref).
fn fixture(name: &str, o: Opts) -> Fx {
    let stores = Stores::open_in_memory().unwrap();
    let base = scratch(name);
    let src = sealed_repo(&base, "src");
    let copy = |to: &str| -> PathBuf {
        let dest = base.join(to);
        let st = Command::new("cp")
            .arg("-a")
            .arg(&src)
            .arg(&dest)
            .status()
            .unwrap();
        assert!(st.success());
        dest
    };
    let open_path = copy("open");
    let app_path = copy("app");
    // `recv`: a keyless repository that imported an archive without adopting it: a received ref only.
    let recv_path = base.join("recv");
    std::fs::create_dir_all(&recv_path).unwrap();
    let keys = base.join("recv-keys");
    std::fs::create_dir_all(&keys).unwrap();
    let arc = base.join("src.archive");
    prikk(
        &src,
        &base.join("src-keys"),
        &["archive", "export", arc.to_str().unwrap()],
    );
    prikk(&recv_path, &keys, &["init", "."]);
    prikk(
        &recv_path,
        &keys,
        &["archive", "import", arc.to_str().unwrap()],
    );

    let store = stores.repositories.clone();
    for (id, name, vis, path) in [
        ("r-open", "open", Visibility::Public, &open_path),
        ("r-app", "app", Visibility::Private, &app_path),
        ("r-recv", "recv", Visibility::Public, &recv_path),
    ] {
        store
            .create(RepositoryRecord {
                repo_id: RepoId::new(id),
                owner: Owner::User("alice".into()),
                name: name.into(),
                visibility: vis,
                created_at: 0,
                prikk_format_version: None,
                proposals: Default::default(),
                path: path.clone(),
            })
            .unwrap();
    }
    let mut hosting =
        HostingService::new(base.join("root"), store.clone() as Arc<dyn RepositoryStore>)
            .with_sandbox(o.sandbox);
    if let Some(b) = &o.binary {
        hosting = hosting.with_binary(b);
    }
    let hosting = Arc::new(hosting);
    let membership: Arc<dyn MembershipStore> = stores.memberships.clone();
    let read = Arc::new(ReadService::new(
        hosting.clone(),
        membership,
        Arc::new(NullAuditSink),
    ));
    let accounts = stores.accounts.clone();
    let creds = stores.credentials.clone();
    let hasher = Arc::new(InsecureStubHasher);
    stores
        .credential_setup()
        .add_token(TokenRecord {
            id: String::new(),
            name: String::new(),
            created_at: None,
            last_used_at: None,
            hash: TokenHasher::hash(&*hasher, "tok-alice"),
            user: UserId::new("alice"),
            scope: Scope {
                access: ScopeAccess::ReadOnly,
                repos: RepoScope::All,
                expires_at: None,
            },
        })
        .unwrap();
    // bob may read the private `app` (a grant a test can revoke).
    stores
        .membership_setup()
        .grant_repo_role(
            Subject::User(UserId::new("bob")),
            RepoId::new("r-app"),
            Role::Read,
        )
        .unwrap();
    stores
        .credential_setup()
        .add_token(TokenRecord {
            id: String::new(),
            name: String::new(),
            created_at: None,
            last_used_at: None,
            hash: TokenHasher::hash(&*hasher, "tok-bob"),
            user: UserId::new("bob"),
            scope: Scope {
                access: ScopeAccess::ReadOnly,
                repos: RepoScope::All,
                expires_at: None,
            },
        })
        .unwrap();
    let auth = Arc::new(Authenticator::new(accounts, creds, hasher.clone(), hasher));

    let spool_dir = base.join("spool");
    let spool = Spool::open(&spool_dir, 512 << 20).unwrap();
    let revisions = stores.revisions.clone();
    let gate = lease_gate::LeaseGate::new(stores.leases.clone());
    let leases = Arc::new(LeaseManager::new(
        gate.clone(),
        new_boot_id(),
        now,
        Duration::from_secs(3),
    ));
    let metrics = Arc::new(Metrics::new());
    let export = Arc::new(ExportService::new(
        hosting,
        spool,
        leases.clone(),
        revisions.clone() as Arc<dyn RevisionStore>,
        o.config,
        metrics.clone(),
    ));
    let transport = o.transport.then(|| {
        Arc::new(TransportRuntime {
            export: export.clone(),
            propose: None,
            recovery: None,
            proposals: None,
            reviews: None,
            changes: None,
            deliveries: None,
            ip_limit: RateLimiter::new(o.ip_limit, Duration::from_secs(60)),
            principal_limit: RateLimiter::new(o.principal_limit, Duration::from_secs(60)),
        })
    });
    let router = router(AppState {
        read,
        gate: Arc::new(match o.gate_budget {
            Some(b) => planeter_web::PrikkGate::default().with_budget(b),
            None => planeter_web::PrikkGate::default(),
        }),
        auth_gate: Arc::new(planeter_web::BlockingGate::auth_default()),
        auth,
        content_origin: ContentOrigin::new("https://raw.planeter.example"),
        sessions: stores.sessions.clone(),
        now_unix: now,
        login_throttle: Arc::new(planeter_auth::LoginThrottle::default()),
        ip_throttle: Arc::new(planeter_auth::LoginThrottle::new(20, 15 * 60)),
        trusted_proxies: Arc::new(planeter_web::TrustedProxies::default()),
        oidc: None,
        transport,
        creation: None,
    });
    Fx {
        router,
        export,
        revisions,
        leases,
        spool_dir,
        open_path,
        metrics,
        store,
        stores,
        gate,
    }
}

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl Reply {
    fn h(&self, name: &str) -> &str {
        self.headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
    }
    fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|e| panic!("{e}: {:?}", String::from_utf8_lossy(&self.body)))
    }
    fn code(&self) -> String {
        self.json()["code"].as_str().unwrap_or("").to_owned()
    }
}

async fn call(r: &Router, uri: &str, extra: &[(&str, &str)]) -> Reply {
    let mut req = Request::builder().uri(uri);
    for (k, v) in extra {
        req = req.header(*k, *v);
    }
    let resp = r
        .clone()
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let (status, headers) = (resp.status(), resp.headers().clone());
    Reply {
        status,
        headers,
        body: collect(resp.into_body()).await,
    }
}

const FETCH_ARCHIVE: &str = "/api/v1/repos/alice/open/transport/fetch?kind=archive";
const FETCH_BUNDLE: &str = "/api/v1/repos/alice/open/transport/fetch?kind=bundle&ref=heads/main";
const ADVERTISE: &str = "/api/v1/repos/alice/open/transport/advertise";
const TOKEN: (&str, &str) = ("authorization", "Bearer tok-alice");

fn skip() -> bool {
    if !have("prikk") {
        eprintln!("skipping: needs prikk on PATH");
        return true;
    }
    false
}

fn prikk_verify_file(kind: &str, path: &Path) -> bool {
    let args: Vec<&str> = if kind == "archive" {
        vec!["archive", "verify", path.to_str().unwrap()]
    } else {
        vec!["bundle", "verify", "--input", path.to_str().unwrap()]
    };
    Command::new("prikk")
        .args(args)
        .output()
        .unwrap()
        .status
        .success()
}

fn write_tmp(name: &str, bytes: &[u8]) -> PathBuf {
    let p = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("transport-served-{name}"));
    std::fs::write(&p, bytes).unwrap();
    p
}

// ================================================================================================ advertise

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn advertise_names_the_refs_the_kinds_the_fingerprint_and_no_path() {
    if skip() {
        return;
    }
    let fx = fixture("advertise", Opts::default());
    let r = call(&fx.router, ADVERTISE, &[]).await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    assert!(!r.h("etag").is_empty());
    let j = r.json();
    let fp = j["fingerprint"].as_str().unwrap();
    assert_eq!(fp.len(), 32);
    assert!(fp.chars().all(|c| c.is_ascii_hexdigit()));
    let refs = j["refs"].as_array().unwrap();
    let names: BTreeSet<&str> = refs.iter().map(|x| x["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        BTreeSet::from(["heads/main", "heads/dev", "tags/v1"])
    );
    let main = refs.iter().find(|x| x["name"] == "heads/main").unwrap();
    assert_eq!(main["state"], "published");
    assert_eq!(main["kind"], "branch");
    assert_eq!(main["tip_block"].as_str().unwrap().len(), 64);
    // The tip's RefState sequence (RFC 004 D-8) is what prikk's own log says of that block; a tag has none.
    let log = Command::new("prikk")
        .args([
            "log",
            "--format",
            "json",
            "--limit",
            "1",
            "--ref",
            "heads/main",
        ])
        .current_dir(&fx.open_path)
        .output()
        .unwrap();
    let log: serde_json::Value = serde_json::from_slice(&log.stdout).unwrap();
    assert_eq!(main["update_seq"], log["blocks"][0]["update_seq"]);
    assert!(main["update_seq"].as_u64().unwrap() >= 1);
    let tag = refs.iter().find(|x| x["name"] == "tags/v1").unwrap();
    assert!(tag["update_seq"].is_null());
    // This fixture takes no proposals: the bounds are null.
    assert!(j["limits"].is_null(), "{}", j["limits"]);
    assert_eq!(main["fetch"][0]["kind"], "bundle");
    assert_eq!(main["fetch"][0]["ref"], "heads/main");
    // Beside the bundle, a published ref offers its have-list (RFC 004 part 8); a received ref offers neither.
    assert_eq!(main["fetch"][1]["kind"], "have");
    assert_eq!(main["fetch"][1]["ref"], "heads/main");
    assert_eq!(main["fetch"].as_array().unwrap().len(), 2);
    assert!(
        main["fetch"][0]["size"].is_null(),
        "no size before the first export"
    );
    assert!(main["fetch"][0]["etag"].as_str().unwrap().starts_with('"'));
    assert_eq!(j["archive"]["kind"], "archive");
    assert!(j["archive"]["ref"].is_null() && j["archive"]["size"].is_null());
    // No filesystem path anywhere in the body.
    let body = String::from_utf8_lossy(&r.body);
    assert!(
        !body.contains(env!("CARGO_TARGET_TMPDIR"))
            && !body.contains("/open")
            && !body.contains(".prikk"),
        "{body}"
    );
    // The ETag it advertises is the one a fetch returns; after the fetch the size is known.
    let advertised = j["archive"]["etag"].as_str().unwrap().to_owned();
    let f = call(&fx.router, FETCH_ARCHIVE, &[]).await;
    assert_eq!(f.status, StatusCode::OK);
    assert_eq!(f.h("etag"), advertised);
    let again = call(&fx.router, ADVERTISE, &[]).await.json();
    assert_eq!(
        again["archive"]["size"].as_u64().unwrap(),
        f.body.len() as u64
    );
    assert_eq!(
        again["fingerprint"], j["fingerprint"],
        "an export does not change the state"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_received_ref_is_advertised_as_received_with_no_bundle_and_the_archive_carries_it() {
    if skip() {
        return;
    }
    let fx = fixture("received", Opts::default());
    let j = call(
        &fx.router,
        "/api/v1/repos/alice/recv/transport/advertise",
        &[],
    )
    .await
    .json();
    let refs = j["refs"].as_array().unwrap();
    let recv = refs
        .iter()
        .find(|x| x["name"] == "remotes/heads/main")
        .expect("a received ref");
    assert_eq!(recv["state"], "received");
    assert_eq!(recv["kind"], "received");
    assert_eq!(
        recv["fetch"].as_array().unwrap().len(),
        0,
        "no bundle is offered for a received ref"
    );
    // A bundle of it is refused with a named reason that points to the archive (PK-60)…
    let b = call(
        &fx.router,
        "/api/v1/repos/alice/recv/transport/fetch?kind=bundle&ref=remotes/heads/main",
        &[],
    )
    .await;
    assert_eq!(b.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(b.code(), "bundle_of_received_ref");
    assert!(b.json()["hint"].as_str().unwrap().contains("kind=archive"));
    // …and the archive of that repository verifies and carries it.
    let a = call(
        &fx.router,
        "/api/v1/repos/alice/recv/transport/fetch?kind=archive",
        &[],
    )
    .await;
    assert_eq!(a.status, StatusCode::OK);
    assert!(prikk_verify_file(
        "archive",
        &write_tmp("recv.archive", &a.body)
    ));
}

// ================================================================================================ authorization

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_private_repository_needs_its_reader_and_hidden_and_absent_answer_alike() {
    if skip() {
        return;
    }
    let fx = fixture("authorization", Opts::default());
    for route in [
        "advertise",
        "fetch?kind=archive",
        "fetch?kind=bundle&ref=heads/main",
        "fetch",
    ] {
        let hidden = call(
            &fx.router,
            &format!("/api/v1/repos/alice/app/transport/{route}"),
            &[],
        )
        .await;
        let absent = call(
            &fx.router,
            &format!("/api/v1/repos/alice/ghost/transport/{route}"),
            &[],
        )
        .await;
        assert_eq!(hidden.status, StatusCode::NOT_FOUND, "{route}");
        assert_eq!(absent.status, hidden.status, "{route}");
        assert_eq!(
            absent.body, hidden.body,
            "{route}: a hidden and an absent repository read the same"
        );
        assert_eq!(hidden.code(), "not_found");
        let h: Vec<(&str, &str)> = ["content-type", "cache-control", "vary"]
            .iter()
            .map(|n| (*n, hidden.h(n)))
            .collect();
        let a: Vec<(&str, &str)> = ["content-type", "cache-control", "vary"]
            .iter()
            .map(|n| (*n, absent.h(n)))
            .collect();
        assert_eq!(h, a, "{route}");
    }
    // The reader (the owner, by token) gets both.
    let ok = call(
        &fx.router,
        "/api/v1/repos/alice/app/transport/advertise",
        &[TOKEN],
    )
    .await;
    assert_eq!(ok.status, StatusCode::OK);
    let f = call(
        &fx.router,
        "/api/v1/repos/alice/app/transport/fetch?kind=archive",
        &[TOKEN],
    )
    .await;
    assert_eq!(f.status, StatusCode::OK);
    assert!(prikk_verify_file(
        "archive",
        &write_tmp("app.archive", &f.body)
    ));
    // A wrong token is a stranger.
    let bad = call(
        &fx.router,
        "/api/v1/repos/alice/app/transport/advertise",
        &[("authorization", "Bearer nope")],
    )
    .await;
    assert_eq!(bad.status, StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_a_spool_a_reader_is_told_so_and_a_stranger_still_gets_404() {
    if skip() {
        return;
    }
    let fx = fixture(
        "off",
        Opts {
            transport: false,
            ..Opts::default()
        },
    );
    let off = call(&fx.router, FETCH_ARCHIVE, &[]).await;
    assert_eq!(off.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(off.code(), "transport_off");
    let off = call(&fx.router, ADVERTISE, &[]).await;
    assert_eq!(off.code(), "transport_off");
    let hidden = call(
        &fx.router,
        "/api/v1/repos/alice/app/transport/fetch?kind=archive",
        &[],
    )
    .await;
    assert_eq!(
        hidden.status,
        StatusCode::NOT_FOUND,
        "a stranger learns nothing about the configuration"
    );
}

// ================================================================================================ the fetch matrix

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_fetch_matrix_200_304_206_416_and_the_named_refusals() {
    if skip() {
        return;
    }
    let fx = fixture("matrix", Opts::default());
    // 200 for an archive and a bundle, each verifying with prikk itself.
    let a = call(&fx.router, FETCH_ARCHIVE, &[]).await;
    assert_eq!(a.status, StatusCode::OK);
    assert_eq!(a.h("content-type"), "application/octet-stream");
    assert!(
        a.h("content-disposition")
            .starts_with("attachment; filename=\"alice-open.archive\""),
        "{}",
        a.h("content-disposition")
    );
    assert_eq!(a.h("accept-ranges"), "bytes");
    assert_eq!(a.h("content-length"), a.body.len().to_string());
    let etag = a.h("etag").to_owned();
    assert!(etag.starts_with('"') && etag.ends_with('"'));
    assert!(prikk_verify_file(
        "archive",
        &write_tmp("matrix.archive", &a.body)
    ));
    let b = call(&fx.router, FETCH_BUNDLE, &[]).await;
    assert_eq!(b.status, StatusCode::OK);
    assert!(
        b.h("content-disposition")
            .contains("alice-open-heads_main.bundle"),
        "{}",
        b.h("content-disposition")
    );
    assert!(prikk_verify_file(
        "bundle",
        &write_tmp("matrix.bundle", &b.body)
    ));
    assert_ne!(b.h("etag"), etag);
    // A tag can be bundled too.
    let t = call(
        &fx.router,
        "/api/v1/repos/alice/open/transport/fetch?kind=bundle&ref=tags/v1",
        &[],
    )
    .await;
    assert_eq!(t.status, StatusCode::OK);

    // 304: the same state, and no export is run for it.
    let exports_before = fx.metrics.snapshot().per_repo["r-open"].exports;
    for inm in [
        etag.clone(),
        format!("W/{etag}"),
        format!("\"x\", {etag}"),
        "*".to_owned(),
    ] {
        let r = call(&fx.router, FETCH_ARCHIVE, &[("if-none-match", &inm)]).await;
        assert_eq!(r.status, StatusCode::NOT_MODIFIED, "{inm}");
        assert!(r.body.is_empty());
        assert_eq!(r.h("etag"), etag);
    }
    assert_eq!(
        fx.metrics.snapshot().per_repo["r-open"].exports,
        exports_before,
        "a 304 runs no export"
    );
    // A different validator is a 200.
    let r = call(&fx.router, FETCH_ARCHIVE, &[("if-none-match", "\"other\"")]).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body, a.body, "the same state serves the same bytes");

    // 206 and 416 within the one current artifact.
    let size = a.body.len();
    let part = call(&fx.router, FETCH_ARCHIVE, &[("range", "bytes=10-99")]).await;
    assert_eq!(part.status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(part.h("content-range"), format!("bytes 10-99/{size}"));
    assert_eq!(part.body, a.body[10..100]);
    let open_ended = call(&fx.router, FETCH_ARCHIVE, &[("range", "bytes=100-")]).await;
    assert_eq!(open_ended.status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(open_ended.body, a.body[100..]);
    let suffix = call(&fx.router, FETCH_ARCHIVE, &[("range", "bytes=-50")]).await;
    assert_eq!(suffix.status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(suffix.body, a.body[size - 50..]);
    let clamped = call(
        &fx.router,
        FETCH_ARCHIVE,
        &[("range", &format!("bytes={}-{}", size - 5, size + 1000))],
    )
    .await;
    assert_eq!(clamped.status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(clamped.body, a.body[size - 5..]);
    assert_eq!(
        clamped.h("content-range"),
        format!("bytes {}-{}/{size}", size - 5, size - 1)
    );
    assert_eq!(clamped.h("content-length"), "5");
    assert_eq!(open_ended.h("content-length"), (size - 100).to_string());
    assert_eq!(part.h("content-length"), "90");
    let beyond = call(
        &fx.router,
        FETCH_ARCHIVE,
        &[("range", &format!("bytes={size}-"))],
    )
    .await;
    assert_eq!(beyond.status, StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(beyond.h("content-range"), format!("bytes */{size}"));
    assert_eq!(beyond.code(), "range_not_satisfiable");
    // Several ranges, another unit, a malformed range, a stale If-Range: the whole artifact.
    for hdr in [
        vec![("range", "bytes=0-1,5-6")],
        vec![("range", "items=0-1")],
        vec![("range", "bytes=abc")],
        vec![("range", "bytes=0-9"), ("if-range", "\"stale\"")],
    ] {
        let r = call(&fx.router, FETCH_ARCHIVE, &hdr).await;
        assert_eq!(r.status, StatusCode::OK, "{hdr:?}");
        assert_eq!(r.body, a.body);
    }
    let r = call(
        &fx.router,
        FETCH_ARCHIVE,
        &[("range", "bytes=0-9"), ("if-range", &etag)],
    )
    .await;
    assert_eq!(
        r.status,
        StatusCode::PARTIAL_CONTENT,
        "a current If-Range keeps the range"
    );

    // The named refusals.
    let r = call(
        &fx.router,
        "/api/v1/repos/alice/open/transport/fetch?kind=bundle",
        &[],
    )
    .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::BAD_REQUEST, "invalid_request")
    );
    assert!(r.json()["hint"].as_str().unwrap().contains("ref=NAME"));
    let r = call(
        &fx.router,
        "/api/v1/repos/alice/open/transport/fetch?kind=bundle&ref=heads/nope",
        &[],
    )
    .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "unknown_ref")
    );
    let r = call(
        &fx.router,
        "/api/v1/repos/alice/open/transport/fetch?kind=zip",
        &[],
    )
    .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "unknown_kind")
    );
    let r = call(&fx.router, "/api/v1/repos/alice/open/transport/fetch", &[]).await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::BAD_REQUEST, "invalid_request")
    );
    // The error shape: one JSON shape, no path.
    let shape = call(
        &fx.router,
        "/api/v1/repos/alice/open/transport/fetch?kind=zip",
        &[],
    )
    .await;
    assert_eq!(shape.json().as_object().unwrap().len(), 3);
    assert!(!shape.h("content-type").is_empty());
    // The refusals are counted by reason.
    let snap = fx.metrics.snapshot();
    assert!(snap.refusals["unknown_ref"] >= 1 && snap.refusals["unknown_kind"] >= 1);
    assert!(snap.refusals["range_not_satisfiable"] >= 1);
    // A fetch is a GET.
    let post = fx
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(FETCH_ARCHIVE)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(post.status(), StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_error_texts_follow_accept_language() {
    if skip() {
        return;
    }
    let fx = fixture("language", Opts::default());
    let en = call(
        &fx.router,
        "/api/v1/repos/alice/open/transport/fetch?kind=zip",
        &[],
    )
    .await
    .json();
    assert_eq!(en["message"], "That fetch kind is not supported.");
    // Japanese is a draft: not negotiated here (the preview is not on in this process).
    let ja = call(
        &fx.router,
        "/api/v1/repos/alice/open/transport/fetch?kind=zip",
        &[("accept-language", "ja")],
    )
    .await;
    assert_eq!(ja.json()["code"], "unknown_kind");
}

// ================================================================================================ the fingerprint

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_write_changes_the_etag_reads_do_not_and_an_out_of_band_write_is_seen() {
    if skip() {
        return;
    }
    let fx = fixture("fingerprint", Opts::default());
    let first = call(&fx.router, FETCH_ARCHIVE, &[]).await;
    let etag = first.h("etag").to_owned();
    // Reads of the repository through the API leave the fingerprint alone.
    for uri in [
        "/api/v1/repos/alice/open/tree",
        "/api/v1/repos/alice/open/history",
        "/api/v1/repos/alice/open/verify",
        "/api/v1/repos/alice/open/refs",
        ADVERTISE,
    ] {
        assert_eq!(
            call(&fx.router, uri, &[]).await.status,
            StatusCode::OK,
            "{uri}"
        );
    }
    let same = call(&fx.router, FETCH_ARCHIVE, &[("if-none-match", &etag)]).await;
    assert_eq!(
        same.status,
        StatusCode::NOT_MODIFIED,
        "reads do not change the state"
    );

    // (Simulated) write: the counter is bumped under the W lease.
    let w = fx
        .leases
        .acquire(
            &RepoId::new("r-open"),
            LeaseClass::Write,
            "test write",
            Duration::ZERO,
        )
        .unwrap();
    let revision = fx.export.write_completed(&w).unwrap();
    drop(w);
    assert_eq!(revision, 1);
    assert_eq!(fx.revisions.get(&RepoId::new("r-open")).unwrap(), 1);
    let stale = call(&fx.router, FETCH_ARCHIVE, &[("if-none-match", &etag)]).await;
    assert_eq!(
        stale.status,
        StatusCode::OK,
        "the old validator no longer matches"
    );
    let second_etag = stale.h("etag").to_owned();
    assert_ne!(second_etag, etag);
    assert_eq!(
        fx.metrics.snapshot().per_repo["r-open"].exports,
        2,
        "the next fetch exported again"
    );
    assert_eq!(
        stale.body, first.body,
        "the same bytes (nothing really changed), a different validator"
    );
    assert_eq!(
        call(
            &fx.router,
            FETCH_ARCHIVE,
            &[("if-none-match", &second_etag)]
        )
        .await
        .status,
        StatusCode::NOT_MODIFIED
    );

    // An out-of-band write: a file under `.prikk` changes without planeter knowing.
    std::fs::write(
        fx.open_path.join(".prikk/out-of-band-marker"),
        b"someone else wrote here",
    )
    .unwrap();
    let third = call(
        &fx.router,
        FETCH_ARCHIVE,
        &[("if-none-match", &second_etag)],
    )
    .await;
    assert_eq!(
        third.status,
        StatusCode::OK,
        "an out-of-band write invalidates the cache"
    );
    assert_ne!(third.h("etag"), second_etag);
    // A cache directory is not state.
    let third_etag = third.h("etag").to_owned();
    std::fs::create_dir_all(fx.open_path.join(".prikk/cache")).unwrap();
    std::fs::write(fx.open_path.join(".prikk/cache/scratch.v1"), b"x").unwrap();
    assert_eq!(
        call(&fx.router, FETCH_ARCHIVE, &[("if-none-match", &third_etag)])
            .await
            .status,
        StatusCode::NOT_MODIFIED
    );
}

#[test]
fn the_bump_api_needs_the_w_lease() {
    let stores = Stores::open_in_memory().unwrap();
    let base = scratch("bump");
    let spool = Spool::open(base.join("spool"), 1 << 20).unwrap();
    let store = stores.repositories.clone();
    let hosting = Arc::new(HostingService::new(
        base.join("root"),
        store as Arc<dyn RepositoryStore>,
    ));
    let leases = Arc::new(LeaseManager::new(
        stores.leases.clone(),
        new_boot_id(),
        now,
        Duration::from_secs(1),
    ));
    let export = ExportService::new(
        hosting,
        spool,
        leases.clone(),
        stores.revisions.clone(),
        ExportConfig::default(),
        Arc::new(Metrics::new()),
    );
    let repo = RepoId::new("r");
    let x = leases
        .acquire(&repo, LeaseClass::Export, "x", Duration::ZERO)
        .unwrap();
    let attempt =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| export.write_completed(&x)));
    assert!(
        attempt.is_err(),
        "bumping under an export lease is a programming error"
    );
    drop(x);
    let w = leases
        .acquire(&repo, LeaseClass::Write, "w", Duration::ZERO)
        .unwrap();
    assert_eq!(export.write_completed(&w).unwrap(), 1);
    assert_eq!(export.write_completed(&w).unwrap(), 2);
}

// ================================================================================================ the serve gate

/// A stand-in prikk: `--version` answers the pin; `archive export` writes `junk`; `archive verify` says it is not
/// ok. (The repository is never opened by it.)
fn stand_in(dir: &Path, body: &str) -> PathBuf {
    let p = dir.join("prikk-stand-in");
    std::fs::write(
        &p,
        format!("#!/bin/sh\ncase \"$1\" in --version) echo 'prikk 0.70.0';; *) {body};; esac\n"),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    exec_wait::wait_until_runs(&p);
    p
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_archive_that_does_not_verify_is_never_served_and_never_kept() {
    if skip() {
        return;
    }
    let dir = scratch("gate-bin");
    let bin = stand_in(
        &dir,
        r#"if [ "$2" = "export" ]; then echo junk > "$3"; elif [ "$2" = "verify" ]; then echo '{"schema_version":"prepo-verify-report-v1","ok":false,"structure":{"ok":false},"closure":{"ok":true},"damaged":["x"],"interrupted_appends":[]}'; exit 1; fi"#,
    );
    let fx = fixture(
        "gate",
        Opts {
            binary: Some(bin),
            ..Opts::default()
        },
    );
    let r = call(&fx.router, FETCH_ARCHIVE, &[]).await;
    assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(r.code(), "not_verified");
    assert!(!String::from_utf8_lossy(&r.body).contains("junk"));
    // Nothing is kept: no object, no partial.
    let objects: Vec<_> = walk(&fx.spool_dir.join("objects"));
    assert!(objects.is_empty(), "{objects:?}");
    assert!(walk(&fx.spool_dir.join("incoming")).is_empty());
    assert_eq!(fx.metrics.snapshot().refusals["not_verified"], 1);
    // A second request exports again (a failure is not cached).
    let again = call(&fx.router, FETCH_ARCHIVE, &[]).await;
    assert_eq!(again.code(), "not_verified");
    assert_eq!(fx.metrics.snapshot().refusals["not_verified"], 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_archive_whose_report_says_ok_but_whose_parts_do_not_is_not_served() {
    if skip() {
        return;
    }
    let dir = scratch("gate2-bin");
    let bin = stand_in(
        &dir,
        r#"if [ "$2" = "export" ]; then echo junk > "$3"; elif [ "$2" = "verify" ]; then echo '{"schema_version":"prepo-verify-report-v1","ok":true,"structure":{"ok":true},"closure":{"ok":false},"damaged":[],"interrupted_appends":[]}'; fi"#,
    );
    let fx = fixture(
        "gate2",
        Opts {
            binary: Some(bin),
            ..Opts::default()
        },
    );
    let r = call(&fx.router, FETCH_ARCHIVE, &[]).await;
    assert_eq!(
        r.code(),
        "not_verified",
        "a report is trusted only if every part is ok"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_failing_export_and_a_memory_ceiling_are_named_refusals_and_keep_nothing() {
    if skip() {
        return;
    }
    let dir = scratch("fail-bin");
    let failing = stand_in(&dir, r#"echo "no space left" >&2; exit 1"#);
    let fx = fixture(
        "fail",
        Opts {
            binary: Some(failing),
            ..Opts::default()
        },
    );
    let r = call(&fx.router, FETCH_ARCHIVE, &[]).await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::SERVICE_UNAVAILABLE, "export_failed")
    );
    assert!(
        !String::from_utf8_lossy(&r.body).contains("no space left"),
        "tool output never reaches the client"
    );
    assert!(walk(&fx.spool_dir.join("incoming")).is_empty());

    let dir2 = scratch("ceiling-bin");
    let ceiling = stand_in(
        &dir2,
        r#"echo "memory allocation of 99 bytes failed" >&2; exit 134"#,
    );
    let fx2 = fixture(
        "ceiling",
        Opts {
            binary: Some(ceiling),
            ..Opts::default()
        },
    );
    if have("prlimit") {
        let r = call(&fx2.router, FETCH_ARCHIVE, &[]).await;
        assert_eq!(
            (r.status, r.code().as_str()),
            (StatusCode::SERVICE_UNAVAILABLE, "export_failed")
        );
        assert!(
            r.json()["hint"].as_str().unwrap().contains("memory"),
            "{}",
            r.json()
        );
        assert_eq!(fx2.metrics.snapshot().refusals["export_ceiling"], 1);
    }
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_corrupted_spool_file_is_never_served() {
    if skip() {
        return;
    }
    let fx = fixture("corrupt", Opts::default());
    let first = call(&fx.router, FETCH_ARCHIVE, &[]).await;
    assert_eq!(fx.metrics.snapshot().per_repo["r-open"].exports, 1);
    // Flip a byte in the spooled object.
    let objects = walk(&fx.spool_dir.join("objects"));
    assert_eq!(objects.len(), 1);
    let mut bytes = std::fs::read(&objects[0]).unwrap();
    let mid = bytes.len() / 2;
    bytes[mid] ^= 0xFF;
    std::fs::write(&objects[0], &bytes).unwrap();
    let second = call(&fx.router, FETCH_ARCHIVE, &[]).await;
    assert_eq!(second.status, StatusCode::OK);
    assert_eq!(
        second.body, first.body,
        "the served bytes are the exported ones, not the damaged file"
    );
    assert_eq!(
        fx.metrics.snapshot().per_repo["r-open"].exports,
        2,
        "the damaged object was discarded and exported again"
    );
    assert!(prikk_verify_file(
        "archive",
        &write_tmp("corrupt.archive", &second.body)
    ));
    // A truncated object is the same.
    let objects = walk(&fx.spool_dir.join("objects"));
    let mut bytes = std::fs::read(&objects[0]).unwrap();
    bytes.truncate(bytes.len() / 2);
    std::fs::write(&objects[0], &bytes).unwrap();
    let third = call(&fx.router, FETCH_ARCHIVE, &[]).await;
    assert_eq!(third.body, first.body);
    assert_eq!(fx.metrics.snapshot().per_repo["r-open"].exports, 3);
}

// ================================================================================================ single flight etc.

/// A wrapper around the real prikk: counts `archive export` calls in `counter` and sleeps `secs` first.
fn slow_prikk(dir: &Path, secs: u32) -> (PathBuf, PathBuf) {
    let real = String::from_utf8(
        Command::new("sh")
            .args(["-c", "command -v prikk"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let counter = dir.join("exports.count");
    let p = dir.join("prikk-slow");
    std::fs::write(
        &p,
        format!(
            "#!/bin/sh\nif [ \"$1\" = archive ] && [ \"$2\" = export ]; then echo x >> {}; sleep {secs}; fi\nexec {} \"$@\"\n",
            counter.display(),
            real.trim()
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    exec_wait::wait_until_runs(&p);
    (p, counter)
}

fn count_lines(p: &Path) -> usize {
    std::fs::read_to_string(p)
        .map(|s| s.lines().count())
        .unwrap_or(0)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn n_concurrent_requests_for_one_state_run_one_export() {
    if skip() {
        return;
    }
    let dir = scratch("flight-bin");
    let (bin, counter) = slow_prikk(&dir, 1);
    // One export slot and a lease wait far shorter than the export: only requests that share the leader's export
    // (rather than queue for a slot of their own) can all succeed.
    let cfg = ExportConfig {
        max_concurrent: 1,
        lease_wait: Duration::from_millis(200),
        ..ExportConfig::default()
    };
    let fx = fixture(
        "flight",
        Opts {
            binary: Some(bin),
            config: cfg,
            ..Opts::default()
        },
    );
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let r = fx.router.clone();
            tokio::spawn(async move { call(&r, FETCH_ARCHIVE, &[]).await })
        })
        .collect();
    let replies: Vec<Reply> = futures_join(handles).await;
    for r in &replies {
        assert_eq!(r.status, StatusCode::OK);
        assert_eq!(r.body, replies[0].body);
        assert_eq!(r.h("etag"), replies[0].h("etag"));
    }
    assert_eq!(count_lines(&counter), 1, "eight requests, one prikk export");
    let snap = fx.metrics.snapshot();
    assert_eq!(snap.per_repo["r-open"].exports, 1);
    assert_eq!(
        snap.per_repo["r-open"].cache_misses, 8,
        "the leader and the seven that shared its export"
    );
    assert_eq!(snap.per_repo["r-open"].cache_hits, 0);
    // The ninth is a hit.
    let hit = call(&fx.router, FETCH_ARCHIVE, &[]).await;
    assert_eq!(hit.status, StatusCode::OK);
    assert_eq!(count_lines(&counter), 1);
    assert_eq!(fx.metrics.snapshot().per_repo["r-open"].cache_hits, 1);
    assert!(fx.metrics.snapshot().per_repo["r-open"].hit_rate() > 0.0);
}

async fn futures_join<T: Send + 'static>(handles: Vec<tokio::task::JoinHandle<T>>) -> Vec<T> {
    let mut out = Vec::new();
    for h in handles {
        out.push(h.await.unwrap());
    }
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn concurrent_exports_are_bounded_and_the_overflow_is_busy_with_a_retry_hint() {
    if skip() {
        return;
    }
    let dir = scratch("slots-bin");
    let (bin, _) = slow_prikk(&dir, 3);
    let cfg = ExportConfig {
        max_concurrent: 2,
        lease_wait: Duration::from_secs(1),
        ..ExportConfig::default()
    };
    let fx = fixture(
        "slots",
        Opts {
            binary: Some(bin),
            config: cfg,
            ..Opts::default()
        },
    );
    // Three different repositories at once: two exports run, the third waits a second for a slot and is refused.
    let uris = [
        "/api/v1/repos/alice/open/transport/fetch?kind=archive",
        "/api/v1/repos/alice/recv/transport/fetch?kind=archive",
        "/api/v1/repos/alice/app/transport/fetch?kind=archive",
    ];
    let handles: Vec<_> = uris
        .iter()
        .map(|u| {
            let (r, u) = (fx.router.clone(), u.to_string());
            tokio::spawn(async move { call(&r, &u, &[TOKEN]).await })
        })
        .collect();
    let replies = futures_join(handles).await;
    let ok = replies
        .iter()
        .filter(|r| r.status == StatusCode::OK)
        .count();
    let busy: Vec<&Reply> = replies
        .iter()
        .filter(|r| r.status == StatusCode::SERVICE_UNAVAILABLE)
        .collect();
    assert_eq!(
        (ok, busy.len()),
        (2, 1),
        "{:?}",
        replies.iter().map(|r| r.status).collect::<Vec<_>>()
    );
    assert_eq!(busy[0].code(), "busy");
    assert!(
        busy[0].h("retry-after").parse::<u64>().unwrap() >= 1,
        "a retry hint"
    );
    assert_eq!(fx.metrics.snapshot().refusals["busy"], 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn a_writer_holding_the_repository_makes_a_fetch_busy_and_readers_do_not() {
    if skip() {
        return;
    }
    let cfg = ExportConfig {
        lease_wait: Duration::from_millis(600),
        ..ExportConfig::default()
    };
    let fx = fixture(
        "w-lease",
        Opts {
            config: cfg,
            ..Opts::default()
        },
    );
    let w = fx
        .leases
        .acquire(
            &RepoId::new("r-open"),
            LeaseClass::Write,
            "sync accept",
            Duration::ZERO,
        )
        .unwrap();
    let t = Instant::now();
    let r = call(&fx.router, FETCH_ARCHIVE, &[]).await;
    assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(r.code(), "busy");
    assert!(r.h("retry-after").parse::<u64>().is_ok());
    assert!(
        t.elapsed() >= Duration::from_millis(500),
        "the wait is bounded, not skipped: {:?}",
        t.elapsed()
    );
    // A 304 and the advertisement need no export and do not wait for the writer.
    let adv = call(&fx.router, ADVERTISE, &[]).await;
    assert_eq!(adv.status, StatusCode::OK);
    let etag = adv.json()["archive"]["etag"].as_str().unwrap().to_owned();
    // The writer still holds, and the 304 is answered all the same: with a wait for the writer the answer would have been `busy` at the end
    // of the 600 ms wait, never a 304. (The old form timed the answer, under half a second, which a slow host fails without a queue.)
    let not_modified = call(&fx.router, FETCH_ARCHIVE, &[("if-none-match", &etag)]).await;
    assert_eq!(not_modified.status, StatusCode::NOT_MODIFIED);
    assert!(
        fx.leases.holder_of(&RepoId::new("r-open")).is_some(),
        "the writer was still holding when the 304 was answered"
    );
    drop(w);
    // With the writer gone the fetch works; a reader lease never blocks an export.
    let _reader = fx
        .leases
        .acquire(
            &RepoId::new("r-open"),
            LeaseClass::Read,
            "read",
            Duration::ZERO,
        )
        .unwrap();
    assert_eq!(
        call(&fx.router, FETCH_ARCHIVE, &[]).await.status,
        StatusCode::OK
    );
}

// ================================================================================================ T4 reads stay unblocked

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn reads_succeed_while_an_export_runs_and_a_slow_client_holds_no_lease() {
    if skip() {
        return;
    }
    let dir = scratch("reads-bin");
    let (bin, counter) = slow_prikk(&dir, 2);
    let fx = fixture(
        "reads",
        Opts {
            binary: Some(bin),
            ..Opts::default()
        },
    );
    let export = {
        let r = fx.router.clone();
        tokio::spawn(async move { call(&r, FETCH_ARCHIVE, &[]).await })
    };
    // Wait until the export is really running.
    let end = Instant::now() + Duration::from_secs(10);
    while count_lines(&counter) == 0 && Instant::now() < end {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(count_lines(&counter), 1);
    assert_eq!(
        fx.leases.holder_of(&RepoId::new("r-open")),
        Some(LeaseClass::Export),
        "the export holds X while it runs"
    );
    // The A10-style loop: reads (tree, log, verify, refs) keep succeeding for as long as the export runs.
    let mut calls = 0;
    let mut failed = Vec::new();
    while !export.is_finished() {
        for uri in [
            "/api/v1/repos/alice/open/tree",
            "/api/v1/repos/alice/open/history",
            "/api/v1/repos/alice/open/verify",
            "/api/v1/repos/alice/open/refs",
        ] {
            let r = call(&fx.router, uri, &[]).await;
            calls += 1;
            if r.status != StatusCode::OK {
                failed.push((uri, r.status));
            }
        }
    }
    assert!(calls >= 8, "the loop ran {calls} calls");
    assert!(
        failed.is_empty(),
        "reads failed during an export: {failed:?}"
    );
    let served = export.await.unwrap();
    assert_eq!(served.status, StatusCode::OK);

    // A client throttled to 1 KiB/s mid-download does not hold the X lease: it is free while the bytes drain.
    let resp = fx
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri(FETCH_ARCHIVE)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let mut stream = resp.into_body().into_data_stream();
    use futures_stream::StreamExt as _;
    let started = Instant::now();
    let mut got = 0usize;
    while started.elapsed() < Duration::from_secs(3) {
        let Some(chunk) = stream.next().await else {
            break;
        };
        got += chunk.unwrap().len().min(1024);
        // Mid-download: no lease is held by this transfer, and another writer can take W at once.
        assert_eq!(
            fx.leases.holder_of(&RepoId::new("r-open")),
            None,
            "a slow client holds no lock"
        );
        let w = fx
            .leases
            .acquire(
                &RepoId::new("r-open"),
                LeaseClass::Write,
                "w",
                Duration::ZERO,
            )
            .expect("W is free while a client drains");
        drop(w);
        tokio::time::sleep(Duration::from_secs(1)).await; // ~1 KiB/s
    }
    assert!(got > 0);
    drop(stream);
}

/// `StreamExt::next` without a new dependency: a tiny poll_fn over `Stream`.
mod futures_stream {
    use std::pin::Pin;
    use std::task::{Context, Poll};
    pub trait StreamExt: Sized {
        fn next(&mut self) -> Next<'_, Self>
        where
            Self: Unpin;
    }
    impl<S: futures_core::Stream + Unpin> StreamExt for S {
        fn next(&mut self) -> Next<'_, Self> {
            Next(self)
        }
    }
    pub struct Next<'a, S>(&'a mut S);
    impl<S: futures_core::Stream + Unpin> std::future::Future for Next<'_, S> {
        type Output = Option<S::Item>;
        fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
            Pin::new(&mut *self.0).poll_next(cx)
        }
    }
    #[allow(dead_code)]
    pub fn unused(_: Poll<()>) {}
}

// ================================================================================================ T6 edge limits

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_rate_limits_answer_429_with_retry_after_and_say_nothing_about_any_repository() {
    if skip() {
        return;
    }
    let _turn = CLOCK.lock().await;
    NOW.store(2_000_000, Ordering::Relaxed);
    let fx = fixture(
        "rate",
        Opts {
            ip_limit: 4,
            ..Opts::default()
        },
    );
    // Four requests are within the limit, whichever repository they name (a hidden one included).
    for uri in [
        "/api/v1/repos/alice/app/transport/advertise",
        "/api/v1/repos/alice/ghost/transport/advertise",
        ADVERTISE,
        FETCH_ARCHIVE,
    ] {
        let r = call(&fx.router, uri, &[]).await;
        assert_ne!(r.status, StatusCode::TOO_MANY_REQUESTS, "{uri}");
    }
    // The fifth is refused: the same answer for a hidden, an absent and a public repository.
    let mut answers = Vec::new();
    for uri in [
        "/api/v1/repos/alice/app/transport/advertise",
        "/api/v1/repos/alice/ghost/transport/fetch?kind=archive",
        FETCH_ARCHIVE,
        ADVERTISE,
    ] {
        let r = call(&fx.router, uri, &[]).await;
        assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS, "{uri}");
        assert_eq!(r.code(), "rate_limited");
        let after: u64 = r.h("retry-after").parse().unwrap();
        assert!((1..=60).contains(&after), "{after}");
        answers.push((r.body.clone(), r.h("retry-after").to_owned()));
    }
    assert!(
        answers.windows(2).all(|w| w[0] == w[1]),
        "the answers are identical whatever the repository"
    );
    assert!(fx.metrics.snapshot().refusals["rate_limited"] >= 4);
    // A minute later the window has passed.
    NOW.store(2_000_061, Ordering::Relaxed);
    assert_ne!(
        call(&fx.router, ADVERTISE, &[]).await.status,
        StatusCode::TOO_MANY_REQUESTS
    );
    NOW.store(1_000_000, Ordering::Relaxed);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_per_user_limit_counts_a_signed_in_caller_wherever_they_come_from() {
    if skip() {
        return;
    }
    let _turn = CLOCK.lock().await;
    NOW.store(3_000_000, Ordering::Relaxed);
    let fx = fixture(
        "rate-user",
        Opts {
            principal_limit: 2,
            ..Opts::default()
        },
    );
    for _ in 0..2 {
        assert_eq!(
            call(&fx.router, ADVERTISE, &[TOKEN]).await.status,
            StatusCode::OK
        );
    }
    let r = call(&fx.router, ADVERTISE, &[TOKEN]).await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    // An anonymous request is not counted against the user.
    assert_eq!(
        call(&fx.router, ADVERTISE, &[]).await.status,
        StatusCode::OK
    );
    NOW.store(1_000_000, Ordering::Relaxed);
}

#[test]
fn the_limiter_is_a_sliding_window_and_bounded() {
    let l = RateLimiter::new(3, Duration::from_secs(60));
    for t in [100, 101, 102] {
        assert_eq!(l.check("k", t), Ok(()));
    }
    assert_eq!(
        l.check("k", 103),
        Err(57),
        "retry when the oldest request leaves the window"
    );
    assert_eq!(
        l.check("other", 103),
        Ok(()),
        "another key has its own window"
    );
    assert_eq!(l.check("k", 160), Ok(()), "the first has expired");
    assert_eq!(l.check("k", 161), Ok(()));
    assert_eq!(l.check("k", 162), Ok(()));
    assert_eq!(l.check("k", 163), Err(57), "160 + 60 - 163");
    // A refused request is not counted: it does not push the window out.
    let l = RateLimiter::new(1, Duration::from_secs(10));
    assert_eq!(l.check("k", 0), Ok(()));
    for t in 1..9 {
        assert!(l.check("k", t).is_err());
    }
    assert_eq!(l.check("k", 10), Ok(()));
}

// ================================================================================================ T5 instrumentation

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_counters_say_changed_unchanged_kind_bytes_cache_and_wait() {
    if skip() {
        return;
    }
    let fx = fixture("metrics", Opts::default());
    let a = call(&fx.router, FETCH_ARCHIVE, &[]).await;
    let etag = a.h("etag").to_owned();
    let _ = call(&fx.router, FETCH_ARCHIVE, &[]).await; // a hit
    let _ = call(&fx.router, FETCH_ARCHIVE, &[("if-none-match", &etag)]).await; // 304
    let b = call(&fx.router, FETCH_BUNDLE, &[]).await;
    let s = fx.metrics.snapshot();
    assert_eq!(s.fetches_changed, 3);
    assert_eq!(s.fetches_unchanged, 1);
    assert_eq!(s.by_kind["archive"], 3);
    assert_eq!(s.by_kind["bundle"], 1);
    assert_eq!(s.bytes_served, (2 * a.body.len() + b.body.len()) as u64);
    let repo = &s.per_repo["r-open"];
    assert_eq!(repo.exports, 2);
    assert_eq!((repo.cache_hits, repo.cache_misses), (1, 2));
    assert!((repo.hit_rate() - 1.0 / 3.0).abs() < 1e-9);
    assert!(s.wall_total > Duration::ZERO);
}

// ================================================================================================ the real sandbox

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn under_the_real_sandbox_the_export_writes_into_the_spool_mount_and_nowhere_else() {
    if skip() {
        return;
    }
    if !sandbox_gate::sandbox_works() {
        eprintln!("skipping: needs bubblewrap (with user namespaces) and prlimit");
        return;
    }
    // The spool and the repositories live under one scratch base; the sandbox mounts the spool read-write and
    // each repository read-write for its own calls only.
    let fx = fixture(
        "bwrap",
        Opts {
            sandbox: planeter_prikk::Sandbox::default(),
            ..Opts::default()
        },
    );
    let a = call(&fx.router, FETCH_ARCHIVE, &[]).await;
    assert_eq!(
        a.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&a.body)
    );
    assert!(prikk_verify_file(
        "archive",
        &write_tmp("bwrap.archive", &a.body)
    ));
    let b = call(&fx.router, FETCH_BUNDLE, &[]).await;
    assert_eq!(b.status, StatusCode::OK);
    assert!(walk(&fx.spool_dir.join("incoming")).is_empty());
    // A deadline is a named refusal and keeps nothing: a stand-in that sleeps past a one-second deadline.
    let dir = scratch("bwrap-slow-bin");
    // (A shell script and `sleep` are all the sandbox's read-only /usr offers: no wrapper around the real prikk.)
    let slow = stand_in(&dir, r#"if [ "$2" = "export" ]; then sleep 120; fi"#);
    // A ten-second deadline against a stand-in that sleeps two minutes: the deadline's value is not what this test holds (it holds that the write
    // lands in the spool mount and nowhere else, and that an export that does not finish is `export_failed`); one second could end before the
    // sandboxed call had started on a loaded host, and the answer was then `unavailable` (1 in 100 loaded runs).
    let cfg = ExportConfig {
        deadline: Duration::from_secs(10),
        ..ExportConfig::default()
    };
    let fx2 = fixture(
        "bwrap-deadline",
        Opts {
            sandbox: planeter_prikk::Sandbox::default(),
            binary: Some(slow),
            config: cfg,
            ..Opts::default()
        },
    );
    let t = Instant::now();
    let r = call(&fx2.router, FETCH_ARCHIVE, &[]).await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::SERVICE_UNAVAILABLE, "export_failed"),
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    assert!(
        r.json()["hint"].as_str().unwrap().contains("deadline"),
        "{}",
        r.json()
    );
    // the stand-in sleeps two minutes and the deadline is ten seconds: a call that came back at all, within a guard no loaded host reaches,
    // came back because the deadline killed it
    assert!(
        t.elapsed() < Duration::from_secs(60),
        "the deadline bounded the call: {:?}",
        t.elapsed()
    );
    assert_eq!(fx2.metrics.snapshot().refusals["export_deadline"], 1);
    assert!(walk(&fx2.spool_dir.join("incoming")).is_empty());
    assert!(walk(&fx2.spool_dir.join("objects")).is_empty());
}

// ================================================================================================ the OpenAPI drift guard

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_advertisement_serializes_to_exactly_the_fields_the_document_declares() {
    if skip() {
        return;
    }
    let fx = fixture("openapi", Opts::default());
    let doc = call(&fx.router, "/api/v1/openapi.json", &[]).await.json();
    let props = |schema: &str| -> BTreeSet<String> {
        doc["components"]["schemas"][schema]["properties"]
            .as_object()
            .unwrap_or_else(|| panic!("{schema} is not in the document"))
            .keys()
            .cloned()
            .collect()
    };
    let keys = |v: &serde_json::Value| -> BTreeSet<String> {
        v.as_object().unwrap().keys().cloned().collect()
    };
    let j = call(&fx.router, ADVERTISE, &[]).await.json();
    assert_eq!(keys(&j), props("Advertisement"));
    assert_eq!(keys(&j["archive"]), props("Offer"));
    let main = j["refs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "heads/main")
        .unwrap();
    assert_eq!(keys(main), props("AdvertisedRef"));
    assert_eq!(keys(&main["fetch"][0]), props("Offer"));
    // The two operations and their error codes are documented.
    let fetch = &doc["paths"]["/api/v1/repos/{owner}/{name}/transport/fetch"]["get"];
    for status in ["200", "206", "304", "416", "422", "429", "503"] {
        assert!(
            fetch["responses"][status].is_object(),
            "fetch documents {status}"
        );
    }
    let codes = doc["components"]["schemas"]["Error"]["properties"]["code"]["enum"]
        .as_array()
        .unwrap();
    for c in [
        "transport_off",
        "unknown_ref",
        "unknown_kind",
        "bundle_of_received_ref",
        "no_have_list",
        "not_verified",
        "export_failed",
        "rate_limited",
        "range_not_satisfiable",
    ] {
        assert!(
            codes.iter().any(|x| x == c),
            "{c} is an error code of the document"
        );
    }
    assert!(
        doc["paths"]["/api/v1/repos/{owner}/{name}/transport/advertise"]["get"]["responses"]["429"]
            .is_object()
    );
    let have = &doc["paths"]["/api/v1/repos/{owner}/{name}/transport/have"]["get"];
    for status in ["200", "206", "304", "422", "429", "503"] {
        assert!(
            have["responses"][status].is_object(),
            "the have-list documents {status}"
        );
    }
    assert!(
        have["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["name"] == "ref" && p["required"] == true)
    );
}

// ================================================================================================ T0(b): a narrower mount

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn under_the_real_sandbox_an_export_sees_its_own_working_directory_and_no_other_spool_object()
{
    if skip() {
        return;
    }
    if !sandbox_gate::sandbox_works() {
        eprintln!("skipping: needs bubblewrap (with user namespaces) and prlimit");
        return;
    }
    // A stand-in prikk that, as `archive export`, writes into the file it was given a report of what it can do
    // to the rest of the spool; and whose `archive verify` accepts anything (the report is the "archive").
    let dir = scratch("isolation-bin");
    let bin = stand_in(
        &dir,
        r#"if [ "$2" = "export" ]; then
  out="$3"; work=$(dirname "$out"); spool=$(dirname "$(dirname "$work")")
  {
    echo "own-dir-write: $(echo ok > "$work/note" 2>/dev/null && echo ok || echo fail)"
    echo "objects-listing: $(ls "$spool/objects" 2>/dev/null | wc -l)"
    echo "objects-read: $(cat "$spool"/objects/*/* 2>/dev/null | wc -c)"
    echo "objects-write: $(echo x > "$spool/objects/planted" 2>/dev/null && echo ok || echo fail)"
    echo "spool-write: $(echo x > "$spool/planted" 2>/dev/null && echo ok || echo fail)"
    echo "incoming-write: $(echo x > "$spool/incoming/planted.partial" 2>/dev/null && echo ok || echo fail)"
    echo "sibling-work-dirs: $(ls "$spool/work" 2>/dev/null | wc -l)"
    echo "sibling-read: $(cat "$spool"/work/*/secret 2>/dev/null | wc -c)"
    echo "sibling-write: $(echo x > "$spool"/work/other-export/planted 2>/dev/null && echo ok || echo fail)"
  } > "$out"
elif [ "$2" = "verify" ]; then
  echo '{"schema_version":"prepo-verify-report-v1","ok":true,"structure":{"ok":true},"closure":{"ok":true},"damaged":[],"interrupted_appends":[]}'
fi"#,
    );
    let fx = fixture(
        "isolation",
        Opts {
            binary: Some(bin),
            sandbox: planeter_prikk::Sandbox::default(),
            ..Opts::default()
        },
    );
    // A stored object and another export's working directory, both of which the stand-in must not reach.
    let victim = fx
        .export
        .spool()
        .put(&mut std::io::Cursor::new(
            b"another artifact, not for this export".to_vec(),
        ))
        .unwrap();
    let other = fx.spool_dir.join("work/other-export");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("secret"), b"another export's file").unwrap();

    let r = call(&fx.router, FETCH_ARCHIVE, &[]).await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let report = String::from_utf8_lossy(&r.body).into_owned();
    let line = |k: &str| {
        report
            .lines()
            .find(|l| l.starts_with(k))
            .unwrap_or_else(|| panic!("{k}: {report}"))
            .to_owned()
    };
    assert_eq!(
        line("own-dir-write"),
        "own-dir-write: ok",
        "it can write its own working directory\n{report}"
    );
    assert_eq!(
        line("objects-listing"),
        "objects-listing: 0",
        "stored objects are not even listed\n{report}"
    );
    assert_eq!(line("objects-read"), "objects-read: 0", "{report}");
    assert_eq!(line("objects-write"), "objects-write: fail", "{report}");
    // (A write under a directory that bubblewrap only made to hold the mount lands in the sandbox's private
    // in-memory root and vanishes with it: only the host check below says anything about it.)
    assert_eq!(
        line("sibling-work-dirs"),
        "sibling-work-dirs: 1",
        "it sees only its own working directory\n{report}"
    );
    assert_eq!(line("incoming-write"), "incoming-write: fail", "{report}");
    assert_eq!(line("sibling-read"), "sibling-read: 0", "{report}");
    assert_eq!(line("sibling-write"), "sibling-write: fail", "{report}");
    // And on the host nothing was planted or disturbed.
    assert!(!fx.spool_dir.join("planted").exists());
    assert!(!fx.spool_dir.join("objects/planted").exists());
    assert!(!fx.spool_dir.join("incoming/planted.partial").exists());
    assert!(!other.join("planted").exists());
    assert_eq!(
        std::fs::read(other.join("secret")).unwrap(),
        b"another export's file"
    );
    assert!(
        fx.export.spool().verify_object(&victim),
        "the stored object is intact"
    );
    // The export's own directory is gone once it is done; the other export's directory is still there.
    let left: Vec<_> = std::fs::read_dir(fx.spool_dir.join("work"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(
        left,
        vec![std::ffi::OsString::from("other-export")],
        "only the directory that was not ours remains: {left:?}"
    );
}

// ================================================================================================ RFC 004 part 8: the have-list

/// A stand-in body that is the real prikk for everything (the listing of refs, the log) except `sync have`, which runs
/// `have_body` (the arguments are `sync have REF --output FILE`).
fn real_but(have_body: &str) -> String {
    format!(r#"if [ "$1" = sync ] && [ "$2" = have ]; then {have_body}; else exec prikk "$@"; fi"#)
}

const HAVE_MAIN: &str = "/api/v1/repos/alice/open/transport/have?ref=heads/main";

/// What the repository's own `prikk sync have <ref>` writes (keyless: it needs no key of the repository).
fn local_have(repo: &Path, ref_name: &str, out: &Path) -> Vec<u8> {
    let st = Command::new("prikk")
        .args(["sync", "have", ref_name, "--output", out.to_str().unwrap()])
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(
        st.status.success(),
        "{}",
        String::from_utf8_lossy(&st.stderr)
    );
    std::fs::read(out).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_have_list_is_the_psynchv1_file_with_its_length_etag_and_no_cache_and_a_matching_etag_is_304()
 {
    if skip() {
        return;
    }
    let fx = fixture("have-serve", Opts::default());
    let r = call(&fx.router, HAVE_MAIN, &[]).await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    assert!(
        r.body.starts_with(b"PSYNCHV1"),
        "{:?}",
        &r.body[..r.body.len().min(16)]
    );
    assert_eq!(r.h("content-type"), "application/octet-stream");
    assert_eq!(r.h("content-length"), r.body.len().to_string());
    assert_eq!(r.h("cache-control"), "private, no-cache");
    assert!(r.h("etag").starts_with('"'));
    assert!(
        r.h("content-disposition").contains(".have"),
        "{}",
        r.h("content-disposition")
    );
    // It is what prikk itself writes for that ref of that repository.
    let local = local_have(
        &fx.open_path,
        "heads/main",
        &write_tmp("have-local-main", b""),
    );
    assert_eq!(r.body, local, "the served have-list is prikk's own");
    // The advertisement offers it, with the ETag the route returns, and its size once it is known.
    let adv = call(&fx.router, ADVERTISE, &[]).await.json();
    let main = adv["refs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["name"] == "heads/main")
        .unwrap();
    let offer = main["fetch"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["kind"] == "have")
        .unwrap();
    assert_eq!(offer["etag"], r.h("etag"));
    assert_eq!(offer["size"].as_u64().unwrap(), r.body.len() as u64);
    // The conditional request: no body, the same ETag.
    let again = call(&fx.router, HAVE_MAIN, &[("if-none-match", r.h("etag"))]).await;
    assert_eq!(again.status, StatusCode::NOT_MODIFIED);
    assert!(again.body.is_empty());
    assert_eq!(again.h("etag"), r.h("etag"));
    // A repeat is served from the spool: one production.
    let third = call(&fx.router, HAVE_MAIN, &[]).await;
    assert_eq!((third.status, &third.body), (StatusCode::OK, &r.body));
    // Two answered, one 304; a have-list is not an export.
    let snap = fx.metrics.snapshot();
    assert_eq!(
        (
            snap.fetches_changed,
            snap.fetches_unchanged,
            snap.by_kind.get("have").copied()
        ),
        (2, 1, Some(3)),
        "{snap:?}"
    );
    assert_eq!(snap.per_repo["r-open"].exports, 0, "{snap:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_etag_of_a_have_list_is_the_refs_state_and_differs_per_ref_and_from_the_bundles() {
    if skip() {
        return;
    }
    let fx = fixture("have-etag", Opts::default());
    let main = call(&fx.router, HAVE_MAIN, &[]).await;
    let dev = call(
        &fx.router,
        "/api/v1/repos/alice/open/transport/have?ref=heads/dev",
        &[],
    )
    .await;
    let bundle = call(&fx.router, FETCH_BUNDLE, &[]).await;
    for r in [&main, &dev] {
        assert_eq!(r.status, StatusCode::OK);
    }
    let etags: BTreeSet<&str> = [main.h("etag"), dev.h("etag"), bundle.h("etag")].into();
    assert_eq!(etags.len(), 3, "one ETag per (kind, ref): {etags:?}");
    // A validator of another ref does not make this one a 304.
    let wrong = call(&fx.router, HAVE_MAIN, &[("if-none-match", dev.h("etag"))]).await;
    assert_eq!(wrong.status, StatusCode::OK);
    // A write moves the state: the have-list is produced again, with a new ETag.
    let w = fx
        .leases
        .acquire(
            &RepoId::new("r-open"),
            LeaseClass::Write,
            "sync accept",
            Duration::ZERO,
        )
        .unwrap();
    fx.export.write_completed(&w).unwrap();
    drop(w);
    let after = call(&fx.router, HAVE_MAIN, &[("if-none-match", main.h("etag"))]).await;
    assert_eq!(
        after.status,
        StatusCode::OK,
        "a stale validator is not a 304 after a write"
    );
    assert_ne!(after.h("etag"), main.h("etag"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn only_a_published_branch_has_a_have_list_and_the_refusals_are_named() {
    if skip() {
        return;
    }
    let fx = fixture("have-refusals", Opts::default());
    // `recv` only received a ref: the advertisement offers nothing for it, and the route says why.
    let adv = call(
        &fx.router,
        "/api/v1/repos/alice/recv/transport/advertise",
        &[],
    )
    .await
    .json();
    let received = adv["refs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["state"] == "received")
        .unwrap();
    assert!(received["fetch"].as_array().unwrap().is_empty());
    let name = received["name"].as_str().unwrap().to_owned();
    let r = call(
        &fx.router,
        &format!("/api/v1/repos/alice/recv/transport/have?ref={name}"),
        &[],
    )
    .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "no_have_list")
    );
    assert!(!r.body.starts_with(b"PSYNCHV1"));
    // A tag has none either (prikk: `sync have` takes a branch), and the advertisement does not offer it.
    let r = call(
        &fx.router,
        "/api/v1/repos/alice/open/transport/have?ref=tags/v1",
        &[],
    )
    .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "no_have_list")
    );
    let adv = call(&fx.router, ADVERTISE, &[]).await.json();
    let tag = adv["refs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["name"] == "tags/v1")
        .unwrap();
    let kinds: Vec<&str> = tag["fetch"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["bundle"]);
    // An unknown ref, and no ref at all.
    let r = call(
        &fx.router,
        "/api/v1/repos/alice/open/transport/have?ref=heads/nope",
        &[],
    )
    .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "unknown_ref")
    );
    let r = call(&fx.router, "/api/v1/repos/alice/open/transport/have", &[]).await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::BAD_REQUEST, "invalid_request")
    );
    // Nothing was produced for a refusal.
    assert!(walk(&fx.spool_dir.join("objects")).is_empty());
    // The texts follow Accept-Language.
    let ja = call(
        &fx.router,
        &format!("/api/v1/repos/alice/recv/transport/have?ref={name}"),
        &[("accept-language", "ja")],
    )
    .await;
    assert!(
        ja.json()["message"].as_str().unwrap().contains("have"),
        "{}",
        ja.json()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_have_list_is_read_gated_like_the_advertisement_and_hidden_and_absent_answer_alike() {
    if skip() {
        return;
    }
    let fx = fixture("have-matrix", Opts::default());
    let private = "/api/v1/repos/alice/app/transport/have?ref=heads/main";
    let ghost = "/api/v1/repos/alice/ghost/transport/have?ref=heads/main";
    // Anonymous: the public repository answers, the private and the absent one are the same 404.
    assert_eq!(
        call(&fx.router, HAVE_MAIN, &[]).await.status,
        StatusCode::OK
    );
    let (hidden, absent) = (
        call(&fx.router, private, &[]).await,
        call(&fx.router, ghost, &[]).await,
    );
    assert_eq!(hidden.status, StatusCode::NOT_FOUND);
    assert_eq!(
        (hidden.status, hidden.body.clone()),
        (absent.status, absent.body.clone())
    );
    // The owner's token reads the private one; a stranger's token is the same 404 as the anonymous one.
    let alice = [("authorization", "Bearer tok-alice")];
    let r = call(&fx.router, private, &alice).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.body.starts_with(b"PSYNCHV1"));
    let stranger = [("authorization", "Bearer tok-nobody")];
    let s = call(&fx.router, private, &stranger).await;
    assert_eq!((s.status, s.body), (hidden.status, hidden.body));
    // A ref the repository lacks is told only to a reader.
    let q = call(
        &fx.router,
        "/api/v1/repos/alice/app/transport/have?ref=heads/nope",
        &[],
    )
    .await;
    assert_eq!(q.status, StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_a_spool_the_have_route_says_so_and_a_stranger_still_gets_404() {
    if skip() {
        return;
    }
    let fx = fixture(
        "have-off",
        Opts {
            transport: false,
            ..Opts::default()
        },
    );
    let r = call(&fx.router, HAVE_MAIN, &[]).await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::SERVICE_UNAVAILABLE, "transport_off")
    );
    let hidden = call(
        &fx.router,
        "/api/v1/repos/alice/app/transport/have?ref=heads/main",
        &[],
    )
    .await;
    assert_eq!(hidden.status, StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_have_list_that_prikk_did_not_write_properly_is_never_served_and_never_kept() {
    if skip() {
        return;
    }
    let dir = scratch("have-bad-bin");
    // `sync have` writes junk and succeeds: the file is not a have-list.
    let bin = stand_in(&dir, &real_but(r#"echo junk > "$5""#));
    let fx = fixture(
        "have-bad",
        Opts {
            binary: Some(bin),
            ..Opts::default()
        },
    );
    let r = call(&fx.router, HAVE_MAIN, &[]).await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::SERVICE_UNAVAILABLE, "not_verified")
    );
    assert!(!String::from_utf8_lossy(&r.body).contains("junk"));
    assert!(walk(&fx.spool_dir.join("objects")).is_empty());
    assert!(walk(&fx.spool_dir.join("incoming")).is_empty());
    // A failing or killed `sync have` leaves nothing half-served either: the partial file is discarded.
    let dir = scratch("have-killed-bin");
    let bin = stand_in(&dir, &real_but(r#"printf PSYNCHV1 > "$5"; kill -9 $$"#));
    let fx = fixture(
        "have-killed",
        Opts {
            binary: Some(bin),
            ..Opts::default()
        },
    );
    let r = call(&fx.router, HAVE_MAIN, &[]).await;
    assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(r.code(), "export_failed");
    assert!(walk(&fx.spool_dir.join("objects")).is_empty());
    assert!(walk(&fx.spool_dir.join("incoming")).is_empty());
    // The next request produces it again (a failure is not cached).
    let again = call(&fx.router, HAVE_MAIN, &[]).await;
    assert_eq!(again.code(), "export_failed");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn a_have_list_takes_the_read_lease_so_a_writer_is_never_blocked_by_it_nor_it_by_a_writer() {
    if skip() {
        return;
    }
    // A slow `sync have`: while it runs, the repository's write lease is free to take at once (an export would hold X).
    let dir = scratch("have-slow-bin");
    let marker = dir.join("started");
    // The have-list runs until the test lets it go (a file it creates); a guard of a minute ends it if the test dies first. It does not
    // run "for two seconds": on a slow host two seconds can be over before the test looks.
    let release = dir.join("release");
    let bin = stand_in(
        &dir,
        &real_but(&format!(
            r#"touch {m}; i=0; while [ ! -e {r} ] && [ $i -lt 1200 ]; do sleep 0.05; i=$((i+1)); done; printf 'PSYNCHV1' > "$5""#,
            m = marker.display(),
            r = release.display()
        )),
    );
    let fx = Arc::new(fixture(
        "have-slow",
        Opts {
            binary: Some(bin),
            ..Opts::default()
        },
    ));
    let router = fx.router.clone();
    let pending = tokio::spawn(async move { call(&router, HAVE_MAIN, &[]).await });
    let end = Instant::now() + Duration::from_secs(20);
    while !marker.exists() {
        assert!(Instant::now() < end, "the stand-in never started");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // A read lease is a counter that excludes no one; an X or W lease would be held by name (`holder_of`) and would make the
    // writer below wait.
    assert_eq!(
        fx.leases.holder_of(&RepoId::new("r-open")),
        None,
        "no exclusive lease is held by a have-list"
    );
    // A zero wait: the lease is granted at once or it is `Busy`; the have-list is still running (its marker file is there, and `pending`
    // has not been awaited), so a grant is the ordering. (The old form timed the grant, under half a second.)
    assert!(!pending.is_finished(), "the have-list was still running");
    let w = fx
        .leases
        .acquire(
            &RepoId::new("r-open"),
            LeaseClass::Write,
            "sync accept",
            Duration::ZERO,
        )
        .expect("a writer does not wait for a have-list");
    drop(w);
    std::fs::write(&release, b"").unwrap();
    let r = pending.await.unwrap();
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    // Served from the spool, a slow client holds no lease: the response is complete here and the repository is free.
    assert_eq!(fx.leases.holder_of(&RepoId::new("r-open")), None);
    assert!(
        fx.leases
            .try_acquire(&RepoId::new("r-open"), LeaseClass::Write, "sync accept")
            .is_ok()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_writer_holding_the_repository_does_not_make_a_have_list_busy() {
    if skip() {
        return;
    }
    let fx = fixture("have-w-lease", Opts::default());
    let w = fx
        .leases
        .acquire(
            &RepoId::new("r-open"),
            LeaseClass::Write,
            "sync accept",
            Duration::ZERO,
        )
        .unwrap();
    // An archive fetch is busy beside a writer (X excludes W); a have-list is a read and is not.
    let r = call(&fx.router, HAVE_MAIN, &[]).await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    drop(w);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_have_list_hit_is_served_without_admission_and_a_miss_is_admitted_by_its_cost() {
    if skip() {
        return;
    }
    // A budget no read fits in: every production is refused as over budget (`422 too_large`), a hit is not a production.
    let fx = fixture(
        "have-admission",
        Opts {
            gate_budget: Some(8 << 20),
            ..Opts::default()
        },
    );
    let miss = call(&fx.router, HAVE_MAIN, &[]).await;
    assert_eq!(
        (miss.status, miss.code().as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "too_large"),
        "{}",
        String::from_utf8_lossy(&miss.body)
    );
    assert!(walk(&fx.spool_dir.join("objects")).is_empty());
    // Warm the spool outside the gate (the service itself), then ask over HTTP: a hit, served as it is.
    let record = fx.store.get(&RepoId::new("r-open")).unwrap().unwrap();
    fx.export
        .artifact(&record, Kind::Have, Some("heads/main"), &|| Ok(()))
        .expect("the service produces it");
    let hit = call(&fx.router, HAVE_MAIN, &[]).await;
    assert_eq!(
        hit.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&hit.body)
    );
    assert!(hit.body.starts_with(b"PSYNCHV1"));
    // Another ref is a miss again.
    let other = call(
        &fx.router,
        "/api/v1/repos/alice/open/transport/have?ref=heads/dev",
        &[],
    )
    .await;
    assert_eq!(other.code(), "too_large");
    assert_eq!(fx.metrics.snapshot().refusals["over_budget"], 2);
}

// ================================================================================================ IS-75: a file that vanishes under the fingerprint refuses nothing

/// `advertise` takes the repository's state fingerprint, which walks `<repo>/.prikk`. While a **writer** creates and removes files and directories in that
/// store in a tight loop, 300 advertisements through the router are **all answered**: none is refused because a file was listed and gone by the time it
/// was looked at (before IS-75 the walk failed with `NotFound` and the answer was a 503).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn advertisements_are_all_answered_while_a_writer_creates_and_removes_files_in_the_store() {
    if skip() {
        return;
    }
    let fx = fixture("fingerprint-writer", Opts::default());
    let store = fx.open_path.join(".prikk");
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writer = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            let mut i: u64 = 0;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                let file = store.join(format!("churn-{}", i % 8));
                let dir = store.join(format!("churn-d-{}", i % 3));
                let _ = std::fs::write(&file, b"x");
                let _ = std::fs::create_dir_all(dir.join("inner"));
                let _ = std::fs::write(dir.join("inner").join("f"), b"y");
                let _ = std::fs::remove_file(&file);
                let _ = std::fs::remove_dir_all(&dir);
                i += 1;
            }
            i
        })
    };
    let asked = 300;
    let mut refused = Vec::new();
    for _ in 0..asked {
        let r = call(&fx.router, ADVERTISE, &[]).await;
        if r.status != StatusCode::OK {
            refused.push(r.status);
        }
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let rounds = writer.join().unwrap();
    eprintln!(
        "the writer made {rounds} rounds; {} of {asked} advertisements were refused",
        refused.len()
    );
    assert!(rounds > 50, "the writer really ran ({rounds} rounds)");
    assert!(
        refused.is_empty(),
        "{} of {asked} advertisements were refused: {:?}",
        refused.len(),
        &refused[..refused.len().min(5)]
    );
}

// ================================================================================================ RFC 016 handoff 4b F2: the grant, read again under the lease

/// RFC 016 Amendment 1 R-3: **no act begins after a revocation is committed.** A reader of the private `app` is held by the stand-in right after the
/// export took its lease (so the request is certainly past the door), and their grant is revoked there, through the real store. The export is
/// refused **with the answer the door gives a revoked reader** (the one `404`), **no object is made** (nothing in the spool, nothing counted as
/// exported) and no byte is sent. The control is the same request with the grant kept: the archive is made and served as always.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_export_whose_grant_is_revoked_while_it_waits_for_the_lease_makes_nothing_and_is_refused_as_at_the_door()
 {
    if skip() {
        return;
    }
    let fx = fixture("revoked-under-lease", Opts::default());
    const APP_ARCHIVE: &str = "/api/v1/repos/alice/app/transport/fetch?kind=archive";
    let bob = [("authorization", "Bearer tok-bob")];
    let app = RepoId::new("r-app");
    let record = fx.store.get(&app).unwrap().unwrap();
    let grant = || Subject::User(UserId::new("bob"));

    // The door's answer to a reader whose grant was revoked **before** the request (unchanged).
    fx.stores
        .membership_setup()
        .revoke_repo_role(grant(), app.clone())
        .unwrap();
    let at_the_door = call(&fx.router, APP_ARCHIVE, &bob).await;
    assert_eq!(at_the_door.status, StatusCode::NOT_FOUND);
    let at_the_door = (at_the_door.status, at_the_door.code());
    fx.stores
        .membership_setup()
        .grant_repo_role(grant(), app.clone(), Role::Read)
        .unwrap();
    assert!(
        fx.export
            .peek(&record, Kind::Archive, None)
            .unwrap()
            .is_none()
    );

    // The revocation, committed while the request is held under the lease.
    fx.gate.arm("archive export");
    let request = call(&fx.router, APP_ARCHIVE, &bob);
    let revoke = async {
        wait_until::wait_until(Duration::from_secs(60), "the lease was granted", || {
            fx.gate.reached()
        })
        .await;
        fx.stores
            .membership_setup()
            .revoke_repo_role(grant(), app.clone())
            .unwrap();
        fx.gate.release();
    };
    let (refused, ()) = tokio::join!(request, revoke);
    assert_eq!(
        refused.status,
        at_the_door.0,
        "the answer the door gives a revoked reader ({} bytes were served)",
        refused.body.len()
    );
    assert_eq!(
        refused.code(),
        at_the_door.1,
        "the answer the door gives a revoked reader"
    );
    assert!(
        refused.body.len() < 400,
        "no byte of an artifact was sent: {} bytes",
        refused.body.len()
    );
    assert!(
        fx.export
            .peek(&record, Kind::Archive, None)
            .unwrap()
            .is_none(),
        "no object was made"
    );

    // The control: the grant kept, the request held under the lease and let go: the archive is made and served.
    fx.stores
        .membership_setup()
        .grant_repo_role(grant(), app.clone(), Role::Read)
        .unwrap();
    fx.gate.arm("archive export");
    let request = call(&fx.router, APP_ARCHIVE, &bob);
    let hold = async {
        wait_until::wait_until(Duration::from_secs(60), "the lease was granted", || {
            fx.gate.reached()
        })
        .await;
        fx.gate.release();
    };
    let (served, ()) = tokio::join!(request, hold);
    assert_eq!(served.status, StatusCode::OK);
    assert!(served.body.len() > 400, "the archive is served");
    assert!(
        fx.export
            .peek(&record, Kind::Archive, None)
            .unwrap()
            .is_some()
    );
}
