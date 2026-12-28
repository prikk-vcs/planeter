//! **The documents of the floor, made again** (prikk 0.71.0, release 0.16.0; the handoffs `prikk-0-68-0-floor-handoff-v1`, section 1, `prikk-0-69-0-floor-fix-handoff-v1`, T1,
//! `prikk-0-70-0-floor-handoff-v1`, T1, and `prikk-0-71-0-floor-handoff-v1`, T1). The nineteen documents of `tests/fixtures/real-0.58.0/` are produced again by the **published** prikk 0.71.0 (the release asset, not a
//! build) with the same commands (`tests/unknown_fields.rs` lists them), on a small throwaway repository, with the absolute paths rewritten to `/srv/r` and nothing else
//! edited; they sit **next to the old ones**, which stay (`unknown_fields.rs` still reads them, and the fixtures of 0.54.1 to 0.62.0 are what each test says they are).
//! `real-0.70.0/` (the same recipe on 0.70.0, the floor of 0.14.0 and 0.15.0), `real-0.69.0/` and `real-0.68.0/` are gone: the oldest and the newest sets stay (`real-0.62.0/` is a
//! single document that `trust_list_0_62.rs` names), and git has the rest.
//!
//! The recipe is the 0.58.0 one again: **the tag is made before the archive is exported** (`archive import --adopt` of such an archive was refused from 0.66.0 to
//! 0.68.0 and is taken again from 0.69.0), so `archive-import.json` has **two landings**, `heads/main` and `tags/v1`, the second with `class: "no-local-history"`
//! and `adopted: true`, the same fields as a branch's. The model reads a tag's landing as it reads a branch's (`Landing` has no field that tells them apart, and
//! its `ref_name` is what a caller may look at); the test below says so.
//!
//! The differences from the 0.70.0 documents (made again with the published 0.70.0 on the same day, the script `shape_diff.py` in `scripts/` of the review requests) are **one new path, no field
//! lost, no type changed**: `not_replayed_notes` (a list, empty here) in `verify.json`; **the model reads none of it** (unknown fields are ignored). The differences from the 0.58.0 documents were
//! read one by one, and from the **0.69.0** documents: **four new paths, no field lost, no type changed**: `landings[].already_here` (a bool: `true` when the tag or branch was
//! already held, `landed_as` then names the local ref and no `remotes/…` pointer is written; it is `false` in this document, a first import), `patches[].author.public_key` in
//! `show.json` and in `sync-pending.json`, and `skipped` (a list) in `worktree-status.json`. **The model reads none of them** (`Landing` has no `already_here`: the
//! `adopted` and `landed_as` fields already say where the ref landed; unknown fields are ignored, as `unknown_fields.rs` holds for every document), and the test below
//! shows that every document still reads and means what the old one did. Earlier differences from 0.58.0 (`recognized_by`, `truncated`, `author`, `chain`, `trust_tip`,
//! `for_a_statement`, `also_adopted_as`, `defect`, `defect_message`, `temp_files`, `warning_counts`, `ways_out`, `unreached_withheld`, `ref_publication_issues`,
//! `trailing_partial_bytes`, `closed_branch_set_aside`, `details`, `temporary_files`) are new fields only too; `landings[].remote_reason` is `null` where the 0.58.0 document
//! (made with a received ref) had a sentence. (`archive-verify.json`'s key `status` is `carried, not adopted` here and `adopted` in the old one: the recipe verifies before adopting.)

use std::path::Path;

use planeter_prikk::delivery::parse_import_refusal;
use planeter_prikk::exchange::parse_pending_json;
use planeter_prikk::extract::{parse_refusal, parse_report};
use planeter_prikk::model::*;
use serde::de::DeserializeOwned;

fn text(name: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/real-0.71.0")
            .join(name),
    )
    .unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn read<T: DeserializeOwned>(name: &str) -> T {
    serde_json::from_str(&text(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn every_document_of_prikk_0_71_0_reads_and_means_what_the_old_one_did() {
    let verify: VerifyReport = read("verify.json");
    assert!(verify.verdict.ok && verify.verdict.failed_conditions.is_empty());
    assert!(
        verify
            .stages
            .iter()
            .all(|s| matches!(s, Stage::Evaluated { .. }))
    );
    assert!(verify.received_unadopted.is_empty() && verify.closed_branch_set_aside.is_empty());
    assert!(verify.publication_trust_issues.is_empty());

    let log: LogReport = read("log.json");
    assert_eq!(log.blocks.len(), 2, "two sealed blocks of the throwaway");
    let _: ShowReport = read("show.json");
    let _: BranchList = read("branch.json");
    let tags: TagList = read("tag.json");
    assert_eq!(tags.tags.len(), 1);
    let _: StatusReport = read("status.json");
    let w: WorktreeStatusReport = read("worktree-status.json");
    assert!(!w.changes.is_empty(), "the changed file is listed");
    let _: PatchPlanContent = read("patch-plan-content.json");
    let tree: TreeListing = read("tree.json");
    assert!(!tree.entries.is_empty());
    let _: PathContentMeta = read("path-content.json");
    let _: KeyStatus = read("key-status.json");
    let trust: TrustList = read("trust-list.json");
    assert_eq!(trust.keys.len(), 1);
    let _: TrustCheck = read("trust-check.json");
    let _: ArchiveVerifyReport = read("archive-verify.json");
    let imp: ArchiveImportReport = read("archive-import.json");
    assert!(imp.object_count() > 0);
    // 0.69.0 and later (and so 0.71.0): the tag is a landing like a branch (0.66.0 to 0.68.0 refused the archive instead)
    let names: Vec<(&str, &str, bool)> = imp
        .landings
        .iter()
        .map(|l| (l.ref_name.as_str(), l.landed_as.as_str(), l.adopted))
        .collect();
    assert_eq!(
        names,
        vec![
            ("heads/main", "heads/main", true),
            ("tags/v1", "tags/v1", true)
        ]
    );
    assert!(
        imp.landings
            .iter()
            .all(|l| l.publication_trusted && l.remote_reason.is_none())
    );

    // the readers that go through their public functions
    assert!(parse_report(&text("extract-report.json")).is_ok());
    let claim = parse_report(&text("extract-claim.json")).unwrap();
    assert!(!claim.chain.is_empty(), "the claim has a chain");
    assert!(parse_refusal(&text("extract-refusal.json")).is_ok());
    assert!(parse_pending_json(&text("sync-pending.json")).is_ok());
    let _ = parse_import_refusal; // the refusal documents of 0.57.0 stay the ones `unknown_fields.rs` reads
}
