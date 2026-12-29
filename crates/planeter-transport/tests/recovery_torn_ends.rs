//! D-260 / D-262 (N2 rows ii to iv): what the recovery does with a repository whose **ref log** ends in an incomplete record, with the real prikk and the real
//! recovery service (the sandbox off; the same service, the plan and the run an administrator's door calls). Self-skip without prikk.
//!
//! The states are made by cutting **the prikk-side files of a scratch copy** (`.prikk/refs/containers/log-a.container`, the ref log in use at format 10):
//! *V1* is a finished `seal` whose ref log was then cut to `k` bytes of the seal's record (the pointer index and the block are those of the finished seal:
//! `verify` fails and `doctor` names `--repair-tails` **and** `prikk ref complete`); *V2* is the state before the seal with `k` bytes of the seal's record appended
//! to the ref log (nothing else written: `verify` is ok at 1 and 12 bytes and `doctor` names `--repair-tails` alone; at 60 bytes `verify` fails and `doctor`
//! names `--rebuild-pointer-index` beside it). What must hold, whatever prikk says: **the run executes `doctor --repair-tails` only when it is the only thing
//! named; it never executes `ref complete` (it is not on the allow-list and there is no step for it); a plan that names `ref complete` or any repair off the list
//! is refused, even beside `--repair-tails`, and the run changes no file and keeps the flag; no case lets the flag clear with `verify` not ok.**
//! The fourth row: a stopped `archive import` (`--cancel-import` is not on the allow-list: the plan refuses and names it).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use planeter_core::{HostingService, LeaseManager, new_boot_id};
use planeter_prikk::CliPrikkRepo;
use planeter_store::{
    ChangeStore, LeaseRecordStore, Owner, ProposalPolicy, RecoveryStore, RepoId, RepositoryRecord,
    RepositoryStore, RevisionStore, Visibility,
};
use planeter_store_sqlite::Stores;
use planeter_transport::{
    ExportConfig, ExportService, Metrics, RecoveryConfig, RecoveryOutcome, RecoveryService, Spool,
};

fn runs(tool: &str) -> bool {
    Command::new(tool)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

macro_rules! need_prikk {
    () => {
        if !runs("prikk") || !runs("prlimit") {
            eprintln!("skipping: needs prikk and prlimit on PATH");
            return;
        }
    };
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("torn-ends-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn prikk_in(dir: &Path, keys: &Path, args: &[&str]) -> String {
    let out = Command::new("prikk")
        .args(args)
        .current_dir(dir)
        .env("HOME", keys)
        .env("XDG_CONFIG_HOME", keys)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "prikk {args:?}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn prikk_code(dir: &Path, keys: &Path, args: &[&str]) -> (i32, String) {
    let out = Command::new("prikk")
        .args(args)
        .current_dir(dir)
        .env("HOME", keys)
        .env("XDG_CONFIG_HOME", keys)
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

fn ref_log(repo: &Path) -> PathBuf {
    let d = repo.join(".prikk/refs/containers");
    let (a, b) = (d.join("log-a.container"), d.join("log-b.container"));
    let len = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    if len(&b) > len(&a) { b } else { a }
}

fn copy(from: &Path, to: &Path) {
    let _ = std::fs::remove_dir_all(to);
    let st = Command::new("cp")
        .arg("-a")
        .arg(from)
        .arg(to)
        .status()
        .unwrap();
    assert!(st.success());
}

/// The sha-256 of every file of the repository that is not a lock, by path.
fn hashes(root: &Path) -> Vec<(String, String)> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, String)>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                walk(&p, root, out);
            } else if !p.to_string_lossy().ends_with(".lock") {
                let h = Command::new("sha256sum").arg(&p).output().unwrap();
                let hex = String::from_utf8_lossy(&h.stdout)
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_owned();
                out.push((p.strip_prefix(root).unwrap().display().to_string(), hex));
            }
        }
    }
    let mut v = Vec::new();
    walk(root, root, &mut v);
    v
}

/// A repository with one sealed block and a second commit, in two states: `before` (the second commit not sealed) and `after` (sealed), and the lengths of the
/// ref log in each. The seal's record is what the cuts are made of.
struct States {
    base: PathBuf,
    keys: PathBuf,
    before: PathBuf,
    after: PathBuf,
    log_before: u64,
}

fn states(name: &str) -> States {
    let base = scratch(name);
    let keys = base.join("keys");
    let before = base.join("before");
    std::fs::create_dir_all(&keys).unwrap();
    std::fs::create_dir_all(&before).unwrap();
    prikk_in(&before, &keys, &["setup"]);
    std::fs::write(before.join("README.md"), b"# torn\n").unwrap();
    prikk_in(&before, &keys, &["commit", "--from-worktree", "-m", "one"]);
    prikk_in(&before, &keys, &["seal", "--allow-no-audit"]);
    std::fs::write(before.join("two.txt"), b"two\n").unwrap();
    prikk_in(&before, &keys, &["commit", "--from-worktree", "-m", "two"]);
    let after = base.join("after");
    copy(&before, &after);
    prikk_in(&after, &keys, &["seal", "--allow-no-audit"]);
    let log_before = std::fs::metadata(ref_log(&before)).unwrap().len();
    let log_after = std::fs::metadata(ref_log(&after)).unwrap().len();
    assert!(log_after > log_before, "the seal appended to the ref log");
    States {
        base,
        keys,
        before,
        after,
        log_before,
    }
}

impl States {
    /// V1: the finished seal, its ref log cut to `k` bytes of the seal's record. V2: the state before the seal with `k` bytes of that record appended.
    fn torn(&self, variant: &str, k: u64, into: &Path) {
        let record = std::fs::read(ref_log(&self.after)).unwrap();
        let record = &record[self.log_before as usize..];
        assert!(k < record.len() as u64);
        if variant == "V1" {
            copy(&self.after, into);
            let f = std::fs::OpenOptions::new()
                .write(true)
                .open(ref_log(into))
                .unwrap();
            f.set_len(self.log_before + k).unwrap();
        } else {
            copy(&self.before, into);
            let mut f = std::fs::OpenOptions::new()
                .append(true)
                .open(ref_log(into))
                .unwrap();
            std::io::Write::write_all(&mut f, &record[..k as usize]).unwrap();
        }
    }
}

struct World {
    record: RepositoryRecord,
    changes: Arc<dyn ChangeStore>,
    recoveries: Arc<dyn RecoveryStore>,
    svc: RecoveryService,
}

fn world(repo: &Path, flagged: bool) -> World {
    let stores = Stores::open_in_memory().unwrap();
    let record = RepositoryRecord {
        repo_id: RepoId::new("fg01"),
        owner: Owner::User("alice".into()),
        name: "forge".into(),
        visibility: Visibility::Public,
        created_at: 0,
        prikk_format_version: None,
        proposals: ProposalPolicy::default(),
        path: repo.to_path_buf(),
    };
    stores.repositories.create(record.clone()).unwrap();
    let hosting = Arc::new(
        HostingService::new(
            repo.parent().unwrap().to_path_buf(),
            stores.repositories.clone() as Arc<dyn RepositoryStore>,
        )
        .with_sandbox(planeter_prikk::Sandbox::Unconfined),
    );
    let leases = Arc::new(LeaseManager::new(
        stores.leases.clone() as Arc<dyn LeaseRecordStore>,
        new_boot_id(),
        now,
        Duration::from_secs(1),
    ));
    let metrics = Arc::new(Metrics::new());
    let export = Arc::new(ExportService::new(
        hosting.clone(),
        Spool::open(repo.parent().unwrap().join("spool"), 64 << 20).unwrap(),
        leases.clone(),
        stores.revisions.clone() as Arc<dyn RevisionStore>,
        ExportConfig::default(),
        metrics.clone(),
    ));
    let svc = RecoveryService::new(
        hosting,
        leases,
        stores.changes.clone(),
        stores.recoveries.clone(),
        export,
        RecoveryConfig {
            lease_wait: Duration::from_secs(5),
            ..RecoveryConfig::default()
        },
        metrics,
    )
    .with_clock(now);
    if flagged {
        stores
            .changes
            .set_needs_recovery(
                &record.repo_id,
                "the server stopped during a write (a stopped write, by hand)",
                now(),
            )
            .unwrap();
    }
    World {
        record,
        changes: stores.changes.clone(),
        recoveries: stores.recoveries.clone(),
        svc,
    }
}

impl World {
    fn flagged(&self) -> bool {
        self.changes
            .repo_flags(&self.record.repo_id)
            .unwrap()
            .needs_recovery
    }

    fn steps_of_the_last_run(&self) -> Vec<(String, Option<String>)> {
        self.recoveries
            .recent(&self.record.repo_id, 1)
            .unwrap()
            .first()
            .map(|r| {
                r.steps
                    .iter()
                    .map(|s| (s.name.clone(), s.outcome.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }
}

fn plan_text(w: &World) -> String {
    let p = w.svc.plan(&w.record).unwrap();
    let d = p.doctor.as_ref().unwrap();
    format!(
        "blockers {:?}; doctor errors={} warnings={} repairs_named={:?} repairs_allowed={:?} refusal={:?}; may_run_unattended={}",
        p.blockers
            .iter()
            .map(|b| (b.code, b.overridable, b.detail.clone()))
            .collect::<Vec<_>>(),
        d.errors,
        d.warnings,
        d.repairs_named,
        d.repairs_allowed,
        d.repair_refusal,
        p.may_run_unattended
    )
}

/// One administrator's run over a torn state: (outcome, steps, files changed, flagged after, `verify` exit after).
type AdministratorsRun = (
    RecoveryOutcome,
    Vec<(String, Option<String>)>,
    bool,
    bool,
    i32,
);

fn administrators_run(w: &World, repo: &Path, keys: &Path) -> AdministratorsRun {
    let before = hashes(repo);
    let r = w.svc.recover(&w.record, "admin", &[], &|| Ok(())).unwrap();
    let changed = hashes(repo) != before;
    let (verify_exit, _) = prikk_code(repo, keys, &["verify"]);
    (
        r.outcome,
        w.steps_of_the_last_run(),
        changed,
        w.flagged(),
        verify_exit,
    )
}

// ------------------------------------------------------------------------------------------------ (ii) `--repair-tails` named alone

#[test]
fn a_ref_log_end_that_doctor_names_only_repair_tails_for_is_repaired_by_an_administrators_run_and_the_flag_clears_on_a_passed_verify()
 {
    need_prikk!();
    let s = states("ii");
    for k in [1u64, 12] {
        let repo = s.base.join(format!("ii-{k}"));
        s.torn("V2", k, &repo);
        // what prikk says: verify is ok, doctor names the repair
        let (vx, _) = prikk_code(&repo, &s.keys, &["verify"]);
        assert_eq!(vx, 0, "V2 with {k} byte(s): verify is ok");
        let (dx, doctor) = prikk_code(&repo, &s.keys, &["doctor"]);
        assert_eq!(dx, 0);
        assert!(doctor.contains("--repair-tails") && !doctor.contains("ref complete"));
        let w = world(&repo, true);
        eprintln!("[ii V2 {k} byte(s)] plan: {}", plan_text(&w));
        // an unattended run does not repair: only a person asks for it
        let (outcome, steps, changed, flagged, verify_exit) =
            administrators_run(&w, &repo, &s.keys);
        eprintln!(
            "[ii V2 {k} byte(s)] administrator's run: {outcome:?}; steps {steps:?}; files changed {changed}; flagged after {flagged}; verify after {verify_exit}"
        );
        assert_eq!(outcome, RecoveryOutcome::Recovered, "{steps:?}");
        assert!(
            steps
                .iter()
                .any(|(n, o)| n == "repair" && o.as_deref() == Some("ok"))
        );
        assert!(changed, "the incomplete bytes were cut");
        assert!(!flagged);
        assert_eq!(verify_exit, 0, "the flag cleared on a passed verify");
        assert_eq!(
            std::fs::metadata(ref_log(&repo)).unwrap().len(),
            s.log_before,
            "only the incomplete bytes were cut"
        );
    }
}

#[test]
fn an_unattended_run_never_repairs_a_ref_log_end_and_keeps_the_flag() {
    need_prikk!();
    let s = states("ii-auto");
    let repo = s.base.join("ii-auto");
    s.torn("V2", 12, &repo);
    let w = world(&repo, true);
    let before = hashes(&repo);
    // the unattended run is not even started: "needs an administrator" (doctor_problems), as a plan that may not run unattended says
    match w.svc.auto(&w.record) {
        None => {}
        Some(r) => assert_eq!(r.outcome, RecoveryOutcome::Stopped),
    }
    assert_eq!(hashes(&repo), before, "no file changed");
    assert!(w.flagged());
}

// ------------------------------------------------------------------------------------------------ (iii) both named: run neither

#[test]
fn a_ref_log_state_that_names_repair_tails_and_ref_complete_is_refused_at_the_plan_changes_no_file_and_keeps_the_flag()
 {
    need_prikk!();
    let s = states("iii");
    for k in [1u64, 12, 60] {
        let repo = s.base.join(format!("iii-{k}"));
        s.torn("V1", k, &repo);
        let (vx, _) = prikk_code(&repo, &s.keys, &["verify"]);
        assert_ne!(vx, 0, "V1 with {k} byte(s): verify fails");
        let (_, doctor) = prikk_code(&repo, &s.keys, &["doctor"]);
        assert!(
            doctor.contains("--repair-tails") && doctor.contains("prikk ref complete"),
            "the state prikk describes: both are named"
        );
        let w = world(&repo, true);
        let plan = w.svc.plan(&w.record).unwrap();
        eprintln!("[iii V1 {k} byte(s)] plan: {}", plan_text(&w));
        let d = plan.doctor.as_ref().unwrap();
        assert!(d.repairs_allowed.is_empty(), "nothing is allowed: {d:?}");
        let refusal = d.repair_refusal.clone().expect("a refusal");
        assert!(refusal.contains("prikk ref complete"), "{refusal}");
        assert!(
            plan.blockers
                .iter()
                .any(|b| b.code == "doctor_problems" && !b.overridable)
        );
        let (outcome, steps, changed, flagged, verify_exit) =
            administrators_run(&w, &repo, &s.keys);
        eprintln!(
            "[iii V1 {k} byte(s)] administrator's run: {outcome:?}; steps {steps:?}; files changed {changed}; flagged after {flagged}; verify after {verify_exit}"
        );
        assert_eq!(outcome, RecoveryOutcome::Stopped);
        assert!(!changed, "no file changed");
        assert!(flagged, "the flag stays");
        assert_ne!(verify_exit, 0);
        assert!(
            steps.iter().all(|(n, _)| n != "repair"),
            "no repair step ran: {steps:?}"
        );
    }
}

#[test]
fn a_ref_log_end_with_a_failed_ref_that_names_rebuild_pointer_index_beside_repair_tails_is_refused()
{
    need_prikk!();
    let s = states("iii-b");
    let repo = s.base.join("iii-b");
    s.torn("V2", 60, &repo);
    let w = world(&repo, true);
    let plan = w.svc.plan(&w.record).unwrap();
    eprintln!("[iii V2 60 bytes] plan: {}", plan_text(&w));
    assert!(plan.doctor.as_ref().unwrap().repairs_allowed.is_empty());
    let (outcome, _, changed, flagged, verify_exit) = administrators_run(&w, &repo, &s.keys);
    assert_eq!(outcome, RecoveryOutcome::Stopped);
    assert!(!changed && flagged && verify_exit != 0);
}

// ------------------------------------------------------------------------------------------------ (iv) a stopped `archive import`

#[test]
fn a_stopped_archive_import_that_names_cancel_import_is_refused_at_the_plan_and_the_run_changes_nothing()
 {
    need_prikk!();
    let base = scratch("iv");
    let (client, ck) = (base.join("client"), base.join("client-keys"));
    for d in [&client, &ck] {
        std::fs::create_dir_all(d).unwrap();
    }
    prikk_in(&client, &ck, &["setup"]);
    for i in 0..20 {
        std::fs::write(
            client.join(format!("f{i}.txt")),
            format!("file {i}\n").repeat(50),
        )
        .unwrap();
    }
    prikk_in(&client, &ck, &["commit", "--from-worktree", "-m", "init"]);
    prikk_in(&client, &ck, &["seal", "--allow-no-audit"]);
    let archive = base.join("client.archive");
    prikk_in(
        &client,
        &ck,
        &["archive", "export", archive.to_str().unwrap()],
    );
    let keys: serde_json::Value = serde_json::from_str(&prikk_in(
        &client,
        &ck,
        &["key", "status", "--format", "json"],
    ))
    .unwrap();
    let m = keys["roles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["role"] == "maintainer")
        .unwrap();
    // the half-made repository: `init`, the key trusted, and an import stopped by a size limit inside its writes
    let repo = base.join("half");
    std::fs::create_dir_all(&repo).unwrap();
    prikk_in(&repo, &ck, &["init", ".", "--repository-format", "10"]);
    prikk_in(
        &repo,
        &ck,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            m["key_id"].as_str().unwrap(),
            "--public-key",
            m["public_key"].as_str().unwrap(),
        ],
    );
    let mut stopped_at = None;
    for fsize in [6000u64, 3000, 12000, 1500, 24000] {
        let attempt = base.join(format!("half-{fsize}"));
        copy(&repo, &attempt);
        let st = Command::new("prlimit")
            .arg(format!("--fsize={fsize}"))
            .arg("--core=0")
            .arg("--")
            .arg("prikk")
            .args(["archive", "import", archive.to_str().unwrap(), "--adopt"])
            .current_dir(&attempt)
            .env("HOME", &ck)
            .env("XDG_CONFIG_HOME", &ck)
            .output()
            .unwrap();
        let (_, doctor) = prikk_code(&attempt, &ck, &["doctor"]);
        if !st.status.success() && doctor.contains("--cancel-import") {
            stopped_at = Some((fsize, attempt));
            break;
        }
    }
    let (fsize, attempt) =
        stopped_at.expect("an import stopped by a size limit, whose doctor names --cancel-import");
    let w = world(&attempt, true);
    let plan = w.svc.plan(&w.record).unwrap();
    eprintln!(
        "[iv: import stopped at {fsize} bytes] plan: {}",
        plan_text(&w)
    );
    let d = plan.doctor.as_ref().unwrap();
    assert!(
        d.repairs_named.iter().any(|f| f == "--cancel-import"),
        "{d:?}"
    );
    assert!(d.repairs_allowed.is_empty());
    let refusal = d.repair_refusal.clone().expect("a refusal");
    assert!(refusal.contains("--cancel-import"), "{refusal}");
    let (outcome, steps, changed, flagged, _) = administrators_run(&w, &attempt, &ck);
    eprintln!(
        "[iv] administrator's run: {outcome:?}; steps {steps:?}; files changed {changed}; flagged after {flagged}"
    );
    assert_eq!(outcome, RecoveryOutcome::Stopped);
    assert!(!changed && flagged);
}

#[test]
fn the_allow_list_has_repair_tails_and_neither_ref_complete_nor_cancel_import() {
    use planeter_prikk::maintenance::Repair;
    let flags: Vec<&str> = Repair::ALL.iter().map(|r| r.flag()).collect();
    assert!(flags.contains(&"--repair-tails"), "{flags:?}");
    assert!(
        !flags
            .iter()
            .any(|f| f.contains("cancel-import") || f.contains("ref")),
        "{flags:?}"
    );
    let _ = CliPrikkRepo::new("/nonexistent");
}
