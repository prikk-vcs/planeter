//! IS-144 / D-258: the locks of an `archive export` that failed are cleared by the server, in the one place where it knows what happened.
//!
//! Real prikk (self-skip without it), the sandbox off (the real-server tests of the same rows are in `crates/planeter/tests/export_kill.rs`).
//! **The failure is made by construction, not by a moment:** the repository holds one 32 MB file and the export's memory ceiling is 16 MiB, so
//! the export dies of `memory allocation of 32000119 bytes failed` **after** it has taken its five locks, whatever the machine's speed. The
//! tests check: what the clean-up clears and when; that a successful export never calls `unlock`; that anything unexpected declines the
//! whole clean-up; that a failing `unlock --force` leaves the export's own error; that a live holder is never touched; and the start-up
//! sweep (a dead record of an export, no record, a foreign process of prikk).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use planeter_core::{HostingService, LeaseClass, LeaseManager, new_boot_id};
use planeter_prikk::{CliPrikkRepo, PrikkRepo};
use planeter_store::{
    ChangeStore, HolderRecord, LeaseRecordStore, Owner, ProposalPolicy, RecoveryStore, RepoId,
    RepositoryRecord, RepositoryStore, RevisionStore, Visibility,
};
use planeter_store_sqlite::Stores;
use planeter_transport::{
    EXPORT_LOCK_KINDS, ExportCleanup, ExportConfig, ExportService, FetchError, Kind, Metrics,
    ProcessInfo, ProcessTable, RecoveryConfig, RecoveryService, Spool, clear_export_locks,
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
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("export-locks-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn prikk(dir: &Path, keys: &Path, args: &[&str]) -> String {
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
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// One sealed repository; with `big` it also holds one 32 MB file of bytes that do not compress (a xorshift stream, the same every time).
fn make_repo(base: &Path, big: bool) -> PathBuf {
    let repo = base.join("root").join("fg").join("fg01");
    let keys = base.join("keys");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&keys).unwrap();
    prikk(&repo, &keys, &["setup"]);
    std::fs::write(repo.join("README.md"), b"# locks\n").unwrap();
    if big {
        let mut f = std::fs::File::create(repo.join("big.bin")).unwrap();
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut buf = vec![0u8; 1 << 20];
        for _ in 0..32 {
            for chunk in buf.chunks_mut(8) {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                chunk.copy_from_slice(&x.to_le_bytes()[..chunk.len()]);
            }
            f.write_all(&buf).unwrap();
        }
        // 32 * 1 MiB; the memory the export asks for is about the file's size.
    }
    prikk(&repo, &keys, &["commit", "--from-worktree", "-m", "init"]);
    prikk(&repo, &keys, &["seal", "--allow-no-audit"]);
    repo
}

/// A stand-in `prikk` that logs every `unlock` call (its arguments) and passes everything to the real one. `mode` (the file) says more:
/// `force-fails` makes `unlock --lock … --force` exit 1; `fails-early` makes `archive export` exit 1 at once, with no lock taken; `bundle-fails` does the same for `bundle export`; `outside` makes the listing of `unlock` name one lock of a kind of the five at a path **outside** the repository (prikk does not list a link, so this is the only way to meet that case).
fn counting_prikk(base: &Path) -> (PathBuf, PathBuf, PathBuf) {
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
    let log = base.join("unlock.log");
    let mode = base.join("mode");
    std::fs::write(&mode, "pass").unwrap();
    let script = base.join("prikk-counting");
    std::fs::write(
        &script,
        format!(
            r#"#!/bin/sh
if [ "$1" = unlock ]; then
  echo "$*" >> {log}
  if [ "$(cat {mode})" = force-fails ] && [ "$2" = --lock ]; then echo "unlock went wrong" >&2; exit 1; fi
  if [ "$(cat {mode})" = outside ] && [ -z "$2" ]; then printf '%s\n  kind: container:ref-log\n  recorded pid: 4000000\n  liveness: does not appear to be running\n' "$(cat {outside})"; exit 0; fi
fi
if [ "$1" = archive ] && [ "$2" = export ] && [ "$(cat {mode})" = fails-early ]; then echo "error: this call failed before it took a lock" >&2; exit 1; fi
if [ "$1" = bundle ] && [ "$2" = export ] && [ "$(cat {mode})" = bundle-fails ]; then echo "error: this bundle export failed" >&2; exit 1; fi
exec {real} "$@"
"#,
            log = log.display(),
            mode = mode.display(),
            outside = base.join("outside-path").display()
        ),
    )
    .unwrap();
    assert!(
        Command::new("chmod")
            .arg("+x")
            .arg(&script)
            .status()
            .unwrap()
            .success()
    );
    (script, log, mode)
}

fn unlock_calls(log: &Path) -> Vec<String> {
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

struct World {
    base: PathBuf,
    record: RepositoryRecord,
    hosting: Arc<HostingService>,
    leases: Arc<LeaseManager>,
    records: Arc<dyn LeaseRecordStore>,
    changes: Arc<dyn ChangeStore>,
    recoveries: Arc<dyn RecoveryStore>,
    revisions: Arc<dyn RevisionStore>,
    metrics: Arc<Metrics>,
}

fn world(name: &str, big: bool, binary: Option<PathBuf>) -> World {
    let base = scratch(name);
    let repo = make_repo(&base, big);
    let stores = Stores::open_in_memory().unwrap();
    let record = RepositoryRecord {
        repo_id: RepoId::new("fg01"),
        owner: Owner::User("alice".into()),
        name: "forge".into(),
        visibility: Visibility::Public,
        created_at: 0,
        prikk_format_version: None,
        proposals: ProposalPolicy::default(),
        path: repo,
    };
    stores.repositories.create(record.clone()).unwrap();
    let mut hosting = HostingService::new(
        base.join("root"),
        stores.repositories.clone() as Arc<dyn RepositoryStore>,
    )
    .with_sandbox(planeter_prikk::Sandbox::Unconfined);
    if let Some(b) = binary {
        hosting = hosting.with_binary(b);
    }
    let leases = Arc::new(LeaseManager::new(
        stores.leases.clone() as Arc<dyn LeaseRecordStore>,
        new_boot_id(),
        now,
        Duration::from_secs(1),
    ));
    World {
        base,
        record,
        hosting: Arc::new(hosting),
        leases,
        records: stores.leases.clone(),
        changes: stores.changes.clone(),
        recoveries: stores.recoveries.clone(),
        revisions: stores.revisions.clone(),
        metrics: Arc::new(Metrics::new()),
    }
}

impl World {
    fn export(&self, ceiling_mb: u64) -> ExportService {
        ExportService::new(
            self.hosting.clone(),
            Spool::open(self.base.join(format!("spool-{ceiling_mb}")), 512 << 20).unwrap(),
            self.leases.clone(),
            self.revisions.clone(),
            ExportConfig {
                lease_wait: Duration::from_millis(300),
                data_ceiling: ceiling_mb << 20,
                ..ExportConfig::default()
            },
            self.metrics.clone(),
        )
    }

    fn archive(&self, export: &ExportService) -> Result<planeter_transport::Artifact, FetchError> {
        export.artifact(&self.record, Kind::Archive, None, &|| Ok(()))
    }

    fn recovery(&self, export: Arc<ExportService>) -> RecoveryService {
        RecoveryService::new(
            self.hosting.clone(),
            self.leases.clone(),
            self.changes.clone(),
            self.recoveries.clone(),
            export,
            RecoveryConfig {
                lease_wait: Duration::from_secs(5),
                ..RecoveryConfig::default()
            },
            self.metrics.clone(),
        )
        .with_clock(now)
    }

    fn locks(&self) -> Vec<(String, String)> {
        CliPrikkRepo::new(&self.record.path)
            .unlock_list()
            .unwrap()
            .into_iter()
            .map(|l| (l.path, l.kind))
            .collect()
    }

    /// **What a killed export leaves, made by the real prikk:** `archive export` under a 16 MiB data ceiling, run by the test and not by the
    /// server (so that no lease and no record exist for it): five locks, no file.
    fn leave_the_five_locks(&self) {
        let out = Command::new("prlimit")
            .arg(format!("--data={}", 16 << 20))
            .arg("--core=0")
            .arg("--")
            .arg("prikk")
            .args(["archive", "export"])
            .arg(self.base.join("never.archive"))
            .current_dir(&self.record.path)
            .env("HOME", self.base.join("keys"))
            .env("XDG_CONFIG_HOME", self.base.join("keys"))
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("memory allocation of"),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(self.locks().len(), 5, "the export held its five locks");
    }

    /// A lock file of the v2 format prikk writes, naming a process that is gone.
    fn write_lock(&self, rel: &str, kind: &str) -> PathBuf {
        let path = self.record.path.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            format!(
                "prikk-lock-v2\npid=4000000\nkind={kind}\nos=linux\nstart=1\nboot=00000000-0000-0000-0000-000000000000\npidns=pid:[1]\ntimens=time:[1]\nmachine=00000000000000000000000000000000\nend-of-lock-v2\n"
            ),
        )
        .unwrap();
        path
    }

    /// The sha-256 of every file of the repository that is not a lock, by path.
    fn hashes(&self) -> Vec<(String, String)> {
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
                    let out_hash = Command::new("sha256sum").arg(&p).output().unwrap();
                    let hex = String::from_utf8_lossy(&out_hash.stdout)
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .to_owned();
                    out.push((p.strip_prefix(root).unwrap().display().to_string(), hex));
                }
            }
        }
        let mut v = Vec::new();
        walk(&self.record.path, &self.record.path, &mut v);
        v
    }
}

// ------------------------------------------------------------------------------------------------ after a failed export

#[test]
fn a_failed_export_clears_its_five_locks_changes_no_other_file_and_the_next_export_succeeds() {
    need_prikk!();
    let w = world("failed-export", true, None);
    let before = w.hashes();
    let failing = w.export(16);
    // The export dies of its memory ceiling with the five locks held: the server clears them itself, before it releases the lease.
    assert_eq!(w.archive(&failing).unwrap_err(), FetchError::Ceiling);
    assert_eq!(w.locks(), vec![], "no lock is left");
    assert_eq!(w.hashes(), before, "no file but a lock changed");
    // The lease went back with the return, and the record of it with the lease: nothing is left for a restart to find.
    assert!(w.leases.orphans().unwrap().is_empty());
    assert_eq!(w.leases.holder_of(&w.record.repo_id), None);
    // The next download works (the default ceiling), and so does a write lease (what a proposal's accept takes first).
    let ok = w.export(2048);
    let artifact = w.archive(&ok).expect("the next export succeeds");
    assert!(artifact.size > 32_000_000);
    drop(
        w.leases
            .acquire(
                &w.record.repo_id,
                LeaseClass::Write,
                "t",
                Duration::from_secs(1),
            )
            .unwrap(),
    );
    assert_eq!(w.locks(), vec![]);
}

#[test]
fn a_failed_export_makes_exactly_a_listing_five_clearings_and_a_listing_and_a_successful_one_none()
{
    need_prikk!();
    let base = scratch("counting-dir");
    let (script, log, _mode) = counting_prikk(&base);
    let w = world("counting", true, Some(script));
    // a successful export first: `unlock` is never called
    let ok = w.export(2048);
    w.archive(&ok).unwrap();
    assert_eq!(unlock_calls(&log), Vec::<String>::new());
    // a second repository state is not needed: a failing one, then
    let failing = w.export(16);
    assert_eq!(w.archive(&failing).unwrap_err(), FetchError::Ceiling);
    let calls = unlock_calls(&log);
    assert_eq!(calls.len(), 7, "list, five clearings, list: {calls:?}");
    assert_eq!(calls[0], "unlock");
    assert_eq!(calls[6], "unlock");
    assert!(
        calls[1..6]
            .iter()
            .all(|c| c.starts_with("unlock --lock ") && c.ends_with(" --force")),
        "{calls:?}"
    );
    assert_eq!(w.locks(), vec![]);
}

#[test]
fn a_failing_unlock_leaves_the_state_as_it_was_and_the_export_still_reports_its_own_error() {
    need_prikk!();
    let base = scratch("force-fails-dir");
    let (script, log, mode) = counting_prikk(&base);
    let w = world("force-fails", true, Some(script));
    std::fs::write(&mode, "force-fails").unwrap();
    let failing = w.export(16);
    // Its own error: the ceiling, not anything about the clean-up.
    assert_eq!(w.archive(&failing).unwrap_err(), FetchError::Ceiling);
    assert_eq!(
        w.locks().len(),
        5,
        "nothing was cleared: the first clearing failed"
    );
    let calls = unlock_calls(&log);
    assert_eq!(
        calls.len(),
        2,
        "a listing and the one clearing that failed: {calls:?}"
    );
    // The lease went back all the same.
    assert_eq!(w.leases.holder_of(&w.record.repo_id), None);
    // As before this change, the next export meets the five locks (`lock conflict`) and fails; the clean-up tries again, and fails the same way.
    assert_eq!(w.archive(&failing).unwrap_err(), FetchError::ExportFailed);
    assert_eq!(w.locks().len(), 5);
}

#[test]
fn an_export_that_fails_before_it_takes_a_lock_clears_nothing() {
    need_prikk!();
    let base = scratch("no-lock-dir");
    let (script, log, mode) = counting_prikk(&base);
    let w = world("no-lock", true, Some(script));
    std::fs::write(&mode, "fails-early").unwrap();
    let failing = w.export(2048);
    assert_eq!(w.archive(&failing).unwrap_err(), FetchError::ExportFailed);
    assert_eq!(w.locks(), vec![]);
    assert_eq!(
        unlock_calls(&log),
        vec!["unlock".to_owned()],
        "one listing, nothing to clear"
    );
}

#[test]
fn a_failed_bundle_export_makes_no_unlock_call_the_clean_up_is_for_an_archive_export_only() {
    need_prikk!();
    let base = scratch("bundle-dir");
    let (script, log, mode) = counting_prikk(&base);
    let w = world("bundle", false, Some(script));
    std::fs::write(&mode, "bundle-fails").unwrap();
    let export = w.export(2048);
    let (ref_name, _) = export
        .plan(&w.record, Kind::Bundle, Some("heads/main"))
        .unwrap();
    let r = export.artifact(&w.record, Kind::Bundle, ref_name.as_deref(), &|| Ok(()));
    assert_eq!(r.unwrap_err(), FetchError::ExportFailed);
    assert_eq!(
        unlock_calls(&log),
        Vec::<String>::new(),
        "a bundle export takes no lock: nothing is listed, nothing cleared"
    );
}

// ------------------------------------------------------------------------------------------------ what it declines

fn five_export_locks(w: &World) -> Vec<PathBuf> {
    [
        (".prikk/containers/objects.lock", "container:object-store"),
        (".prikk/refs/containers/log.lock", "container:ref-log"),
        (
            ".prikk/refs/containers/pointer-index.lock",
            "container:ref-pointer-index",
        ),
        (
            ".prikk/refs/containers/received-index.lock",
            "container:received-index",
        ),
        (".prikk/trust/policy.lock", "container:trust-policy"),
    ]
    .iter()
    .map(|(rel, kind)| w.write_lock(rel, kind))
    .collect()
}

#[test]
fn the_five_kinds_are_the_ones_prikk_prints_and_a_clean_up_of_exactly_them_clears_them() {
    need_prikk!();
    let w = world("kinds", false, None);
    five_export_locks(&w);
    let listed: Vec<String> = w.locks().into_iter().map(|(_, k)| k).collect();
    for kind in EXPORT_LOCK_KINDS {
        assert!(listed.iter().any(|k| k == kind), "{kind} in {listed:?}");
    }
    let driver = CliPrikkRepo::new(&w.record.path);
    let r = clear_export_locks("fg01", &w.record.path.to_string_lossy(), "test", &driver);
    assert_eq!(r, ExportCleanup::Cleared(5));
    assert_eq!(w.locks(), vec![]);
}

#[test]
fn a_lock_of_another_kind_declines_the_whole_clean_up() {
    need_prikk!();
    // (what is added to the five, and what the text must say)
    for (case, rel, kind) in [
        ("active", ".prikk/active/default/active.lock", "active"),
        // a lock of a kind a failed export does not take, where the five stand (prikk prints the kind the file names)
        (
            "unknown",
            ".prikk/trust/policy.lock",
            "container:something-new",
        ),
    ] {
        let w = world(&format!("declines-{case}"), false, None);
        five_export_locks(&w);
        w.write_lock(rel, kind);
        let before = w.hashes();
        let driver = CliPrikkRepo::new(&w.record.path);
        let r = clear_export_locks("fg01", &w.record.path.to_string_lossy(), "test", &driver);
        assert!(
            matches!(&r, ExportCleanup::Declined(t) if t.contains(kind)),
            "{case}: {r:?}"
        );
        let expected = if case == "active" { 6 } else { 5 };
        assert_eq!(
            w.locks().len(),
            expected,
            "{case}: not one lock was cleared"
        );
        assert_eq!(w.hashes(), before);
    }
}

#[test]
fn a_lock_listed_outside_the_repositorys_own_prikk_declines_and_nothing_is_cleared() {
    need_prikk!();
    let base = scratch("outside-dir");
    let (script, log, mode) = counting_prikk(&base);
    let w = world("outside", true, Some(script));
    let elsewhere = w.base.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let foreign = elsewhere.join("a.lock");
    std::fs::write(&foreign, "x").unwrap();
    std::fs::write(
        base.join("outside-path"),
        foreign.to_string_lossy().as_bytes(),
    )
    .unwrap();
    std::fs::write(&mode, "outside").unwrap();
    let failing = w.export(16);
    // The export's own error is what the caller gets; the listing named a lock of a kind of the five, in a place that is not the repository's.
    assert_eq!(w.archive(&failing).unwrap_err(), FetchError::Ceiling);
    assert_eq!(
        unlock_calls(&log),
        vec!["unlock".to_owned()],
        "one listing; no clearing"
    );
    assert!(foreign.exists(), "the file outside is untouched");
}

#[test]
fn a_repository_holding_nothing_is_a_clean_up_that_does_nothing() {
    need_prikk!();
    let w = world("nothing", false, None);
    let driver = CliPrikkRepo::new(&w.record.path);
    let r = clear_export_locks("fg01", &w.record.path.to_string_lossy(), "test", &driver);
    assert_eq!(r, ExportCleanup::NothingHeld);
}

// ------------------------------------------------------------------------------------------------ a live holder

#[test]
fn an_export_that_waits_for_a_live_holder_is_busy_and_makes_no_unlock_call() {
    need_prikk!();
    let base = scratch("live-dir");
    let (script, log, _mode) = counting_prikk(&base);
    let w = world("live", true, Some(script));
    let held = w
        .leases
        .acquire(
            &w.record.repo_id,
            LeaseClass::Write,
            "sync accept",
            Duration::from_secs(1),
        )
        .unwrap();
    let export = w.export(16);
    assert!(matches!(w.archive(&export), Err(FetchError::Busy { .. })));
    assert_eq!(
        unlock_calls(&log),
        Vec::<String>::new(),
        "no unlock call, no lock touched"
    );
    drop(held);
}

// ------------------------------------------------------------------------------------------------ the start-up sweep

fn dead_export_record(w: &World, id: &str, class: &str, operation: &str) {
    w.records
        .record(&HolderRecord {
            repo_id: w.record.repo_id.clone(),
            class: class.into(),
            operation: operation.into(),
            holder_id: id.into(),
            boot_id: "the-previous-boot".into(),
            since_unix: 1,
        })
        .unwrap();
}

#[test]
fn at_start_a_dead_record_of_an_export_has_its_five_locks_cleared_and_the_record_removed() {
    need_prikk!();
    let w = world("start-clears", true, None);
    w.leave_the_five_locks();
    dead_export_record(&w, "dead-1", "X", "archive export");
    let before = w.hashes();
    let svc = w.recovery(Arc::new(w.export(2048)));
    let done = svc.clear_dead_exporters_at_start();
    assert_eq!(
        done,
        vec![(w.record.repo_id.clone(), ExportCleanup::Cleared(5))]
    );
    assert_eq!(w.locks(), vec![]);
    assert_eq!(w.hashes(), before, "no file but a lock changed");
    assert!(
        w.leases.orphans().unwrap().is_empty(),
        "the dead record is gone"
    );
    // and the next start finds nothing to do
    assert!(svc.clear_dead_exporters_at_start().is_empty());
    // the next download works
    w.archive(&w.export(2048)).unwrap();
}

#[test]
fn at_start_a_repository_without_a_dead_record_of_an_export_is_not_touched_and_no_unlock_is_called()
{
    need_prikk!();
    let base = scratch("start-none-dir");
    let (script, log, _mode) = counting_prikk(&base);
    let w = world("start-none", true, Some(script));
    w.leave_the_five_locks();
    // a dead record, but of a write and of another operation: not ours to clear
    dead_export_record(&w, "dead-w", "W", "sync accept");
    dead_export_record(&w, "dead-x", "X", "bundle export");
    let calls_before = unlock_calls(&log).len();
    let svc = w.recovery(Arc::new(w.export(2048)));
    assert!(svc.clear_dead_exporters_at_start().is_empty());
    assert_eq!(
        w.locks().len(),
        5,
        "the locks stay: older servers' leftovers are a manual step"
    );
    assert_eq!(
        unlock_calls(&log).len(),
        calls_before,
        "no unlock call was made"
    );
    assert_eq!(w.leases.orphans().unwrap().len(), 2, "the records stay too");
}

/// A process table with one foreign prikk naming the repository (the recovery's own test double for this witness).
struct Foreign(PathBuf);
impl ProcessTable for Foreign {
    fn processes(&self) -> Vec<ProcessInfo> {
        vec![ProcessInfo::new(
            91_005,
            1,
            vec![
                "/usr/bin/prikk".into(),
                "sync".into(),
                "accept".into(),
                "a".into(),
                self.0.to_string_lossy().into_owned(),
            ],
        )]
    }
}

#[test]
fn at_start_a_foreign_prikk_on_the_repository_stops_the_clean_up_and_changes_nothing() {
    need_prikk!();
    let w = world("start-foreign", true, None);
    w.leave_the_five_locks();
    dead_export_record(&w, "dead-1", "X", "archive export");
    let svc = w
        .recovery(Arc::new(w.export(2048)))
        .with_process_table(Arc::new(Foreign(w.record.path.clone())));
    let done = svc.clear_dead_exporters_at_start();
    assert_eq!(done.len(), 1);
    assert!(
        matches!(&done[0].1, ExportCleanup::Declined(t) if t.contains("foreign_process")),
        "{done:?}"
    );
    assert_eq!(w.locks().len(), 5, "nothing was cleared");
    assert_eq!(w.leases.orphans().unwrap().len(), 1, "the record stays");
}

#[test]
fn at_start_a_lock_that_is_not_an_exports_declines_and_leaves_the_record() {
    need_prikk!();
    let w = world("start-active", true, None);
    w.leave_the_five_locks();
    w.write_lock(".prikk/active/default/active.lock", "active");
    dead_export_record(&w, "dead-1", "X", "archive export");
    let svc = w.recovery(Arc::new(w.export(2048)));
    let done = svc.clear_dead_exporters_at_start();
    assert!(matches!(&done[0].1, ExportCleanup::Declined(_)), "{done:?}");
    assert_eq!(w.locks().len(), 6);
    assert_eq!(w.leases.orphans().unwrap().len(), 1);
}

// ------------------------------------------------------------------------------------------------ N0 (D-262): the witness at the first call site

/// A table that names a foreign prikk on `path` for `for_how_long` after its first reading (`None`: for ever), then an empty one.
struct ForeignFor {
    path: PathBuf,
    for_how_long: Option<Duration>,
    first: std::sync::OnceLock<std::time::Instant>,
    parent: u32,
    command: Vec<String>,
}
impl ForeignFor {
    fn new(path: &Path, for_how_long: Option<Duration>) -> Self {
        ForeignFor {
            path: path.to_path_buf(),
            for_how_long,
            first: std::sync::OnceLock::new(),
            parent: 1,
            command: vec![
                "/usr/bin/prikk".into(),
                "archive".into(),
                "export".into(),
                "/tmp/by-hand.archive".into(),
                path.to_string_lossy().into_owned(),
            ],
        }
    }
}
impl ProcessTable for ForeignFor {
    fn processes(&self) -> Vec<ProcessInfo> {
        let first = *self.first.get_or_init(std::time::Instant::now);
        if self.for_how_long.is_some_and(|d| first.elapsed() >= d) {
            return Vec::new();
        }
        let _ = &self.path;
        vec![ProcessInfo::new(91_007, self.parent, self.command.clone())]
    }
}

#[test]
fn a_foreign_prikk_alive_at_the_failure_declines_the_clean_up_five_locks_stay_and_the_exports_own_error_is_unchanged()
 {
    need_prikk!();
    let w = world("n0-foreign-alive", true, None);
    let before = w.hashes();
    let failing = w
        .export(16)
        .with_process_table(Arc::new(ForeignFor::new(&w.record.path, None)));
    let started = std::time::Instant::now();
    assert_eq!(w.archive(&failing).unwrap_err(), FetchError::Ceiling);
    assert!(
        started.elapsed() >= Duration::from_millis(1500),
        "the witness looked again for a while before it gave up: {:?}",
        started.elapsed()
    );
    assert_eq!(w.locks().len(), 5, "nothing was cleared");
    assert_eq!(w.hashes(), before);
    // The lease went back all the same; nothing is recorded for a restart (the next start's sweep has no record: a documented manual step).
    assert_eq!(w.leases.holder_of(&w.record.repo_id), None);
    assert!(w.leases.orphans().unwrap().is_empty());
}

#[test]
fn a_foreign_prikk_that_is_gone_after_half_a_second_is_waited_for_and_the_locks_are_cleared() {
    need_prikk!();
    let w = world("n0-foreign-gone", true, None);
    let failing = w.export(16).with_process_table(Arc::new(ForeignFor::new(
        &w.record.path,
        Some(Duration::from_millis(500)),
    )));
    assert_eq!(w.archive(&failing).unwrap_err(), FetchError::Ceiling);
    assert_eq!(w.locks(), vec![], "the second look found nobody: cleared");
}

#[test]
fn a_prikk_that_is_our_own_descendant_or_names_another_repository_is_not_a_foreign_holder() {
    need_prikk!();
    // our own child (the parent chain reaches this process): ours, whatever it names
    let w = world("n0-ours", true, None);
    let mut table = ForeignFor::new(&w.record.path, None);
    table.parent = std::process::id();
    let failing = w.export(16).with_process_table(Arc::new(table));
    assert_eq!(w.archive(&failing).unwrap_err(), FetchError::Ceiling);
    assert_eq!(w.locks(), vec![], "our own child does not stand in the way");
    // a foreign prikk on some other repository
    let w = world("n0-other", true, None);
    let table = ForeignFor::new(Path::new("/srv/somewhere/else/fg99"), None);
    let failing = w.export(16).with_process_table(Arc::new(table));
    assert_eq!(w.archive(&failing).unwrap_err(), FetchError::Ceiling);
    assert_eq!(w.locks(), vec![]);
}
