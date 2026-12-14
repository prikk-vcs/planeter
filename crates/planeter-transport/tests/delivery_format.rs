//! A delivery keeps a repository's format (prikk 0.61.0 to 0.63.0; ledger PK-98 to PK-101; the 0.12.0 packages `prikk-0-62-0-floor` and
//! `prikk-0-63-0-floor`), against a **real prikk 0.63.0 or later** (the sandbox is off here, as in `delivery_real.rs`).
//!
//! The hazard: prikk makes a repository of **its own newest** format with `init .` (0.63.0: 10), and a delivery installs its stage over the live
//! repository, so a repository hosted at format 8 would become format 10 without anyone asking (and the prikk that made it can no longer open it).
//! Here: the stage is made at the live repository's own format (stays 8; stays 9; stays 10); a stage that is **not** in the live format is refused
//! and nothing is installed (once at the report, once more under the lease before the exchange); and a live format planeter does not make a stage
//! for (11, another schema of `format show`, a `format show` that fails) is refused **before a stage is made**, with no fall back to `init .`.

#[path = "support/archives.rs"]
mod archives;
#[path = "support/delivery_world.rs"]
mod world;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use planeter_prikk::PrikkRepo;
use planeter_store::DeliveryState;
use world::*;

macro_rules! need_prikk {
    () => {
        if !prikk_ok() {
            eprintln!("skipping: prikk is not on PATH");
            return;
        }
    };
}

/// The format of the repository at `path`, as prikk says (`prikk format show --format json`).
fn format_of(path: &Path, base: &Path) -> u64 {
    let out = archives::run(
        path,
        &base.join("forge-keys"),
        &["format", "show", "--format", "json"],
    );
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["schema_version"], "format-show-v1", "{out}");
    v["format"].as_u64().unwrap()
}

/// A world whose live repository is at `format`, with the keys M1 and M2 adopted.
fn world_at(name: &str, format: u8) -> (Services, PathBuf) {
    let fx = fixtures();
    let base = scratch(name);
    create_live_at(&base, &fx.h0, &[&fx.m1, &fx.m2], format);
    (open(&base, None), base)
}

fn deliveries_left(s: &Services) -> Vec<PathBuf> {
    std::fs::read_dir(s.base.join("root/.deliveries"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect()
}

#[test]
fn a_delivery_to_a_repository_at_format_8_leaves_it_at_format_8() {
    need_prikk!();
    let (s, base) = world_at("format-stays-8", 8);
    assert_eq!(format_of(&s.record.path, &base), 8);
    let (id, report) = deliver(&s, &fixtures().d1).unwrap();
    assert!(report.is_acceptable(), "{report:?}");
    s.delivery
        .confirm(&alice(), &s.record, &id, &|| Ok(()))
        .unwrap();
    assert_eq!(
        format_of(&s.record.path, &base),
        8,
        "the delivery moved a format-8 repository to another format"
    );
    // the repository is the delivered one, and it still verifies
    assert!(s.live().verify().unwrap().verdict.ok);
}

#[test]
fn a_delivery_to_a_repository_at_format_9_leaves_it_at_format_9() {
    need_prikk!();
    let (s, base) = world_at("format-stays-9", 9);
    assert_eq!(format_of(&s.record.path, &base), 9);
    let (id, report) = deliver(&s, &fixtures().d1).unwrap();
    assert!(report.is_acceptable(), "{report:?}");
    s.delivery
        .confirm(&alice(), &s.record, &id, &|| Ok(()))
        .unwrap();
    assert_eq!(format_of(&s.record.path, &base), 9);
    assert!(s.live().verify().unwrap().verdict.ok);
}

#[test]
fn a_delivery_to_a_repository_at_format_10_leaves_it_at_format_10() {
    need_prikk!();
    let (s, base) = world_at("format-stays-10", 10);
    assert_eq!(format_of(&s.record.path, &base), 10);
    let (id, report) = deliver(&s, &fixtures().d1).unwrap();
    assert!(report.is_acceptable(), "{report:?}");
    s.delivery
        .confirm(&alice(), &s.record, &id, &|| Ok(()))
        .unwrap();
    assert_eq!(format_of(&s.record.path, &base), 10);
    // the second witness of the trust chain is in the installed repository, and the repository verifies
    assert!(s.record.path.join(".prikk/anchor").is_dir());
    assert!(s.live().verify().unwrap().verdict.ok);
}

/// The stage of the delivery in flight (`<root>/.deliveries/<id>/repo`).
fn the_stage(base: &Path) -> Option<PathBuf> {
    let dir = base.join("root/.deliveries");
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path().join("repo"))
        .find(|p| p.join(".prikk").is_dir())
}

/// Make the stage another format than the live one by the operator's own command, `prikk format upgrade` (what a seam can do: planeter never runs it).
fn upgrade_the_stage_at(point: &'static str, base: PathBuf) -> Hook {
    Arc::new(move |at: &str| {
        if at == point
            && let Some(stage) = the_stage(&base)
        {
            archives::run(&stage, &base.join("forge-keys"), &["format", "upgrade"]);
        }
    })
}

#[test]
fn a_stage_in_another_format_than_the_live_repository_is_refused_and_nothing_is_installed() {
    need_prikk!();
    let fx = fixtures();
    let base = scratch("format-differs-at-report");
    create_live_at(&base, &fx.h0, &[&fx.m1, &fx.m2], 8);
    let s = open(
        &base,
        Some(upgrade_the_stage_at("stage_before_import", base.clone())),
    );
    let before = tree_hash(&s.record.path);
    let (id, report) = deliver(&s, &fx.d1).unwrap();
    assert!(!report.is_acceptable(), "{report:?}");
    assert_eq!(report.reason.as_deref(), Some("format_differs"));
    // nothing installed: the live tree is byte-identical and still format 8
    assert_eq!(tree_hash(&s.record.path), before);
    assert_eq!(format_of(&s.record.path, &base), 8);
    // the delivery failed with that word, and the stage is removed
    let row = s.deliveries.get(&id).unwrap().unwrap();
    assert_eq!(row.state, DeliveryState::Failed);
    assert_eq!(row.reason.as_deref(), Some("format_differs"));
    assert!(s.deliveries.non_final().unwrap().is_empty());
    assert!(deliveries_left(&s).is_empty(), "{:?}", deliveries_left(&s));
}

#[test]
fn a_stage_that_changed_format_after_the_report_is_refused_at_the_confirmation_and_nothing_is_installed()
 {
    need_prikk!();
    let fx = fixtures();
    let base = scratch("format-differs-at-confirm");
    create_live_at(&base, &fx.h0, &[&fx.m1, &fx.m2], 8);
    let s = open(
        &base,
        Some(upgrade_the_stage_at("after_report", base.clone())),
    );
    let before = tree_hash(&s.record.path);
    let (id, report) = deliver(&s, &fx.d1).unwrap();
    assert!(report.is_acceptable(), "{report:?}");
    // the stage is now format 10 (the seam), the live repository 8: the re-check under the lease says so
    let err = s
        .delivery
        .confirm(&alice(), &s.record, &id, &|| Ok(()))
        .unwrap_err();
    assert!(
        matches!(&err, planeter_transport::DeliveryError::Failed(w) if w == "format_differs"),
        "{err:?}"
    );
    assert_eq!(tree_hash(&s.record.path), before);
    assert_eq!(format_of(&s.record.path, &base), 8);
    assert!(deliveries_left(&s).is_empty());
}

/// A prikk that is the real one, except that `format show` says what the test wants; every call is logged.
fn wrapper(base: &Path, show: &str, exit: i32) -> (PathBuf, PathBuf) {
    let bin = base.join("prikk-wrapper");
    let log = base.join("wrapper.log");
    let script = format!(
        r#"#!/bin/sh
if [ "$1" != --version ]; then echo "$*" >> {log}; fi
if [ "$1 $2" = "format show" ]; then
  cat <<'DOC'
{show}
DOC
  exit {exit}
fi
exec prikk "$@"
"#,
        log = log.display()
    );
    std::fs::write(&bin, script).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    wait_until_runs(&bin);
    (bin, log)
}

/// A delivery to a live repository of which `format show` says `show`: refused as `unknown_format`, **before a stage is made** (no `init` was run, by
/// any argv), nothing installed.
fn refused_before_a_stage(name: &str, show: &str, exit: i32) {
    let fx = fixtures();
    let base = scratch(name);
    create_live_at(&base, &fx.h0, &[&fx.m1, &fx.m2], 10);
    let (bin, log) = wrapper(&base, show, exit);
    let s = open_full(
        &base,
        None,
        planeter_prikk::Sandbox::Unconfined,
        Some(bin),
        |_| {},
    );
    let before = tree_hash(&s.record.path);
    let (id, report) = deliver(&s, &fx.d1).unwrap();
    assert!(!report.is_acceptable(), "{name}: {report:?}");
    assert_eq!(report.reason.as_deref(), Some("unknown_format"), "{name}");
    assert_eq!(tree_hash(&s.record.path), before, "{name}");
    let row = s.deliveries.get(&id).unwrap().unwrap();
    assert_eq!(row.state, DeliveryState::Failed, "{name}");
    assert_eq!(row.reason.as_deref(), Some("unknown_format"), "{name}");
    assert!(deliveries_left(&s).is_empty(), "{name}");
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.lines().any(|l| l.starts_with("init")),
        "{name}: a stage was made (no fall back to `init .`): {calls}"
    );
}

#[test]
fn a_live_format_planeter_does_not_make_a_stage_for_is_refused_before_a_stage_is_made() {
    need_prikk!();
    // a format a later prikk may have: not guessed
    refused_before_a_stage(
        "format-eleven",
        r#"{"schema_version":"format-show-v1","format":11,"current":11}"#,
        0,
    );
}

#[test]
fn a_format_show_of_another_schema_is_not_accepted() {
    need_prikk!();
    // a document that says 10 but is not `format-show-v1`: it is not read, whatever it says
    refused_before_a_stage(
        "format-schema-v2",
        r#"{"schema_version":"format-show-v2","format":10,"current":10}"#,
        0,
    );
}

#[test]
fn a_format_show_that_fails_is_a_refusal_that_changes_nothing_and_not_a_fall_back_to_init() {
    need_prikk!();
    refused_before_a_stage(
        "format-show-fails",
        r#"{"schema_version":"refusal-v1","refusal":"repository-format-mismatch","message":"x"}"#,
        1,
    );
}
