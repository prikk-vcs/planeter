//! RFC 004 part 4: recovery. A repository that `propose` flagged `needs_recovery` becomes writable again by a written
//! procedure, run by itself only when **every witness agrees** and otherwise by an administrator; each step is
//! recorded. These tests use real prikk (they self-skip without it) and stale locks written exactly as prikk writes
//! them; the real-binary kill tests are in `crates/planeter/tests/propose_kill.rs`.

#[path = "../../planeter-transport/tests/support/lease_gate.rs"]
mod lease_gate;
#[path = "../../planeter-prikk/tests/common/sandbox_gate.rs"]
mod sandbox_gate;
#[path = "common/wait_until.rs"]
mod wait_until;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use tower::ServiceExt;

use planeter_auth::{Authenticator, InsecureStubHasher, TokenHasher, TokenRecord};
use planeter_core::{
    HostingService, LeaseClass, LeaseManager, NullAuditSink, ReadService, RepoScope, Scope,
    ScopeAccess, new_boot_id,
};
use planeter_prikk::PrikkRepo;
use planeter_store::{
    ChangeStore, HolderRecord, IntentState, LeaseRecordStore, MembershipStore, Owner,
    ProposalPolicy, RecoveryStore, RepoId, RepositoryRecord, RepositoryStore, RevisionStore, Role,
    Subject, UserId, Visibility,
};
use planeter_store_sqlite::Stores;
use planeter_transport::{
    ExportConfig, ExportService, Metrics, ProcessInfo, ProcessTable, RecoveryConfig,
    RecoveryOutcome, RecoveryService, Spool,
};
use planeter_web::{AppState, ContentOrigin, RateLimiter, TransportRuntime, router};

fn now() -> u64 {
    1_000_000
}

fn runs(tool: &str) -> bool {
    Command::new(tool)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn skip() -> bool {
    if !runs("prikk") {
        eprintln!("skipping: needs prikk on PATH");
        return true;
    }
    false
}

/// The tests that go through the real bubblewrap sandbox (the default one): skipped, saying so, where prikk or a working bubblewrap is missing.
fn skip_sandboxed() -> bool {
    if skip() {
        return true;
    }
    !sandbox_gate::sandbox_works()
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("recovery-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn prikk(dir: &Path, keys: &Path, args: &[&str]) {
    let out = Command::new("prikk")
        .args(args)
        .current_dir(dir)
        .env("HOME", keys)
        .env("XDG_CONFIG_HOME", keys)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "prikk {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A sealed repository (it `verify`s and `doctor`s clean).
fn sealed_repo(base: &Path, name: &str) -> PathBuf {
    let repo = base.join(name);
    let keys = base.join(format!("{name}-keys"));
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&keys).unwrap();
    prikk(&repo, &keys, &["setup"]);
    std::fs::write(repo.join("README.md"), b"# recovery\n").unwrap();
    prikk(&repo, &keys, &["commit", "--from-worktree", "-m", "init"]);
    prikk(&repo, &keys, &["seal", "--allow-no-audit"]);
    repo
}

/// The two locks a killed `sync accept` leaves, written as prikk writes them, recorded for a process that is gone.
fn stale_locks(repo: &Path) {
    let pid = 4_000_000; // far above any pid_max here
    for (rel, kind) in [
        (".prikk/active/default/active.lock", "active"),
        (".prikk/containers/objects.lock", "container:object-store"),
    ] {
        let path = repo.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            path,
            format!("pid={pid}\nkind={kind}\nnote=PR-007 lock has no stale-lock stealing yet\n"),
        )
        .unwrap();
    }
}

fn locks_listed(repo: &Path) -> usize {
    planeter_prikk::CliPrikkRepo::new(repo)
        .unlock_list()
        .unwrap()
        .len()
}

const FLAG: &str = "a write did not finish (accept_failed)";

// ------------------------------------------------------------------------------------------------ the fixture

#[derive(Default)]
struct Opts {
    binary: Option<PathBuf>,
    processes: Option<Arc<dyn ProcessTable>>,
    /// A file that gets a line `BEGIN <step>` whenever the recovery store is told a step of that name begins (the
    /// stand-in prikk writes its own lines to the same file: the order of the two shows a step is written first).
    step_log: Option<PathBuf>,
}

/// A recovery store that notes, in a shared file, when a `repair` step is written.
struct LoggingStore {
    inner: Arc<dyn planeter_store::RecoveryStore>,
    log: PathBuf,
}

impl RecoveryStore for LoggingStore {
    fn begin(
        &self,
        id: &str,
        repo: &RepoId,
        actor: &str,
        now: u64,
    ) -> planeter_store::store::Result<()> {
        self.inner.begin(id, repo, actor, now)
    }
    fn begin_step(
        &self,
        id: &str,
        seq: u32,
        name: &str,
        now: u64,
    ) -> planeter_store::store::Result<()> {
        if name == "repair" {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.log)
                .unwrap();
            writeln!(f, "BEGIN repair").unwrap();
        }
        self.inner.begin_step(id, seq, name, now)
    }
    fn end_step(
        &self,
        id: &str,
        seq: u32,
        outcome: &str,
        detail: &str,
        now: u64,
    ) -> planeter_store::store::Result<()> {
        self.inner.end_step(id, seq, outcome, detail, now)
    }
    fn end(&self, id: &str, outcome: &str, now: u64) -> planeter_store::store::Result<()> {
        self.inner.end(id, outcome, now)
    }
    fn get(
        &self,
        id: &str,
    ) -> planeter_store::store::Result<Option<planeter_store::RecoveryRecord>> {
        self.inner.get(id)
    }
    fn recent(
        &self,
        repo: &RepoId,
        limit: usize,
    ) -> planeter_store::store::Result<Vec<planeter_store::RecoveryRecord>> {
        self.inner.recent(repo, limit)
    }
}

struct W {
    router: Router,
    base: PathBuf,
    repo_path: PathBuf,
    record: RepositoryRecord,
    svc: Arc<RecoveryService>,
    changes: Arc<dyn planeter_store::ChangeStore>,
    recoveries: Arc<dyn planeter_store::RecoveryStore>,
    leases: Arc<LeaseManager>,
    records: Arc<dyn planeter_store::LeaseRecordStore>,
    export: Arc<ExportService>,
    store: Arc<dyn planeter_store::RepositoryStore>,
    /// The grants of the world, to revoke one through the real store (RFC 016 Amendment 1 R-3).
    stores: Stores,
    /// The stand-in that holds a lease at the moment the test chooses.
    gate: Arc<lease_gate::LeaseGate>,
}

fn repo_id() -> RepoId {
    RepoId::new("r-forge")
}

fn world(name: &str, o: Opts) -> W {
    let stores = Stores::open_in_memory().unwrap();
    let base = scratch(name);
    let repo_path = sealed_repo(&base, "forge");
    let private_path = base.join("private");
    let st = Command::new("cp")
        .arg("-a")
        .arg(&repo_path)
        .arg(&private_path)
        .status()
        .unwrap();
    assert!(st.success());
    let store = stores.repositories.clone();
    let mut record = None;
    for (id, rname, vis, path) in [
        ("r-forge", "forge", Visibility::Public, &repo_path),
        ("r-private", "private", Visibility::Private, &private_path),
    ] {
        let r = RepositoryRecord {
            repo_id: RepoId::new(id),
            owner: Owner::User("alice".into()),
            name: rname.into(),
            visibility: vis,
            created_at: 0,
            prikk_format_version: None,
            proposals: ProposalPolicy::default(),
            path: path.clone(),
        };
        if id == "r-forge" {
            record = Some(r.clone());
        }
        store.create(r).unwrap();
    }
    let mut hosting =
        HostingService::new(base.join("root"), store.clone() as Arc<dyn RepositoryStore>)
            .with_sandbox(planeter_prikk::Sandbox::Unconfined);
    if let Some(b) = &o.binary {
        hosting = hosting.with_binary(b);
    }
    let hosting = Arc::new(hosting);
    let membership = stores.memberships.clone();
    stores
        .membership_setup()
        .grant_repo_role(Subject::User(UserId::new("bob")), repo_id(), Role::Read)
        .unwrap();
    stores
        .membership_setup()
        .grant_repo_role(Subject::User(UserId::new("dave")), repo_id(), Role::Write)
        .unwrap();
    // erin administers the forge by a grant a test can revoke.
    stores
        .membership_setup()
        .grant_repo_role(Subject::User(UserId::new("erin")), repo_id(), Role::Admin)
        .unwrap();
    let read = Arc::new(ReadService::new(
        hosting.clone(),
        membership.clone() as Arc<dyn MembershipStore>,
        Arc::new(NullAuditSink),
    ));
    let creds = stores.credentials.clone();
    let hasher = Arc::new(InsecureStubHasher);
    for (tok, user, access) in [
        ("tok-alice", "alice", ScopeAccess::Full),
        ("tok-bob", "bob", ScopeAccess::Write),
        ("tok-carol", "carol", ScopeAccess::Write),
        ("tok-dave", "dave", ScopeAccess::Write),
        ("tok-erin", "erin", ScopeAccess::Full),
    ] {
        stores
            .credential_setup()
            .add_token(TokenRecord {
                id: String::new(),
                name: String::new(),
                created_at: None,
                last_used_at: None,
                hash: TokenHasher::hash(&*hasher, tok),
                user: UserId::new(user),
                scope: Scope {
                    access,
                    repos: RepoScope::All,
                    expires_at: None,
                },
            })
            .unwrap();
    }
    let auth = Arc::new(Authenticator::new(
        stores.accounts.clone(),
        creds,
        hasher.clone(),
        hasher,
    ));
    let records = stores.leases.clone();
    let gate = lease_gate::LeaseGate::new(records.clone() as Arc<dyn LeaseRecordStore>);
    let leases = Arc::new(LeaseManager::new(
        gate.clone(),
        new_boot_id(),
        now,
        Duration::from_secs(1),
    ));
    let metrics = Arc::new(Metrics::new());
    let export = Arc::new(ExportService::new(
        hosting.clone(),
        Spool::open(base.join("spool"), 64 << 20).unwrap(),
        leases.clone(),
        stores.revisions.clone() as Arc<dyn RevisionStore>,
        ExportConfig::default(),
        metrics.clone(),
    ));
    let changes = stores.changes.clone();
    let recoveries = stores.recoveries.clone();
    let mut svc = RecoveryService::new(
        hosting.clone(),
        leases.clone(),
        changes.clone() as Arc<dyn ChangeStore>,
        match &o.step_log {
            Some(log) => Arc::new(LoggingStore {
                inner: recoveries.clone(),
                log: log.clone(),
            }) as Arc<dyn RecoveryStore>,
            None => recoveries.clone() as Arc<dyn RecoveryStore>,
        },
        export.clone(),
        RecoveryConfig {
            lease_wait: Duration::from_secs(20),
            ..RecoveryConfig::default()
        },
        metrics,
    )
    .with_clock(now);
    if let Some(p) = o.processes {
        svc = svc.with_process_table(p);
    }
    let svc = Arc::new(svc);
    let router = router(AppState {
        read,
        gate: Arc::new(planeter_web::PrikkGate::default()),
        auth_gate: Arc::new(planeter_web::BlockingGate::auth_default()),
        auth,
        content_origin: ContentOrigin::new("https://raw.planeter.example"),
        sessions: stores.sessions.clone(),
        now_unix: now,
        login_throttle: Arc::new(planeter_auth::LoginThrottle::default()),
        ip_throttle: Arc::new(planeter_auth::LoginThrottle::new(20, 15 * 60)),
        trusted_proxies: Arc::new(planeter_web::TrustedProxies::default()),
        oidc: None,
        transport: Some(Arc::new(TransportRuntime {
            export: export.clone(),
            propose: None,
            recovery: Some(svc.clone()),
            proposals: None,
            reviews: None,
            changes: None,
            deliveries: None,
            ip_limit: RateLimiter::new(10_000, Duration::from_secs(60)),
            principal_limit: RateLimiter::new(10_000, Duration::from_secs(60)),
        })),
        creation: None,
    });
    W {
        router,
        base,
        repo_path,
        record: record.unwrap(),
        svc,
        changes,
        recoveries,
        leases,
        records,
        export,
        store,
        stores,
        gate,
    }
}

impl W {
    /// The state of a repository whose accept was killed: flagged by one of our causes, the stale locks, a dead
    /// write-lease record, an open intent.
    fn killed_accept(&self) {
        self.changes
            .set_needs_recovery(&repo_id(), FLAG, now())
            .unwrap();
        stale_locks(&self.repo_path);
        self.records
            .record(&HolderRecord {
                repo_id: repo_id(),
                class: "W".into(),
                operation: "sync accept".into(),
                holder_id: "old-boot-1".into(),
                boot_id: "old-boot".into(),
                since_unix: 1,
            })
            .unwrap();
        self.changes
            .open_or_resume_intent("i1", &repo_id(), "sha256:aa", 100, &[], "alice", 5)
            .unwrap();
    }

    fn flagged(&self) -> bool {
        self.changes.repo_flags(&repo_id()).unwrap().needs_recovery
    }

    fn fingerprint(&self) -> String {
        self.export.state(&self.record).unwrap()
    }

    fn steps_of_last(&self) -> Vec<(String, Option<String>)> {
        let r = self.recoveries.recent(&repo_id(), 1).unwrap();
        r[0].steps
            .iter()
            .map(|s| (s.name.clone(), s.outcome.clone()))
            .collect()
    }

    /// The steps of one run's record. (The clock of these tests stands still, so with two runs "the last" is not
    /// told apart by its time.)
    fn steps_of(&self, run: &planeter_transport::RecoveryResult) -> Vec<(String, Option<String>)> {
        let id = run.recovery_id.as_deref().expect("the run has a record");
        self.recoveries
            .get(id)
            .unwrap()
            .expect("the record")
            .steps
            .iter()
            .map(|s| (s.name.clone(), s.outcome.clone()))
            .collect()
    }
}

// ------------------------------------------------------------------------------------------------ a stand-in prikk

/// A stand-in that passes everything to the real prikk except what its control file says, so a witness can be made to
/// disagree: unreadable `unlock`, a `doctor` that reports a warning naming a repair (until that repair has been run),
/// a `doctor` error that names no repair, a `verify` that fails.
/// Output captured from the real prikk 0.54.1 on a repository whose received ref was removed (`received remove`): two objects
/// that nothing reaches. (Copied from `planeter-prikk/tests/fixtures`.)
fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn standin(base: &Path) -> (PathBuf, PathBuf) {
    let real = String::from_utf8(
        Command::new("sh")
            .args(["-c", "command -v prikk"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap()
    .trim()
    .to_owned();
    let ctrl = base.join("standin.mode");
    let repaired = base.join("standin.repaired");
    std::fs::write(&ctrl, "pass").unwrap();
    let script = base.join("prikk-standin");
    std::fs::write(
        &script,
        format!(
            r#"#!/bin/sh
REAL={real}
MODE="$(cat {ctrl})"
if [ "$1" = unlock ] && [ -z "$2" ] && [ "$MODE" = unlock-garbage ]; then echo "this is not what unlock prints"; exit 0; fi
if [ "$1" = unlock ] && [ -z "$2" ] && [ "$MODE" = unlock-flood ]; then head -c 40000000 /dev/zero | tr '\0' ' '; exit 0; fi
if [ "$1" = doctor ] && [ -z "$2" ] && [ "$MODE" = doctor-flood ]; then head -c 40000000 /dev/zero | tr '\0' ' '; exit 0; fi
if [ "$1" = verify ] && [ "$MODE" = verify-flood ]; then head -c 40000000 /dev/zero | tr '\0' ' '; exit 0; fi
if [ "$1" = doctor ] && [ -n "$2" ] && [ "${{2#--}}" != "$2" ]; then
  echo "REPAIR $2" >> {log}
  if [ "$2" = --repair-wal-tail ]; then touch {repaired}; fi
  echo "repair run id: fake-run-1"; exit 0
fi
if [ "$1" = doctor ] && [ -z "$2" ]; then
  case "$MODE" in
    doctor-warn)
      if [ ! -f {repaired} ]; then
        printf 'doctor repository: %s/.prikk\nwarning [PRIKK-DOCTOR-WAL-TAIL]: trailing partial WAL bytes: 12\n  recommendation: run `prikk doctor --repair-wal-tail`\nissue summary: errors=0, warnings=1, info=0\n' "$PWD"; exit 0
      fi ;;
    doctor-warn-stuck)
      printf 'doctor repository: %s/.prikk\nwarning [PRIKK-DOCTOR-WAL-TAIL]: trailing partial WAL bytes: 12\n  recommendation: run `prikk doctor --repair-wal-tail`\nissue summary: errors=0, warnings=1, info=0\n' "$PWD"; exit 0 ;;
    doctor-forbidden)
      printf 'doctor repository: %s/.prikk\nerror [PRIKK-DOCTOR-LOST]: an acknowledged commit is gone\n  recommendation: run `prikk doctor --discard-damaged-commits --plan-only` first\nissue summary: errors=1, warnings=0, info=0\n' "$PWD"; exit 1 ;;
    doctor-mixed)
      printf 'doctor repository: %s/.prikk\nwarning [PRIKK-DOCTOR-WAL-TAIL]: trailing partial WAL bytes: 12\n  recommendation: run `prikk doctor --repair-wal-tail`\nerror [PRIKK-DOCTOR-DAMAGE]: an object container is damaged\n  recommendation: restore from a backup\nissue summary: errors=1, warnings=1, info=0\n' "$PWD"; exit 1 ;;
    doctor-both)
      printf 'doctor repository: %s/.prikk\nerror [PRIKK-DOCTOR-INDEX]: the pointer index disagrees\n  recommendation: `--repair-index`, or else `--rebuild-pointer-index`\nissue summary: errors=1, warnings=0, info=0\n' "$PWD"; exit 1 ;;
    doctor-error)
      printf 'doctor repository: %s/.prikk\nerror [PRIKK-DOCTOR-DAMAGE]: an object container is damaged\n  recommendation: restore from a backup\nissue summary: errors=1, warnings=0, info=0\n' "$PWD"; exit 1 ;;
    doctor-unreached-wal)
      if [ ! -f {repaired} ]; then
        printf 'doctor repository: %s/.prikk\nwarning [PRIKK-DOCTOR-UNREACHED-OBJECT]: block aa is reached by nothing in this repository\n  recommendation: the bytes stay; no command removes them yet\nwarning [PRIKK-DOCTOR-WAL-TAIL]: trailing partial WAL bytes: 12\n  recommendation: run `prikk doctor --repair-wal-tail`\nissue summary: errors=0, warnings=2, info=0\n' "$PWD"; exit 0
      else
        printf 'doctor repository: %s/.prikk\nwarning [PRIKK-DOCTOR-UNREACHED-OBJECT]: block aa is reached by nothing in this repository\n  recommendation: the bytes stay; no command removes them yet\nissue summary: errors=0, warnings=1, info=0\n' "$PWD"; exit 0
      fi ;;
    doctor-unreached-unknown)
      printf 'doctor repository: %s/.prikk\nwarning [PRIKK-DOCTOR-UNREACHED-OBJECT]: block aa is reached by nothing in this repository\n  recommendation: the bytes stay; no command removes them yet\nwarning [PRIKK-DOCTOR-SOMETHING-NEW]: a thing planeter has never seen\n  recommendation: ask someone\nissue summary: errors=0, warnings=2, info=0\n' "$PWD"; exit 0 ;;
    doctor-unknown-warning)
      printf 'doctor repository: %s/.prikk\nwarning [PRIKK-DOCTOR-SOMETHING-NEW]: a thing planeter has never seen\n  recommendation: the bytes stay; no command removes them yet\nissue summary: errors=0, warnings=1, info=0\n' "$PWD"; exit 0 ;;
    doctor-unreached-as-error)
      printf 'doctor repository: %s/.prikk\nerror [PRIKK-DOCTOR-UNREACHED-OBJECT]: block aa is reached by nothing in this repository\n  recommendation: the bytes stay; no command removes them yet\nissue summary: errors=1, warnings=0, info=0\n' "$PWD"; exit 1 ;;
    doctor-unreached-names-a-repair)
      printf 'doctor repository: %s/.prikk\nwarning [PRIKK-DOCTOR-UNREACHED-OBJECT]: block aa is reached by nothing in this repository\n  recommendation: run `prikk doctor --repair-index`\nissue summary: errors=0, warnings=1, info=0\n' "$PWD"; exit 0 ;;
  esac
fi
if [ "$1" = verify ] && [ "$MODE" = verify-fails ]; then echo "verify went wrong" >&2; exit 1; fi
if [ "$1" = verify ] && [ "$MODE" = verify-unreached ]; then cat {verify_unreached}; exit 0; fi
if [ "$1" = doctor ] && [ -z "$2" ] && [ "$MODE" = doctor-unreached ]; then cat {doctor_unreached}; exit 0; fi
exec "$REAL" "$@"
"#,
            ctrl = ctrl.display(),
            repaired = repaired.display(),
            log = base.join("standin.log").display(),
            verify_unreached = fixture("verify-0.54.1-unreached.json").display(),
            doctor_unreached = fixture("doctor-0.54.1-unreached.txt").display()
        ),
    )
    .unwrap();
    let st = Command::new("chmod")
        .arg("+x")
        .arg(&script)
        .status()
        .unwrap();
    assert!(st.success());
    (script, ctrl)
}

fn standin_world(name: &str) -> (W, PathBuf) {
    let base =
        std::env::temp_dir().join(format!("planeter-recovery-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let (script, ctrl) = standin(&base);
    (
        world(
            name,
            Opts {
                binary: Some(script),
                step_log: Some(base.join("standin.log")),
                ..Opts::default()
            },
        ),
        ctrl,
    )
}

/// What the stand-in and the recovery store wrote, in order (`BEGIN repair`, `REPAIR --repair-wal-tail`, …).
fn standin_log(ctrl: &Path) -> Vec<String> {
    std::fs::read_to_string(ctrl.with_file_name("standin.log"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

// ------------------------------------------------------------------------------------------------ a plan is one look

/// A plan is one look, and the process table of these tests is the real one: a `prikk` of another test that is only just
/// ending can be in it. So a plan that is expected to be clean is asked again, every 250 ms for at most 5 s, **only while
/// processes are all that stand in the way**. `true`: nothing stands in the way. `false`: the wait is done, ask again.
/// Anything else in the way, or a plan not clean at the end, panics with the whole plan.
fn clean_or_ask_again(blockers: &[&str], since: Instant, whole: &dyn std::fmt::Debug) -> bool {
    if blockers.is_empty() {
        return true;
    }
    let only_processes = blockers
        .iter()
        .all(|b| matches!(*b, "foreign_process" | "processes_uninspected"));
    assert!(
        only_processes && since.elapsed() + Duration::from_millis(250) <= Duration::from_secs(5),
        "the plan is not clean: {whole:?}"
    );
    std::thread::sleep(Duration::from_millis(250));
    false
}

/// The read-only plan of a repository that nothing should stand in the way of (see [`clean_or_ask_again`]).
fn clean_plan(
    svc: &RecoveryService,
    record: &RepositoryRecord,
) -> planeter_transport::RecoveryPlan {
    let since = Instant::now();
    loop {
        let plan = svc.plan(record).unwrap();
        if clean_or_ask_again(&codes(&plan), since, &plan) {
            return plan;
        }
    }
}

// ------------------------------------------------------------------------------------------------ the happy path

#[test]
fn a_killed_accept_is_recovered_by_itself_when_every_witness_agrees_and_every_step_is_recorded() {
    if skip_sandboxed() {
        return;
    }
    let w = world("auto", Opts::default());
    w.killed_accept();
    let fp = w.fingerprint();
    assert_eq!(
        locks_listed(&w.repo_path),
        2,
        "the killed accept left its locks"
    );

    // The plan, read-only, says it may run unattended.
    let plan = clean_plan(&w.svc, &w.record);
    assert!(
        plan.flagged && plan.blockers.is_empty() && plan.may_run_unattended,
        "{plan:?}"
    );
    assert_eq!(plan.cause.code(), "accept_failed");
    assert_eq!(plan.locks.len(), 2);
    assert!(plan.locks.iter().all(|l| l.expected));
    assert_eq!(plan.holders.len(), 1);
    assert!(
        plan.holders[0].dead,
        "a record of another boot is a dead holder"
    );
    assert_eq!(plan.intents.len(), 1);
    assert!(
        plan.commands
            .iter()
            .any(|c| c.contains("prikk unlock --lock") && c.contains("--force"))
    );
    assert_eq!(locks_listed(&w.repo_path), 2, "planning changed nothing");
    assert!(
        w.recoveries.recent(&repo_id(), 5).unwrap().is_empty(),
        "and wrote no record"
    );

    let r = w.svc.auto(&w.record).expect("it ran by itself");
    assert_eq!(r.outcome, RecoveryOutcome::Recovered, "{r:?}");
    assert!(!w.flagged());
    assert_eq!(locks_listed(&w.repo_path), 0, "the stale locks are cleared");
    assert!(
        w.records.list().unwrap().is_empty(),
        "the dead lease record is removed"
    );
    assert_ne!(fp, w.fingerprint(), "the state fingerprint moved");
    assert_eq!(
        w.changes.open_intents(&repo_id()).unwrap().len(),
        1,
        "an unattended run never abandons an intent"
    );
    assert!(
        planeter_prikk::CliPrikkRepo::new(&w.repo_path)
            .verify()
            .unwrap()
            .verdict
            .ok
    );

    // The record: every step, in order, with the evidence.
    let steps = w.steps_of_last();
    let names: Vec<&str> = steps.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "witnesses",
            "lease",
            "witnesses-under-lease",
            "doctor",
            "unlock-list",
            "unlock-force",
            "unlock-force",
            "unlock-list",
            "verify",
            "clear-lease-records",
            "clear-flag",
        ]
    );
    assert!(
        steps.iter().all(|(_, o)| o.as_deref() == Some("ok")),
        "{steps:?}"
    );
    let rec = &w.recoveries.recent(&repo_id(), 1).unwrap()[0];
    assert_eq!(
        (rec.actor.as_str(), rec.outcome.as_deref()),
        ("automatic", Some("recovered"))
    );
    let force = rec.steps.iter().find(|s| s.name == "unlock-force").unwrap();
    assert!(force.detail.contains("--force"), "{}", force.detail);
    assert!(
        force.detail.contains("was not used"),
        "prikk's liveness line is recorded as not used: {}",
        force.detail
    );
    assert!(
        rec.steps[0].detail.contains("cause: accept_failed"),
        "{}",
        rec.steps[0].detail
    );
    assert!(
        rec.steps[5].detail.contains("active.lock") || rec.steps[5].detail.contains("objects.lock")
    );
}

#[test]
fn a_healthy_flagged_repository_is_only_cleared_after_a_fresh_verify_and_a_second_run_does_nothing()
{
    if skip() {
        return;
    }
    let w = world("healthy", Opts::default());
    w.changes
        .set_needs_recovery(&repo_id(), FLAG, now())
        .unwrap();
    let r = w.svc.recover(&w.record, "alice", &[], &|| Ok(())).unwrap();
    assert_eq!(r.outcome, RecoveryOutcome::Recovered);
    let names: Vec<String> = w.steps_of_last().into_iter().map(|(n, _)| n).collect();
    assert!(
        names.contains(&"verify".to_owned()) && !names.contains(&"unlock-force".to_owned()),
        "{names:?}"
    );
    assert!(!w.flagged());
    // Not flagged any more: nothing to do (and nothing is touched).
    let again = w.svc.recover(&w.record, "alice", &[], &|| Ok(())).unwrap();
    assert_eq!(again.outcome, RecoveryOutcome::NothingToDo);
    // `auto` leaves a healthy repository alone altogether.
    assert!(w.svc.auto(&w.record).is_none());
}

#[test]
fn a_verify_that_fails_leaves_the_flag_set_and_says_so_in_the_record() {
    if skip_sandboxed() {
        return;
    }
    let (w, ctrl) = standin_world("verify-fails");
    w.killed_accept();
    std::fs::write(&ctrl, "verify-fails").unwrap();
    let r = w.svc.auto(&w.record).expect("it ran");
    assert_eq!(r.outcome, RecoveryOutcome::Stopped);
    assert!(w.flagged(), "no flag is cleared without a fresh verify");
    assert!(
        w.records.list().unwrap().len() == 1,
        "and the dead lease record stays"
    );
    let steps = w.steps_of_last();
    assert_eq!(
        steps.last().unwrap(),
        &("verify".to_owned(), Some("stopped".to_owned())),
        "{steps:?}"
    );
    // The locks WERE cleared before verify (recorded), which is what the plan then shows.
    assert_eq!(locks_listed(&w.repo_path), 0);
    assert!(r.stopped.unwrap().contains("verify"));
    // Verify passes again: a second run clears the flag.
    std::fs::write(&ctrl, "pass").unwrap();
    assert_eq!(
        w.svc
            .recover(&w.record, "alice", &[], &|| Ok(()))
            .unwrap()
            .outcome,
        RecoveryOutcome::Recovered
    );
    assert!(!w.flagged());
}

// ------------------------------------------------------------------------------------------------ the witnesses

/// A foreign process: one that is not a descendant of this process, with a `prikk` command line naming the repo.
/// It is made by a shell that starts it and exits, so the system adopts it.
fn spawn_foreign_prikk(base: &Path, repo: &Path) -> u32 {
    let script = base.join("prikk");
    std::fs::write(&script, "#!/bin/sh\nsleep 60\n").unwrap();
    let st = Command::new("chmod")
        .arg("+x")
        .arg(&script)
        .status()
        .unwrap();
    assert!(st.success());
    let pidfile = base.join("foreign.pid");
    let st = Command::new("sh")
        .arg("-c")
        .arg(format!(
            "setsid sh {} {} >/dev/null 2>&1 & echo $! > {}",
            script.display(),
            repo.display(),
            pidfile.display()
        ))
        .status()
        .unwrap();
    assert!(st.success());
    std::thread::sleep(Duration::from_millis(300));
    std::fs::read_to_string(pidfile)
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

fn kill(pid: u32) {
    let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
}

#[test]
fn a_live_foreign_process_leaves_the_flag_set_changes_nothing_and_names_the_commands() {
    if skip_sandboxed() {
        return;
    }
    let w = world("foreign", Opts::default());
    w.killed_accept();
    let pid = spawn_foreign_prikk(&w.base, &w.repo_path);
    let plan = w.svc.plan(&w.record).unwrap();
    let codes: Vec<&str> = plan.blockers.iter().map(|b| b.code).collect();
    assert_eq!(codes, vec!["foreign_process"], "{plan:?}");
    assert!(
        plan.processes.iter().any(|p| p.pid == pid),
        "{:?}",
        plan.processes
    );
    assert!(!plan.may_run_unattended);
    assert!(
        plan.commands.iter().any(|c| c.starts_with("ps ")),
        "the commands start with how to look"
    );
    // Neither the unattended run nor an administrator's goes on.
    let fp = w.fingerprint();
    assert!(w.svc.auto(&w.record).is_none());
    let r = w.svc.recover(&w.record, "alice", &[], &|| Ok(())).unwrap();
    assert_eq!(r.outcome, RecoveryOutcome::Stopped);
    assert!(r.stopped.unwrap().contains("foreign_process"));
    assert!(w.flagged());
    assert_eq!(locks_listed(&w.repo_path), 2, "no lock was touched");
    assert_eq!(w.records.list().unwrap().len(), 1);
    assert_eq!(fp, w.fingerprint());
    let steps = w.steps_of_last();
    assert_eq!(
        steps,
        vec![("witnesses".to_owned(), Some("disagree".to_owned()))],
        "it never reached a step that changes anything"
    );
    // The process goes away; the same plan now agrees, and the unattended run recovers.
    kill(pid);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        w.svc.auto(&w.record).unwrap().outcome,
        RecoveryOutcome::Recovered
    );
}

/// A process that is a descendant of this one is ours (a read of the server's own), not a foreign process.
struct OurChild(u32);
impl ProcessTable for OurChild {
    fn processes(&self) -> Vec<ProcessInfo> {
        vec![
            ProcessInfo::new(std::process::id(), 1, vec!["planeter".into()]),
            ProcessInfo::new(
                90_001,
                std::process::id(),
                vec![
                    "bwrap".into(),
                    "--bind".into(),
                    self.0.to_string(),
                    "--".into(),
                    "prikk".into(),
                    "log".into(),
                ],
            ),
        ]
    }
}

#[test]
fn the_servers_own_processes_are_not_foreign_and_a_stranger_command_line_naming_the_repository_is()
{
    if skip() {
        return;
    }
    struct Table(PathBuf, bool);
    impl ProcessTable for Table {
        fn processes(&self) -> Vec<ProcessInfo> {
            let dir = self.0.to_string_lossy().into_owned();
            let me = std::process::id();
            vec![
                // ours: a child of this process
                ProcessInfo::new(
                    91_001,
                    me,
                    vec![
                        "bwrap".into(),
                        "--bind".into(),
                        dir.clone(),
                        dir.clone(),
                        "--".into(),
                        "/x/prikk".into(),
                        "log".into(),
                    ],
                ),
                // ours: a grandchild
                ProcessInfo::new(
                    91_002,
                    91_001,
                    vec!["/x/prikk".into(), "log".into(), dir.clone()],
                ),
                // not a prikk or bwrap command line, though it names the directory
                ProcessInfo::new(
                    91_003,
                    1,
                    vec!["tail".into(), "-f".into(), format!("{dir}/log")],
                ),
                // prikk, but of another repository
                ProcessInfo::new(
                    91_004,
                    1,
                    vec!["prikk".into(), "log".into(), "/somewhere/else".into()],
                ),
                // foreign, when asked for
                ProcessInfo::new(
                    91_005,
                    if self.1 { 1 } else { me },
                    vec![
                        "/usr/bin/prikk".into(),
                        "sync".into(),
                        "accept".into(),
                        "a".into(),
                        dir,
                    ],
                ),
            ]
        }
    }
    let _ = OurChild(0);
    for (foreign, expected) in [(false, 0usize), (true, 1)] {
        let base = scratch("ancestry");
        let _ = base;
        let w = world(&format!("ancestry-{foreign}"), Opts::default());
        // Rebuild the service with this table (the repository path is only known after the world is made).
        let svc = RecoveryService::new(
            Arc::new(
                HostingService::new(
                    w.base.join("root2"),
                    w.store.clone() as Arc<dyn RepositoryStore>,
                )
                .with_sandbox(planeter_prikk::Sandbox::Unconfined),
            ),
            w.leases.clone(),
            w.changes.clone() as Arc<dyn ChangeStore>,
            w.recoveries.clone() as Arc<dyn RecoveryStore>,
            w.export.clone(),
            RecoveryConfig::default(),
            Arc::new(Metrics::new()),
        )
        .with_process_table(Arc::new(Table(w.repo_path.clone(), foreign)));
        let plan = svc.plan(&w.record).unwrap();
        assert_eq!(
            plan.processes.len(),
            expected,
            "foreign={foreign}: {:?}",
            plan.processes
        );
        if foreign {
            assert_eq!(plan.processes[0].pid, 91_005);
        }
    }
}

#[test]
fn a_lock_of_an_unknown_kind_or_outside_the_repository_is_evidence_we_do_not_have() {
    if skip_sandboxed() {
        return;
    }
    let w = world("lockkind", Opts::default());
    w.killed_accept();
    // An extra lock of a kind an accept never leaves.
    let odd = w.repo_path.join(".prikk/active/other/active.lock");
    std::fs::create_dir_all(odd.parent().unwrap()).unwrap();
    std::fs::write(
        &odd,
        "pid=4000000\nkind=something-new\nnote=PR-007 lock has no stale-lock stealing yet\n",
    )
    .unwrap();
    let plan = w.svc.plan(&w.record).unwrap();
    let blockers: Vec<(&str, bool)> = plan
        .blockers
        .iter()
        .map(|b| (b.code, b.overridable))
        .collect();
    assert_eq!(blockers, vec![("unexpected_lock", false)], "{plan:?}");
    assert!(plan.locks.iter().any(|l| !l.expected));
    assert!(plan.blockers[0].detail.contains("something-new"));
    assert!(w.svc.auto(&w.record).is_none());
    let r = w.svc.recover(&w.record, "alice", &[], &|| Ok(())).unwrap();
    assert_eq!(
        r.outcome,
        RecoveryOutcome::Stopped,
        "an administrator's run does not override evidence of danger"
    );
    assert!(w.flagged());
    assert_eq!(
        locks_listed(&w.repo_path),
        3,
        "not one lock was cleared, including the two it would have cleared"
    );
    // Remove the odd lock and the same run recovers.
    std::fs::remove_file(&odd).unwrap();
    assert_eq!(
        w.svc.auto(&w.record).unwrap().outcome,
        RecoveryOutcome::Recovered
    );
}

#[test]
fn an_unreadable_unlock_output_stops_with_prikks_text_kept_and_changes_nothing() {
    if skip_sandboxed() {
        return;
    }
    let (w, ctrl) = standin_world("unreadable");
    w.killed_accept();
    std::fs::write(&ctrl, "unlock-garbage").unwrap();
    let plan = w.svc.plan(&w.record).unwrap();
    assert_eq!(plan.blockers.len(), 1);
    assert_eq!(plan.blockers[0].code, "output_unreadable");
    assert!(
        plan.blockers[0].detail.contains("unlock"),
        "{}",
        plan.blockers[0].detail
    );
    assert!(w.svc.auto(&w.record).is_none());
    let r = w.svc.recover(&w.record, "alice", &[], &|| Ok(())).unwrap();
    assert_eq!(r.outcome, RecoveryOutcome::Stopped);
    assert!(w.flagged());
    assert_eq!(w.records.list().unwrap().len(), 1);
    std::fs::write(&ctrl, "pass").unwrap();
    assert_eq!(locks_listed(&w.repo_path), 2, "no lock was cleared");
}

/// IS-55: a witness whose output was killed at its cap is **unknown**, never "clean": the plan names it, no step is taken, the flag
/// stays set and the dead lease record stays. (`doctor` and `unlock` are over 32 MiB and 1 MiB; `verify` over 32 MiB.)
#[test]
fn a_doctor_unlock_or_verify_that_prints_more_than_its_cap_is_unknown_and_changes_nothing() {
    if skip_sandboxed() {
        return;
    }
    for (mode, blocker) in [
        ("doctor-flood", "output_unreadable"),
        ("unlock-flood", "output_unreadable"),
    ] {
        let (w, ctrl) = standin_world(mode);
        w.killed_accept();
        std::fs::write(&ctrl, mode).unwrap();
        let plan = w.svc.plan(&w.record).unwrap();
        assert!(
            plan.blockers
                .iter()
                .any(|b| b.code == blocker && b.detail.contains("more than")),
            "{mode}: {:?}",
            plan.blockers
        );
        assert!(
            w.svc.auto(&w.record).is_none(),
            "{mode}: nothing unattended"
        );
        let r = w.svc.recover(&w.record, "alice", &[], &|| Ok(())).unwrap();
        assert_eq!(r.outcome, RecoveryOutcome::Stopped, "{mode}");
        assert!(w.flagged(), "{mode}: the flag stays set");
        assert_eq!(
            w.records.list().unwrap().len(),
            1,
            "{mode}: and the dead lease record"
        );
        assert_eq!(locks_listed(&w.repo_path), 2, "{mode}: no lock was cleared");
    }
    // `verify` is the last witness, after the locks were cleared: the run stops there, the flag stays, and the record says so.
    let (w, ctrl) = standin_world("verify-flood");
    w.killed_accept();
    std::fs::write(&ctrl, "verify-flood").unwrap();
    let r = w.svc.auto(&w.record).expect("it ran");
    assert_eq!(r.outcome, RecoveryOutcome::Stopped);
    assert!(w.flagged(), "no flag is cleared without a fresh verify");
    let steps = w.steps_of_last();
    assert_eq!(
        steps.last().unwrap(),
        &("verify".to_owned(), Some("stopped".to_owned())),
        "{steps:?}"
    );
    assert!(r.stopped.unwrap().contains("verify could not be run"));
    // With a verify that answers, a second run recovers.
    std::fs::write(&ctrl, "pass").unwrap();
    assert_eq!(
        w.svc
            .recover(&w.record, "alice", &[], &|| Ok(()))
            .unwrap()
            .outcome,
        RecoveryOutcome::Recovered
    );
}

#[test]
fn a_live_lease_holder_is_not_now_and_a_record_of_this_boot_is_a_live_holder() {
    if skip_sandboxed() {
        return;
    }
    let w = world("holders", Opts::default());
    w.killed_accept();
    // A lease held by this server right now (an accept in flight).
    let held = w
        .leases
        .acquire(
            &repo_id(),
            LeaseClass::Write,
            "sync accept",
            Duration::from_secs(1),
        )
        .unwrap();
    let plan = w.svc.plan(&w.record).unwrap();
    assert!(
        plan.blockers.iter().any(|b| b.code == "lease_held"),
        "{plan:?}"
    );
    let r = w.svc.recover(&w.record, "alice", &[], &|| Ok(())).unwrap();
    assert_eq!(r.outcome, RecoveryOutcome::NotNow, "{r:?}");
    assert!(w.flagged());
    assert_eq!(locks_listed(&w.repo_path), 2);
    drop(held);
    // The restart case: after a restart this boot is new, so the old process's records are dead, and a record whose
    // boot id is this one's is a lease held now — the lease table, not a process id, is the authority.
    w.records
        .record(&HolderRecord {
            repo_id: repo_id(),
            class: "W".into(),
            operation: "sync accept".into(),
            holder_id: "same-boot-1".into(),
            boot_id: w.leases.boot_id().to_owned(),
            since_unix: 2,
        })
        .unwrap();
    let plan = w.svc.plan(&w.record).unwrap();
    assert!(
        plan.holders
            .iter()
            .any(|h| h.holder_id == "same-boot-1" && !h.dead)
    );
    assert!(
        plan.holders
            .iter()
            .any(|h| h.holder_id == "old-boot-1" && h.dead)
    );
    assert!(plan.blockers.iter().any(|b| b.code == "lease_held"));
    w.records.clear("same-boot-1").unwrap();
    assert_eq!(
        w.svc.auto(&w.record).unwrap().outcome,
        RecoveryOutcome::Recovered
    );
}

#[test]
fn a_flag_that_is_not_ours_is_left_to_an_administrator_who_may_go_on() {
    if skip() {
        return;
    }
    let w = world("cause", Opts::default());
    w.killed_accept();
    w.changes
        .set_needs_recovery(&repo_id(), "set by hand", now())
        .unwrap();
    let plan = w.svc.plan(&w.record).unwrap();
    assert_eq!(plan.cause.code(), "other");
    assert_eq!(
        plan.blockers
            .iter()
            .map(|b| (b.code, b.overridable))
            .collect::<Vec<_>>(),
        vec![("cause_not_ours", true)]
    );
    assert!(!plan.may_run_unattended);
    assert!(
        w.svc.auto(&w.record).is_none(),
        "the server does not clear a flag it did not set"
    );
    assert!(w.flagged());
    let r = w.svc.recover(&w.record, "alice", &[], &|| Ok(())).unwrap();
    assert_eq!(r.outcome, RecoveryOutcome::Recovered, "{r:?}");
    assert_eq!(
        w.recoveries.recent(&repo_id(), 1).unwrap()[0].actor,
        "alice"
    );
}

#[test]
fn too_many_open_intents_are_left_to_an_administrator_and_a_run_never_abandons_one_unasked() {
    if skip() {
        return;
    }
    let w = world("intents", Opts::default());
    w.killed_accept();
    for i in 0..12 {
        w.changes
            .open_or_resume_intent(
                &format!("x{i}"),
                &repo_id(),
                &format!("sha256:{i:064}"),
                10,
                &[],
                "alice",
                5,
            )
            .unwrap();
    }
    let plan = w.svc.plan(&w.record).unwrap();
    assert_eq!(
        plan.blockers.iter().map(|b| b.code).collect::<Vec<_>>(),
        vec!["too_many_open_intents"]
    );
    assert!(w.svc.auto(&w.record).is_none());
    let r = w.svc.recover(&w.record, "alice", &[], &|| Ok(())).unwrap();
    assert_eq!(r.outcome, RecoveryOutcome::Recovered);
    assert_eq!(
        w.changes.open_intents(&repo_id()).unwrap().len(),
        13,
        "none was abandoned"
    );
}

/// A warning that names one idempotent repair, `doctor` clean once it was run.
fn warned(name: &str) -> (W, PathBuf) {
    let (w, ctrl) = standin_world(name);
    w.killed_accept();
    std::fs::write(&ctrl, "doctor-warn").unwrap();
    (w, ctrl)
}

#[test]
fn doctor_problems_covered_by_a_named_idempotent_repair_are_overridable_by_an_administrator_only() {
    if skip() {
        return;
    }
    let (w, ctrl) = warned("doctor-plan");
    let plan = w.svc.plan(&w.record).unwrap();
    assert_eq!(
        plan.blockers
            .iter()
            .map(|b| (b.code, b.overridable))
            .collect::<Vec<_>>(),
        vec![("doctor_problems", true)]
    );
    let d = plan.doctor.as_ref().unwrap();
    assert!(!d.clean);
    assert_eq!(d.repairs_allowed, vec!["--repair-wal-tail"]);
    assert_eq!(d.repair_refusal, None);
    assert!(
        !plan.may_run_unattended,
        "overridable is for a person: the plan says it cannot run by itself"
    );
    let _ = ctrl;
}

#[test]
fn an_unattended_run_never_repairs_and_stays_flagged() {
    if skip_sandboxed() {
        return;
    }
    let (w, ctrl) = warned("doctor-unattended");
    assert!(
        w.svc.auto(&w.record).is_none(),
        "the server leaves it to an administrator"
    );
    // Even asked to run as the server's own actor, the run stops before any repair.
    let r = w
        .svc
        .recover(&w.record, "automatic", &[], &|| Ok(()))
        .unwrap();
    assert_eq!(r.outcome, RecoveryOutcome::Stopped);
    assert!(w.flagged());
    assert_eq!(locks_listed(&w.repo_path), 2, "no lock was cleared");
    assert!(
        standin_log(&ctrl).iter().all(|l| !l.starts_with("REPAIR")),
        "{:?}",
        standin_log(&ctrl)
    );
    assert_eq!(
        w.steps_of_last(),
        vec![("witnesses".to_owned(), Some("disagree".to_owned()))]
    );
}

#[test]
fn an_administrators_run_executes_exactly_the_named_repair_writes_its_step_first_and_completes() {
    if skip_sandboxed() {
        return;
    }
    let (w, ctrl) = warned("doctor-admin");
    let r = w.svc.recover(&w.record, "alice", &[], &|| Ok(())).unwrap();
    assert_eq!(r.outcome, RecoveryOutcome::Recovered, "{r:?}");
    assert!(!w.flagged());
    assert_eq!(locks_listed(&w.repo_path), 0);
    // Exactly the named repair, once, and its step was written before it was taken.
    assert_eq!(
        standin_log(&ctrl),
        vec![
            "BEGIN repair".to_owned(),
            "REPAIR --repair-wal-tail".to_owned()
        ],
        "the step is in the store before prikk is called"
    );
    let steps = w.steps_of_last();
    let names: Vec<&str> = steps.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "witnesses",
            "lease",
            "witnesses-under-lease",
            "doctor",
            "unlock-list",
            "repair",
            "doctor",
            "unlock-force",
            "unlock-force",
            "unlock-list",
            "verify",
            "clear-lease-records",
            "clear-flag",
        ]
    );
    // Every step succeeded; the two witness steps say `disagree` because doctor's warning was a disagreement that the
    // administrator's run is allowed to go on despite (it is covered by an allow-listed repair).
    for (name, outcome) in &steps {
        let expected = if name.starts_with("witnesses") {
            "disagree"
        } else {
            "ok"
        };
        assert_eq!(outcome.as_deref(), Some(expected), "{name}: {steps:?}");
    }
    let rec = &w.recoveries.recent(&repo_id(), 1).unwrap()[0];
    assert_eq!(rec.actor, "alice");
    let repair = rec.steps.iter().find(|s| s.name == "repair").unwrap();
    assert!(
        repair.detail.contains("prikk doctor --repair-wal-tail"),
        "{}",
        repair.detail
    );
    assert!(
        repair.detail.contains("repair run id: fake-run-1"),
        "the run id is in the step: {}",
        repair.detail
    );
    let again = rec
        .steps
        .iter()
        .filter(|s| s.name == "doctor")
        .nth(1)
        .unwrap();
    assert!(
        again.detail.contains("clean after the repairs"),
        "{}",
        again.detail
    );
}

#[test]
fn a_doctor_that_is_still_dirty_after_the_repair_stops_with_the_flag_set_and_the_locks_untouched() {
    if skip_sandboxed() {
        return;
    }
    let (w, ctrl) = standin_world("doctor-stuck");
    w.killed_accept();
    std::fs::write(&ctrl, "doctor-warn-stuck").unwrap();
    let r = w.svc.recover(&w.record, "alice", &[], &|| Ok(())).unwrap();
    assert_eq!(r.outcome, RecoveryOutcome::Stopped);
    assert!(r.stopped.unwrap().contains("not clean after the repairs"));
    assert!(w.flagged());
    assert_eq!(
        locks_listed(&w.repo_path),
        2,
        "it stopped before any lock was cleared"
    );
    assert_eq!(
        standin_log(&ctrl)
            .iter()
            .filter(|l| l.starts_with("REPAIR"))
            .count(),
        1,
        "the repair ran once"
    );
    let steps = w.steps_of_last();
    assert_eq!(
        steps.last().unwrap(),
        &("doctor".to_owned(), Some("stopped".to_owned())),
        "{steps:?}"
    );
    assert!(
        !steps
            .iter()
            .any(|(n, _)| n == "unlock-force" || n == "verify" || n == "clear-flag")
    );
}

#[test]
fn a_repair_off_the_allow_list_is_never_run_and_shows_only_as_text() {
    if skip() {
        return;
    }
    let (w, ctrl) = standin_world("doctor-forbidden");
    w.killed_accept();
    std::fs::write(&ctrl, "doctor-forbidden").unwrap();
    let plan = w.svc.plan(&w.record).unwrap();
    let d = plan.doctor.as_ref().unwrap();
    assert_eq!(
        d.repairs_named,
        vec!["--discard-damaged-commits"],
        "it shows, as text"
    );
    assert!(d.repairs_allowed.is_empty());
    assert!(
        d.repair_refusal
            .as_deref()
            .unwrap()
            .contains("--discard-damaged-commits")
    );
    assert_eq!(
        plan.blockers
            .iter()
            .map(|b| (b.code, b.overridable))
            .collect::<Vec<_>>(),
        vec![("doctor_problems", false)]
    );
    let r = w.svc.recover(&w.record, "alice", &[], &|| Ok(())).unwrap();
    assert_eq!(r.outcome, RecoveryOutcome::Stopped);
    assert!(
        standin_log(&ctrl).iter().all(|l| !l.starts_with("REPAIR")),
        "never run: {:?}",
        standin_log(&ctrl)
    );
    assert!(w.flagged());
}

#[test]
fn one_problem_without_a_repair_or_a_forbidden_repair_beside_an_allowed_one_refuses_the_whole_report()
 {
    if skip_sandboxed() {
        return;
    }
    for mode in ["doctor-error", "doctor-mixed", "doctor-both"] {
        let (w, ctrl) = standin_world(&format!("doctor-{mode}"));
        w.killed_accept();
        std::fs::write(&ctrl, mode).unwrap();
        let plan = w.svc.plan(&w.record).unwrap();
        assert_eq!(
            plan.blockers
                .iter()
                .map(|b| (b.code, b.overridable))
                .collect::<Vec<_>>(),
            vec![("doctor_problems", false)],
            "{mode}"
        );
        assert!(
            plan.doctor.as_ref().unwrap().repairs_allowed.is_empty(),
            "{mode}: nothing is run even of the allowed repair"
        );
        assert!(
            plan.doctor.as_ref().unwrap().repair_refusal.is_some(),
            "{mode}"
        );
        assert!(w.svc.auto(&w.record).is_none(), "{mode}");
        assert_eq!(
            w.svc
                .recover(&w.record, "alice", &[], &|| Ok(()))
                .unwrap()
                .outcome,
            RecoveryOutcome::Stopped,
            "{mode}"
        );
        assert!(
            standin_log(&ctrl).iter().all(|l| !l.starts_with("REPAIR")),
            "{mode}: {:?}",
            standin_log(&ctrl)
        );
        assert!(w.flagged(), "{mode}");
        assert_eq!(locks_listed(&w.repo_path), 2, "{mode}");
    }
}

// ------------------------------------------------------------------------------------------------ prikk 0.54: unreached objects

/// 0.54.0 prints `unreached objects: N` on every `verify` and adds `unreached_objects` to the JSON; an unreached object is a
/// warning, not a trust failure, and `verify` exits 0 on it alone. Recovery's `verify` step reads the verdict and is unaffected.
#[test]
fn a_verify_that_reports_unreached_objects_is_still_a_pass_and_recovery_clears_the_flag() {
    if skip() {
        return;
    }
    let (w, ctrl) = standin_world("verify-unreached");
    w.killed_accept();
    std::fs::write(&ctrl, "verify-unreached").unwrap();
    let r = w.svc.recover(&w.record, "alice", &[], &|| Ok(())).unwrap();
    assert_eq!(r.outcome, RecoveryOutcome::Recovered, "{r:?}");
    assert!(!w.flagged());
    let steps = w.steps_of_last();
    assert!(
        steps
            .iter()
            .any(|(n, o)| n == "verify" && o.as_deref() == Some("ok")),
        "{steps:?}"
    );
}

/// What `doctor` of prikk 0.54.1 says of such a repository: two warnings (`PRIKK-DOCTOR-UNREACHED-OBJECT`) whose only
/// recommendation names no repair ("the bytes stay; no command removes them yet"). **They are a note, not a blocker** (part
/// 5a T3): this test used to pin the opposite (`..._keep_recovery_from_running_today`) and was changed on purpose. The plan
/// lists the note with its count, the server recovers by itself, and the record of the `doctor` step says so.
#[test]
fn doctors_unreached_object_warnings_are_a_note_and_an_unattended_run_recovers() {
    if skip() {
        return;
    }
    let (w, ctrl) = standin_world("doctor-unreached");
    w.killed_accept();
    std::fs::write(&ctrl, "doctor-unreached").unwrap();
    let plan = clean_plan(&w.svc, &w.record);
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    assert_eq!(
        plan.notes,
        vec![planeter_transport::RecoveryNote {
            code: "unreached_objects",
            count: 2
        }]
    );
    let d = plan.doctor.as_ref().unwrap();
    assert_eq!(d.unreached_objects, 2);
    assert!(
        !d.clean && d.repairs_allowed.is_empty() && d.repair_refusal.is_none(),
        "{d:?}: not clean to the letter, but there is nothing to repair"
    );
    assert!(plan.may_run_unattended);
    let r = w.svc.auto(&w.record).expect("the server runs it by itself");
    assert_eq!(r.outcome, RecoveryOutcome::Recovered, "{r:?}");
    assert!(!w.flagged());
    let rec = w.recoveries.recent(&repo_id(), 1).unwrap();
    let doctor_step = rec[0].steps.iter().find(|s| s.name == "doctor").unwrap();
    assert!(
        doctor_step
            .detail
            .contains("note: 2 warning(s) of PRIKK-DOCTOR-UNREACHED-OBJECT"),
        "{}",
        doctor_step.detail
    );
    assert!(
        standin_log(&ctrl).iter().all(|l| !l.starts_with("REPAIR")),
        "nothing was repaired: there was nothing named"
    );
}

/// The note is narrow: a warning of any other code, the same code as an error, or the same code that names a repair keeps
/// `doctor_problems` as it is.
#[test]
fn only_an_unreached_object_warning_that_names_no_repair_is_let_through() {
    if skip() {
        return;
    }
    for (mode, overridable) in [
        ("doctor-unknown-warning", false),
        ("doctor-unreached-unknown", false),
        ("doctor-unreached-as-error", false),
        ("doctor-unreached-names-a-repair", true),
    ] {
        let (w, ctrl) = standin_world(&format!("narrow-{mode}"));
        w.killed_accept();
        std::fs::write(&ctrl, mode).unwrap();
        let plan = w.svc.plan(&w.record).unwrap();
        assert_eq!(
            plan.blockers
                .iter()
                .map(|b| (b.code, b.overridable))
                .collect::<Vec<_>>(),
            vec![("doctor_problems", overridable)],
            "{mode}"
        );
        assert!(!plan.may_run_unattended, "{mode}");
        assert!(w.svc.auto(&w.record).is_none(), "{mode}");
        if !overridable {
            assert_eq!(
                w.svc
                    .recover(&w.record, "alice", &[], &|| Ok(()))
                    .unwrap()
                    .outcome,
                RecoveryOutcome::Stopped,
                "{mode}"
            );
            assert!(w.flagged(), "{mode}");
        }
        // The blocker's detail names the problem that stops it, not the note.
        if mode == "doctor-unreached-unknown" {
            assert!(
                plan.blockers[0].detail.contains("SOMETHING-NEW"),
                "{}",
                plan.blockers[0].detail
            );
        }
    }
}

/// Beside a repair-naming warning the note changes nothing: it stays an administrator's decision, the named repair runs, and
/// the note is still there afterwards.
#[test]
fn the_note_beside_a_repairable_warning_stays_an_administrators_decision() {
    if skip() {
        return;
    }
    let (w, ctrl) = standin_world("doctor-unreached-wal");
    w.killed_accept();
    std::fs::write(&ctrl, "doctor-unreached-wal").unwrap();
    let plan = w.svc.plan(&w.record).unwrap();
    assert_eq!(
        plan.blockers
            .iter()
            .map(|b| (b.code, b.overridable))
            .collect::<Vec<_>>(),
        vec![("doctor_problems", true)]
    );
    assert_eq!(
        plan.doctor.as_ref().unwrap().repairs_allowed,
        vec!["--repair-wal-tail"]
    );
    assert!(w.svc.auto(&w.record).is_none(), "never unattended");
    let r = w.svc.recover(&w.record, "alice", &[], &|| Ok(())).unwrap();
    assert_eq!(r.outcome, RecoveryOutcome::Recovered, "{r:?}");
    assert_eq!(
        standin_log(&ctrl),
        vec![
            "BEGIN repair".to_owned(),
            "REPAIR --repair-wal-tail".to_owned()
        ]
    );
    assert!(!w.flagged());
}

// ------------------------------------------------------------------------------------------------ twice at once

#[test]
fn recovery_run_twice_at_once_is_serialized_and_recovers_once() {
    if skip_sandboxed() {
        return;
    }
    let w = world("twice", Opts::default());
    w.killed_accept();
    let (a, b) = {
        let (s1, r1) = (w.svc.clone(), w.record.clone());
        let (s2, r2) = (w.svc.clone(), w.record.clone());
        let h1 = std::thread::spawn(move || s1.recover(&r1, "alice", &[], &|| Ok(())).unwrap());
        let h2 = std::thread::spawn(move || s2.recover(&r2, "dave", &[], &|| Ok(())).unwrap());
        (h1.join().unwrap(), h2.join().unwrap())
    };
    // Exactly one run recovers. The other one either finds the work done, or looks while the first one holds the repository's lease and
    // says "not now" (`a_live_lease_holder_is_not_now_…` shows that order by itself): which of the two is up to the scheduler.
    let (done, other) = if a.outcome == RecoveryOutcome::Recovered {
        (a, b)
    } else {
        (b, a)
    };
    assert_eq!(
        done.outcome,
        RecoveryOutcome::Recovered,
        "{done:?} {other:?}"
    );
    assert!(
        matches!(
            other.outcome,
            RecoveryOutcome::NothingToDo | RecoveryOutcome::NotNow
        ),
        "{done:?} {other:?}"
    );
    assert!(!w.flagged());
    assert_eq!(locks_listed(&w.repo_path), 0);
    let runs = w.recoveries.recent(&repo_id(), 10).unwrap();
    assert_eq!(runs.len(), 2, "each run has its record");
    let unlocks: usize = runs
        .iter()
        .map(|r| r.steps.iter().filter(|s| s.name == "unlock-force").count())
        .sum();
    assert_eq!(unlocks, 2, "the locks were cleared once, by one run");
    // The unattended run never starts twice on one repository.
    w.changes
        .set_needs_recovery(&repo_id(), FLAG, now())
        .unwrap();
}

// ------------------------------------------------------------------------------------------------ the administrator's door

async fn call(
    r: &Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: &str,
    extra: &[(&str, &str)],
) -> (StatusCode, serde_json::Value) {
    let mut req = Request::builder().method(method).uri(path);
    if let Some(t) = token {
        req = req.header("authorization", format!("Bearer {t}"));
    }
    for (k, v) in extra {
        req = req.header(*k, *v);
    }
    let resp = r
        .clone()
        .oneshot(req.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 24)
        .await
        .unwrap();
    let json = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, json)
}

const RECOVERY: &str = "/api/v1/repos/alice/forge/recovery";

#[tokio::test]
async fn the_door_shows_the_plan_to_an_administrator_and_tells_nobody_else_anything() {
    let stores = Stores::open_in_memory().unwrap();
    if skip_sandboxed() {
        return;
    }
    let w = world("door", Opts::default());
    w.killed_accept();
    let since = Instant::now();
    let v = loop {
        let (status, v) = call(&w.router, "GET", RECOVERY, Some("tok-alice"), "", &[]).await;
        assert_eq!(status, StatusCode::OK, "{v}");
        let blockers: Vec<&str> = v["plan"]["blockers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["code"].as_str().unwrap())
            .collect();
        if clean_or_ask_again(&blockers, since, &v) {
            break v;
        }
    };
    assert_eq!(v["plan"]["flagged"], true);
    assert_eq!(v["plan"]["may_run_unattended"], true);
    assert_eq!(v["plan"]["cause"]["code"], "accept_failed");
    assert!(
        v["plan"]["cause"]["text"]
            .as_str()
            .unwrap()
            .contains("failed part-way")
    );
    assert_eq!(v["plan"]["locks"].as_array().unwrap().len(), 2);
    assert_eq!(v["plan"]["holders"][0]["dead"], true);
    assert_eq!(v["plan"]["intents"][0]["artifact_bytes"], 100);
    assert!(v["plan"]["commands"].as_array().unwrap().len() >= 4);
    assert!(v["recoveries"].as_array().unwrap().is_empty());

    // Not an administrator: a writer, a reader, a signed-in stranger of a public repository, the anonymous.
    for token in [Some("tok-dave"), Some("tok-bob"), Some("tok-carol"), None] {
        let (status, v) = call(&w.router, "GET", RECOVERY, token, "", &[]).await;
        assert_eq!(
            (status, v["code"].as_str()),
            (StatusCode::FORBIDDEN, Some("forbidden")),
            "{token:?}"
        );
        let (status, _) = call(&w.router, "POST", RECOVERY, token, "", &[]).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{token:?}");
    }
    // A hidden repository and an absent one are the same 404, for GET and for POST.
    for method in ["GET", "POST"] {
        let hidden = call(
            &w.router,
            method,
            "/api/v1/repos/alice/private/recovery",
            Some("tok-carol"),
            "",
            &[],
        )
        .await;
        let absent = call(
            &w.router,
            method,
            "/api/v1/repos/alice/ghost/recovery",
            Some("tok-carol"),
            "",
            &[],
        )
        .await;
        assert_eq!(
            (hidden.0, &hidden.1),
            (StatusCode::NOT_FOUND, &absent.1),
            "{method}"
        );
        let anon = call(
            &w.router,
            method,
            "/api/v1/repos/alice/private/recovery",
            None,
            "",
            &[],
        )
        .await;
        assert_eq!(anon.0, StatusCode::NOT_FOUND);
    }
    // A session cookie is not looked at.
    let sessions = stores.session_setup();
    let s = sessions
        .create_unchecked(UserId::new("alice"), now(), now() + 100)
        .unwrap();
    let (status, _) = call(
        &w.router,
        "GET",
        RECOVERY,
        None,
        "",
        &[("cookie", &format!("planeter_session={}", s.id.0))],
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // Nothing above changed anything.
    assert!(w.flagged());
    assert_eq!(locks_listed(&w.repo_path), 2);
    // Other methods: 405 with the right Allow.
    let resp = w
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(RECOVERY)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(resp.headers().get("allow").unwrap(), "GET, POST");
}

#[tokio::test]
async fn the_door_runs_recovery_abandons_the_intents_it_is_asked_to_and_refuses_an_unknown_one() {
    if skip_sandboxed() {
        return;
    }
    let w = world("door-run", Opts::default());
    w.killed_accept();
    // The plan before the run (for the review request: `PLANETER_PRINT_RECOVERY_SAMPLE=<dir>` writes it and the record).
    let (_, before) = call(&w.router, "GET", RECOVERY, Some("tok-alice"), "", &[]).await;
    // An unknown intent id refuses the whole request before anything is touched.
    let (status, v) = call(
        &w.router,
        "POST",
        RECOVERY,
        Some("tok-alice"),
        r#"{"abandon_intents":["nope"]}"#,
        &[],
    )
    .await;
    assert_eq!(
        (status, v["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("unknown_intent")),
        "{v}"
    );
    assert!(w.flagged());
    assert_eq!(locks_listed(&w.repo_path), 2);
    assert!(w.recoveries.recent(&repo_id(), 5).unwrap().is_empty());
    // An unknown field in the body is a bad request.
    let (status, _) = call(
        &w.router,
        "POST",
        RECOVERY,
        Some("tok-alice"),
        r#"{"surprise":1}"#,
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // The run, asking for the intent to be abandoned.
    let (status, v) = call(
        &w.router,
        "POST",
        RECOVERY,
        Some("tok-alice"),
        r#"{"abandon_intents":["i1"]}"#,
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(v["outcome"], "recovered");
    assert!(
        v["outcome_text"]
            .as_str()
            .unwrap()
            .contains("writable again")
    );
    assert!(v["recovery_id"].as_str().unwrap().starts_with("rec-"));
    assert!(!w.flagged());
    assert_eq!(
        w.changes.get_intent("i1").unwrap().unwrap().state,
        IntentState::Abandoned
    );
    // The record is on the plan afterwards, with its steps, attributed to the administrator.
    let (_, v) = call(&w.router, "GET", RECOVERY, Some("tok-alice"), "", &[]).await;
    assert_eq!(v["plan"]["flagged"], false);
    let run = &v["recoveries"][0];
    assert_eq!(run["actor"], "alice");
    assert_eq!(run["outcome"], "recovered");
    let names: Vec<&str> = run["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"abandon-intent")
            && names.contains(&"verify")
            && names.contains(&"clear-flag"),
        "{names:?}"
    );
    if let Ok(dir) = std::env::var("PLANETER_PRINT_RECOVERY_SAMPLE") {
        std::fs::write(
            format!("{dir}/plan-before.json"),
            serde_json::to_string_pretty(&before["plan"]).unwrap(),
        )
        .unwrap();
        std::fs::write(
            format!("{dir}/record-after.json"),
            serde_json::to_string_pretty(&v["recoveries"][0]).unwrap(),
        )
        .unwrap();
    }
    // Run again: nothing to do.
    let (_, v) = call(&w.router, "POST", RECOVERY, Some("tok-alice"), "", &[]).await;
    assert_eq!(v["outcome"], "nothing_to_do");
}

#[tokio::test]
async fn a_run_that_stops_answers_200_with_the_plan_and_the_commands() {
    if skip() {
        return;
    }
    let w = world("door-stop", Opts::default());
    w.killed_accept();
    let odd = w.repo_path.join(".prikk/active/other/active.lock");
    std::fs::create_dir_all(odd.parent().unwrap()).unwrap();
    std::fs::write(
        odd,
        "pid=4000000\nkind=something-new\nnote=PR-007 lock has no stale-lock stealing yet\n",
    )
    .unwrap();
    let (status, v) = call(&w.router, "POST", RECOVERY, Some("tok-alice"), "", &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(v["outcome"], "stopped");
    assert!(v["stopped"].as_str().unwrap().contains("unexpected_lock"));
    assert_eq!(v["plan"]["blockers"][0]["code"], "unexpected_lock");
    assert_eq!(v["plan"]["blockers"][0]["overridable"], false);
    assert!(
        v["plan"]["blockers"][0]["text"]
            .as_str()
            .unwrap()
            .contains("unexpected kind")
    );
    assert!(
        v["plan"]["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c.as_str().unwrap().contains("prikk unlock"))
    );
    assert!(w.flagged());
}

#[test]
fn a_lock_that_is_a_link_to_somewhere_else_is_not_the_repositorys_and_a_repository_behind_a_link_still_is()
 {
    if skip() {
        return;
    }
    let w = world("symlink", Opts::default());
    w.killed_accept();
    // A lock that is a link to a file outside the repository.
    let outside = w.base.join("outside.lock");
    std::fs::write(&outside, "pid=4000000\nkind=active\nnote=elsewhere\n").unwrap();
    let link = w.repo_path.join(".prikk/active/other/active.lock");
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&outside, &link).unwrap();
    // prikk itself refuses to list a lock that is a link (its own i/o error), which stops the procedure as an
    // unreadable output; our own check (the lock resolved must be inside the repository) is the second fence.
    let plan = w.svc.plan(&w.record).unwrap();
    assert!(
        !plan.blockers.is_empty() && plan.blockers.iter().all(|b| !b.overridable),
        "{plan:?}"
    );
    assert!(!plan.may_run_unattended);
    assert_eq!(
        w.svc
            .recover(&w.record, "alice", &[], &|| Ok(()))
            .unwrap()
            .outcome,
        RecoveryOutcome::Stopped
    );
    assert!(w.flagged());
    assert!(w.records.list().unwrap().len() == 1, "nothing was cleared");
    std::fs::remove_file(&link).unwrap();

    // The repository is registered by a path that goes through a symbolic link: the same locks are recognised.
    let alias = w.base.join("alias");
    std::os::unix::fs::symlink(&w.repo_path, &alias).unwrap();
    let mut record = w.record.clone();
    record.path = alias;
    let plan = clean_plan(&w.svc, &record);
    assert!(plan.blockers.is_empty(), "{plan:?}");
    assert!(plan.locks.iter().all(|l| l.expected));
}

// ------------------------------------------------------------------------------------------------ RFC 004 part 4a, T2

/// Start `sh <script> status` detached (a shell starts it and exits, so the system adopts it: it is **not** a
/// descendant of this process). The script is named `prikk`, so the command line is a prikk's, and its body is what the
/// test needs it to do; the command line itself never names the repository.
fn spawn_adopted_prikk(base: &Path, name: &str, body: &str) -> u32 {
    let dir = base.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("prikk");
    std::fs::write(&script, format!("#!/bin/sh\n{body}\nsleep 60\n")).unwrap();
    let pidfile = dir.join("pid");
    let st = Command::new("sh")
        .arg("-c")
        .arg(format!(
            "setsid sh {} status >/dev/null 2>&1 & echo $! > {}",
            script.display(),
            pidfile.display()
        ))
        .status()
        .unwrap();
    assert!(st.success());
    std::thread::sleep(Duration::from_millis(300));
    std::fs::read_to_string(pidfile)
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

#[test]
fn a_prikk_that_only_changed_into_the_repository_is_found_by_its_working_directory() {
    if skip_sandboxed() {
        return;
    }
    let w = world("cwd", Opts::default());
    w.killed_accept();
    let pid = spawn_adopted_prikk(&w.base, "cd", &format!("cd {}", w.repo_path.display()));
    let plan = w.svc.plan(&w.record).unwrap();
    let found = plan
        .processes
        .iter()
        .find(|p| p.pid == pid)
        .expect("found by its cwd");
    assert!(
        !found.command.contains(w.repo_path.to_str().unwrap()),
        "its command line names no path: {}",
        found.command
    );
    assert_eq!(
        plan.blockers
            .iter()
            .map(|b| (b.code, b.overridable))
            .collect::<Vec<_>>(),
        vec![("foreign_process", false)]
    );
    assert!(w.svc.auto(&w.record).is_none());
    assert_eq!(
        w.svc
            .recover(&w.record, "alice", &[], &|| Ok(()))
            .unwrap()
            .outcome,
        RecoveryOutcome::Stopped
    );
    assert_eq!(
        locks_listed(&w.repo_path),
        2,
        "nothing was cleared while it ran"
    );
    kill(pid);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        w.svc.auto(&w.record).unwrap().outcome,
        RecoveryOutcome::Recovered
    );
}

#[test]
fn a_prikk_holding_a_file_of_the_store_open_is_found_by_its_open_files() {
    if skip() {
        return;
    }
    let w = world("fd", Opts::default());
    w.killed_accept();
    let held = w.repo_path.join(".prikk/active/default/active.lock");
    let pid = spawn_adopted_prikk(&w.base, "fd", &format!("cd /\nexec 3< {}", held.display()));
    let plan = w.svc.plan(&w.record).unwrap();
    assert!(
        plan.processes.iter().any(|p| p.pid == pid),
        "{:?}",
        plan.processes
    );
    assert_eq!(
        plan.blockers.iter().map(|b| b.code).collect::<Vec<_>>(),
        vec!["foreign_process"]
    );
    assert!(w.svc.auto(&w.record).is_none());
    kill(pid);
}

#[test]
fn the_servers_own_children_are_not_foreign_wherever_they_are_and_a_foreign_tool_elsewhere_is_not_either()
 {
    if skip() {
        return;
    }
    let w = world("own-children", Opts::default());
    w.killed_accept();
    // A child of this process (what the server's own read in the sandbox is) that sits in the repository.
    let dir = w.base.join("own");
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("prikk");
    std::fs::write(
        &script,
        format!("#!/bin/sh\ncd {}\nsleep 60\n", w.repo_path.display()),
    )
    .unwrap();
    let mut child = Command::new("sh")
        .arg(&script)
        .arg("status")
        .spawn()
        .unwrap();
    // A foreign prikk that is nowhere near the repository and holds none of its files.
    let elsewhere = spawn_adopted_prikk(&w.base, "elsewhere", "cd /");
    std::thread::sleep(Duration::from_millis(300));
    let plan = clean_plan(&w.svc, &w.record);
    assert!(plan.processes.is_empty(), "{:?}", plan.processes);
    assert_eq!(
        plan.processes_uninspected, 0,
        "every one of them could be read"
    );
    assert!(
        plan.blockers.is_empty() && plan.may_run_unattended,
        "{plan:?}"
    );
    let _ = child.kill();
    let _ = child.wait();
    kill(elsewhere);
}

/// A table with fixed entries: the process table is behind a trait so that what a test needs to see can be shown.
struct Fixed(Vec<ProcessInfo>);
impl ProcessTable for Fixed {
    fn processes(&self) -> Vec<ProcessInfo> {
        self.0.clone()
    }
}

#[test]
fn a_process_that_cannot_be_inspected_is_a_stated_warning_that_stops_an_unattended_run_but_not_an_administrators()
 {
    if skip() {
        return;
    }
    use planeter_transport::Inspection;
    let unreadable = Inspection {
        cwd: None,
        open_files: Vec::new(),
        complete: false,
    };
    let table = Fixed(vec![
        // another user's prikk: we may not look at its directory or files
        ProcessInfo {
            pid: 92_001,
            parent: 1,
            argv: vec!["/usr/bin/prikk".into(), "status".into()],
            inspection: unreadable.clone(),
        },
        // something we cannot even identify
        ProcessInfo {
            pid: 92_002,
            parent: 1,
            argv: Vec::new(),
            inspection: unreadable.clone(),
        },
        // an unreadable process that is not a tool: it cannot hold the repository, and is not counted
        ProcessInfo {
            pid: 92_003,
            parent: 1,
            argv: vec!["/usr/sbin/sshd".into(), "-D".into()],
            inspection: unreadable,
        },
        // a readable tool elsewhere: fine
        ProcessInfo::new(92_004, 1, vec!["prikk".into(), "log".into()]),
    ]);
    let w = world(
        "uninspected",
        Opts {
            processes: Some(Arc::new(table)),
            ..Opts::default()
        },
    );
    w.killed_accept();
    let plan = w.svc.plan(&w.record).unwrap();
    assert_eq!(
        plan.processes_uninspected, 2,
        "the unreadable tool and the unidentifiable one"
    );
    assert_eq!(
        plan.blockers
            .iter()
            .map(|b| (b.code, b.overridable))
            .collect::<Vec<_>>(),
        vec![("processes_uninspected", true)]
    );
    assert!(plan.blockers[0].detail.contains("2 process"));
    assert!(!plan.may_run_unattended);
    assert!(w.svc.auto(&w.record).is_none(), "the server does not guess");
    assert_eq!(
        w.svc
            .recover(&w.record, "automatic", &[], &|| Ok(()))
            .unwrap()
            .outcome,
        RecoveryOutcome::Stopped
    );
    assert!(w.flagged());
    // An administrator who knows the host goes on.
    let r = w.svc.recover(&w.record, "alice", &[], &|| Ok(())).unwrap();
    assert_eq!(r.outcome, RecoveryOutcome::Recovered, "{r:?}");
    let rec = &w.recoveries.recent(&repo_id(), 1).unwrap()[0];
    assert!(
        rec.steps[0].detail.contains("processes_uninspected"),
        "{}",
        rec.steps[0].detail
    );
}

// ------------------------------------------------------------------------------------------------ a second look

/// A process table with entries that are there at the looks a test names (the first look is 1), counting the looks.
#[derive(Default)]
struct Passing {
    there: Mutex<Vec<ProcessInfo>>,
    from_to: Mutex<(usize, usize)>,
    looks: AtomicUsize,
}

impl ProcessTable for Passing {
    fn processes(&self) -> Vec<ProcessInfo> {
        let n = self.looks.fetch_add(1, Ordering::SeqCst) + 1;
        let (from, to) = *self.from_to.lock().unwrap();
        if (from..=to).contains(&n) {
            self.there.lock().unwrap().clone()
        } else {
            Vec::new()
        }
    }
}

impl Passing {
    /// Be there from look `from` to look `to`, counting from now.
    fn at(&self, from: usize, to: usize) {
        *self.from_to.lock().unwrap() = (from, to);
        self.looks.store(0, Ordering::SeqCst);
    }
    fn looks(&self) -> usize {
        self.looks.load(Ordering::SeqCst)
    }
}

/// The two kinds of process that can be in the way.
const IN_THE_WAY: [&str; 2] = ["processes_uninspected", "foreign_process"];

/// A repository as a killed accept leaves it, on a host whose process table holds one process of the kind `code` (when
/// the test says so).
fn passing_world(name: &str, code: &str) -> (W, Arc<Passing>) {
    let table = Arc::new(Passing::default());
    let w = world(
        name,
        Opts {
            processes: Some(table.clone()),
            ..Opts::default()
        },
    );
    w.killed_accept();
    let entry = match code {
        // a sandbox that is not ours and will not be looked into, as one that is exiting reads on some hosts
        "processes_uninspected" => ProcessInfo {
            pid: 93_001,
            parent: 1,
            argv: vec!["/usr/bin/bwrap".into()],
            inspection: planeter_transport::Inspection {
                cwd: None,
                open_files: Vec::new(),
                complete: false,
            },
        },
        // a prikk that is not ours and names the repository
        "foreign_process" => ProcessInfo::new(
            93_002,
            1,
            vec![
                "prikk".into(),
                "log".into(),
                w.repo_path.display().to_string(),
            ],
        ),
        other => panic!("{other}"),
    };
    table.there.lock().unwrap().push(entry);
    (w, table)
}

fn codes(plan: &planeter_transport::RecoveryPlan) -> Vec<&'static str> {
    plan.blockers.iter().map(|b| b.code).collect()
}

#[test]
fn a_process_that_is_gone_at_the_next_look_does_not_stop_an_unattended_run_at_any_of_its_looks() {
    if skip() {
        return;
    }
    for code in IN_THE_WAY {
        // `auto`'s look before the run, the run's first look, the run's look under the lease; and how many looks the
        // whole run takes when none is taken twice (the last one is the plan returned with the result).
        for (name, by_auto, at, looks_without) in [
            ("before", true, 1, 4),
            ("first", false, 1, 3),
            ("leased", false, 2, 3),
        ] {
            let (w, table) = passing_world(&format!("passing-{name}-{code}"), code);
            table.at(at, at);
            let r = if by_auto {
                w.svc.auto(&w.record)
            } else {
                Some(
                    w.svc
                        .recover(&w.record, "automatic", &[], &|| Ok(()))
                        .unwrap(),
                )
            };
            let r = r.unwrap_or_else(|| panic!("{name} {code}: left to an administrator"));
            assert_eq!(
                r.outcome,
                RecoveryOutcome::Recovered,
                "{name} {code}: {r:?}"
            );
            assert!(!w.flagged(), "{name} {code}");
            assert_eq!(locks_listed(&w.repo_path), 0, "{name} {code}");
            assert_eq!(
                table.looks(),
                looks_without + 1,
                "{name} {code}: one look more"
            );
            let steps = w.steps_of_last();
            for step in ["witnesses", "witnesses-under-lease"] {
                assert!(
                    steps.contains(&(step.to_owned(), Some("ok".to_owned()))),
                    "{name} {code}: the step records what the last look saw: {steps:?}"
                );
            }
        }
    }
}

#[test]
fn a_process_that_stays_still_stops_an_unattended_run_after_a_bounded_wait() {
    if skip() {
        return;
    }
    for code in IN_THE_WAY {
        let (w, table) = passing_world(&format!("staying-{code}"), code);
        let fp = w.fingerprint();
        // A look is taken again every 250 ms for at most 2 s: at most nine looks, and no fewer than 1.75 s spent.
        let check = |looks_before: usize, since: Instant, what: &str| {
            let looks = table.looks() - looks_before;
            assert!((2..=9).contains(&looks), "{what} {code}: {looks} looks");
            assert!(
                since.elapsed() >= Duration::from_millis(1750),
                "{what} {code}: {:?}",
                since.elapsed()
            );
        };

        table.at(1, usize::MAX);
        let since = Instant::now();
        assert!(w.svc.auto(&w.record).is_none(), "{code}");
        check(0, since, "auto");
        assert!(w.flagged(), "{code}");

        table.at(1, usize::MAX);
        let since = Instant::now();
        let r = w
            .svc
            .recover(&w.record, "automatic", &[], &|| Ok(()))
            .unwrap();
        check(0, since, "the first look");
        assert_eq!(r.outcome, RecoveryOutcome::Stopped, "{code}");
        assert_eq!(codes(&r.plan), vec![code]);
        assert!(r.stopped.as_deref().unwrap().starts_with(code));
        assert_eq!(
            w.steps_of(&r),
            vec![("witnesses".to_owned(), Some("disagree".to_owned()))]
        );

        // It appears when the lease has been taken: the first look agrees, the look under the lease does not.
        table.at(2, usize::MAX);
        let since = Instant::now();
        let r = w
            .svc
            .recover(&w.record, "automatic", &[], &|| Ok(()))
            .unwrap();
        check(1, since, "the look under the lease");
        assert_eq!(r.outcome, RecoveryOutcome::Stopped, "{code}");
        assert_eq!(codes(&r.plan), vec![code]);
        assert_eq!(
            w.steps_of(&r),
            vec![
                ("witnesses".to_owned(), Some("ok".to_owned())),
                ("lease".to_owned(), Some("ok".to_owned())),
                (
                    "witnesses-under-lease".to_owned(),
                    Some("disagree".to_owned())
                ),
            ]
        );

        assert!(w.flagged(), "{code}");
        assert_eq!(locks_listed(&w.repo_path), 2, "{code}: no lock was touched");
        assert_eq!(w.records.list().unwrap().len(), 1, "{code}");
        assert_eq!(fp, w.fingerprint(), "{code}");
    }
}

#[test]
fn nothing_is_waited_for_when_something_other_than_a_process_is_also_in_the_way() {
    if skip() {
        return;
    }
    for code in IN_THE_WAY {
        let (w, table) = passing_world(&format!("beside-{code}"), code);
        w.changes
            .set_needs_recovery(&repo_id(), "the operator said so", now())
            .unwrap();
        table.at(1, usize::MAX);
        let plan = w.svc.plan(&w.record).unwrap();
        let mut seen = codes(&plan);
        seen.sort_unstable();
        let mut both = vec!["cause_not_ours", code];
        both.sort_unstable();
        assert_eq!(seen, both);

        table.at(1, usize::MAX);
        assert!(w.svc.auto(&w.record).is_none(), "{code}");
        assert_eq!(table.looks(), 1, "{code}: auto looked once");
        table.at(1, usize::MAX);
        let r = w
            .svc
            .recover(&w.record, "automatic", &[], &|| Ok(()))
            .unwrap();
        assert_eq!(r.outcome, RecoveryOutcome::Stopped, "{code}");
        assert_eq!(table.looks(), 1, "{code}: the run looked once");
        assert!(w.flagged(), "{code}");
    }
}

#[test]
fn an_administrators_run_and_a_plan_that_is_only_read_look_once() {
    if skip() {
        return;
    }
    // A foreign process stops an administrator at once.
    let (w, table) = passing_world("admin-foreign", "foreign_process");
    table.at(1, usize::MAX);
    assert_eq!(
        codes(&w.svc.plan(&w.record).unwrap()),
        vec!["foreign_process"]
    );
    assert_eq!(table.looks(), 1, "a plan");
    table.at(1, usize::MAX);
    let r = w.svc.recover(&w.record, "alice", &[], &|| Ok(())).unwrap();
    assert_eq!(r.outcome, RecoveryOutcome::Stopped);
    assert_eq!(table.looks(), 1, "an administrator's run does not wait");
    // One that cannot be inspected does not stop an administrator, who is not kept waiting for it either: the first
    // look, the look under the lease and the plan of the result.
    let (w, table) = passing_world("admin-uninspected", "processes_uninspected");
    table.at(1, usize::MAX);
    let r = w.svc.recover(&w.record, "alice", &[], &|| Ok(())).unwrap();
    assert_eq!(r.outcome, RecoveryOutcome::Recovered, "{r:?}");
    assert_eq!(table.looks(), 3);
}

#[test]
fn a_plan_expected_to_be_clean_is_asked_again_only_while_processes_are_all_that_stand_in_the_way() {
    if skip() {
        return;
    }
    // What the helper says when it gives up.
    fn gives_up(w: &W) -> String {
        let said = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            clean_plan(&w.svc, &w.record)
        }))
        .expect_err("the helper gives up");
        said.downcast_ref::<String>().expect("a sentence").clone()
    }
    for code in IN_THE_WAY {
        let (w, table) = passing_world(&format!("asked-{code}"), code);
        // there at one look: asked again, it is clean
        table.at(1, 1);
        assert!(clean_plan(&w.svc, &w.record).may_run_unattended, "{code}");
        assert_eq!(table.looks(), 2, "{code}");

        // it stays: the helper gives up at the end, with the whole plan
        table.at(1, usize::MAX);
        let since = Instant::now();
        let said = gives_up(&w);
        assert!(since.elapsed() >= Duration::from_millis(4750), "{code}");
        assert!(
            (2..=21).contains(&table.looks()),
            "{code}: {}",
            table.looks()
        );
        assert!(
            said.contains("the plan is not clean")
                && said.contains(code)
                && said.contains("commands"),
            "{said}"
        );

        // another blocker beside it: at once
        w.changes
            .set_needs_recovery(&repo_id(), "the operator said so", now())
            .unwrap();
        table.at(1, usize::MAX);
        let said = gives_up(&w);
        assert_eq!(table.looks(), 1, "{code}");
        assert!(
            said.contains("cause_not_ours") && said.contains(code),
            "{said}"
        );
    }
}

// ------------------------------------------------------------------------------------------------ RFC 016 handoff 4b F2: the grant, read again under the lease

async fn erin_runs(w: &W) -> (StatusCode, serde_json::Value) {
    call(&w.router, "POST", RECOVERY, Some("tok-erin"), "{}", &[]).await
}

/// RFC 016 Amendment 1 R-3: **no act begins after a revocation is committed.** An administrator's run is held by the stand-in right after it took
/// the write lease (so the request is certainly past the door), and their grant is revoked there, through the real store. The run is refused
/// **with the answer the door gives a revoked administrator**; **nothing is run**: the flag stays, the stale locks stay, the intent stays open, the
/// dead lease record stays, and the repository's state is as it was. The run's record was begun before the lease (the first witnesses, which only
/// read, and the lease step) and is ended `stopped`, as for any run that stops. The control is the same run with the grant kept: recovered.
#[tokio::test]
async fn a_run_whose_administrator_is_revoked_while_it_waits_for_the_lease_is_refused_as_at_the_door_and_runs_nothing()
 {
    if skip_sandboxed() {
        return;
    }
    let w = world("revoked-under-lease", Opts::default());
    w.killed_accept();
    let erin = || Subject::User(UserId::new("erin"));

    // The door's answer to an administrator whose grant was revoked **before** the request (unchanged).
    w.stores
        .membership_setup()
        .revoke_repo_role(erin(), repo_id())
        .unwrap();
    let (status, v) = erin_runs(&w).await;
    let at_the_door = (status, v["code"].as_str().map(str::to_owned));
    assert_eq!(
        at_the_door,
        (StatusCode::FORBIDDEN, Some("forbidden".to_owned())),
        "{v}"
    );
    assert!(w.recoveries.recent(&repo_id(), 5).unwrap().is_empty());
    w.stores
        .membership_setup()
        .grant_repo_role(erin(), repo_id(), Role::Admin)
        .unwrap();

    // The revocation, committed while the run is held under the lease.
    let fp = w.fingerprint();
    w.gate.arm("recovery");
    let request = erin_runs(&w);
    let revoke = async {
        wait_until::wait_until(Duration::from_secs(60), "the lease was granted", || {
            w.gate.reached()
        })
        .await;
        w.stores
            .membership_setup()
            .revoke_repo_role(erin(), repo_id())
            .unwrap();
        w.gate.release();
    };
    let ((status, v), ()) = tokio::join!(request, revoke);
    assert_eq!(
        (status, v["code"].as_str().map(str::to_owned)),
        at_the_door,
        "the answer the door gives a revoked administrator: {v}"
    );
    assert!(w.flagged(), "the flag stays");
    assert_eq!(locks_listed(&w.repo_path), 2, "no lock was cleared");
    assert_eq!(w.changes.open_intents(&repo_id()).unwrap().len(), 1);
    assert_eq!(
        w.records.list().unwrap().len(),
        1,
        "the dead lease record stays"
    );
    assert_eq!(fp, w.fingerprint(), "the state is as it was");
    let runs = w.recoveries.recent(&repo_id(), 5).unwrap();
    assert_eq!(runs.len(), 1, "the run's record was begun, and only that");
    assert_eq!(runs[0].outcome.as_deref(), Some("stopped"));
    let names: Vec<&str> = runs[0].steps.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        ["witnesses", "lease"],
        "it only read, then took the lease"
    );

    // The control: the grant kept, the run held under the lease and let go: it recovers, as always.
    w.stores
        .membership_setup()
        .grant_repo_role(erin(), repo_id(), Role::Admin)
        .unwrap();
    w.gate.arm("recovery");
    let request = erin_runs(&w);
    let hold = async {
        wait_until::wait_until(Duration::from_secs(60), "the lease was granted", || {
            w.gate.reached()
        })
        .await;
        w.gate.release();
    };
    let ((status, v), ()) = tokio::join!(request, hold);
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(v["outcome"], "recovered", "{v}");
    assert!(!w.flagged());
    assert_eq!(locks_listed(&w.repo_path), 0);
}
