//! prikk 0.66.0 (PK-110, IS-115): history signed by a key that was **removed**, reached **only through branches a trusted key closed**, is
//! reported by `verify` as **`closed_branch_set_aside[]`** and `verify` **exits 0** (0.65.0 failed the same repository with exit 1). It is set aside:
//! still readable, and writers refuse to build on it. The array is always present from 0.66.0 on (empty when there is none), so it always is on the
//! floor (0.68.0); `default` reads an absent one as empty.
//!
//! The fixture is a **real document**: `verify --format json` of one repository, made by the released prikk 0.68.0 (A made `heads/main`; B, whose key A
//! trusted, signed two changes on `heads/old`; A closed `heads/old` and removed B's key). It carries **six items for the one branch**: a block, a
//! ref-state and a ref-update for each change: **one item per object**, which is why the page counts the branches, not the items.

use std::path::Path;

use planeter_prikk::model::{SetAsideNote, VerifyReport};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

fn real() -> VerifyReport {
    serde_json::from_str(&fixture("verify-0.68.0-closed-branch-set-aside.json")).unwrap()
}

#[test]
fn the_real_0_68_0_report_parses_and_its_items_are_kept() {
    let r = real();
    // prikk says the verification passed: nothing failed, nothing is withheld from the verdict
    assert!(r.verdict.ok && r.verdict.failed_conditions.is_empty());
    assert!(
        r.publication_trust_issues.is_empty(),
        "never an item of publication_trust_issues"
    );
    assert!(r.received_unadopted.is_empty());
    // six items for one branch: a block, a ref-state and a ref-update for each of the two changes
    assert_eq!(r.closed_branch_set_aside.len(), 6);
    let mut kinds: Vec<&str> = r
        .closed_branch_set_aside
        .iter()
        .map(|i| i["object_type"].as_str().unwrap())
        .collect();
    kinds.sort();
    assert_eq!(
        kinds,
        [
            "block",
            "block",
            "ref-state",
            "ref-state",
            "ref-update",
            "ref-update"
        ]
    );
    for i in &r.closed_branch_set_aside {
        assert_eq!(i["code"], "PRIKK-TRUST-CLOSED-BRANCH-SET-ASIDE");
        assert_eq!(i["object_id"].as_str().unwrap().len(), 64);
    }
    // what a page may show: the key, the closed branch and prikk's own sentence, as they came
    let notes = r.closed_branch_set_aside_notes();
    assert_eq!(notes.len(), 6);
    for n in &notes {
        assert!(n.key_id.starts_with("ed25519-") && n.key_id.len() == 8 + 16);
        assert_eq!(n.ref_name, "heads/old");
        assert!(
            n.message
                .contains("is reached only by closed branches (heads/old): set aside")
                && n.message.contains("still readable"),
            "{}",
            n.message
        );
    }
    assert_eq!(
        notes[0],
        SetAsideNote {
            key_id: r.closed_branch_set_aside[0]["key_id"]
                .as_str()
                .unwrap()
                .into(),
            ref_name: "heads/old".into(),
            message: r.closed_branch_set_aside[0]["message"]
                .as_str()
                .unwrap()
                .into(),
        }
    );
    // the sentence counts branches, not items
    assert_eq!(r.closed_branch_set_aside_branches(), 1);
}

#[test]
fn it_does_not_take_the_creation_gate_with_it() {
    // the verification passed: creation may call the repository verified, and names no failed condition
    let r = real();
    assert!(r.verified_for_creation());
    assert!(r.failure_ids_for_creation().is_empty());
}

#[test]
fn the_branches_are_counted_by_their_names() {
    let r: VerifyReport = serde_json::from_str(
        r#"{"schema_version": "verify-report-v1", "verdict": {"ok": true, "failed_conditions": []},
            "active_sessions": {"count": 0, "verified_count": 0}, "stages": [],
            "closed_branch_set_aside": [
              {"code": "C", "key_id": "k", "message": "x", "object_id": "o1", "object_type": "block", "ref_name": "heads/old"},
              {"code": "C", "key_id": "k", "message": "x", "object_id": "o2", "object_type": "block", "ref_name": "heads/old"},
              {"code": "C", "key_id": "k", "message": "y", "object_id": "o3", "object_type": "block", "ref_name": "heads/older"}]}"#,
    )
    .unwrap();
    assert_eq!(r.closed_branch_set_aside.len(), 3);
    assert_eq!(r.closed_branch_set_aside_branches(), 2);
}

#[test]
fn an_empty_or_absent_array_reads_as_nothing_set_aside() {
    for doc in [
        // 0.66.0 and later: present and empty
        r#"{"schema_version": "verify-report-v1", "verdict": {"ok": true, "failed_conditions": []},
            "active_sessions": {"count": 0, "verified_count": 0}, "stages": [], "closed_branch_set_aside": []}"#,
        // 0.60.0 to 0.65.0 (no longer supported): absent
        r#"{"schema_version": "verify-report-v1", "verdict": {"ok": true, "failed_conditions": []},
            "active_sessions": {"count": 0, "verified_count": 0}, "stages": []}"#,
    ] {
        let r: VerifyReport = serde_json::from_str(doc).unwrap();
        assert!(r.closed_branch_set_aside.is_empty());
        assert!(r.closed_branch_set_aside_notes().is_empty());
        assert_eq!(r.closed_branch_set_aside_branches(), 0);
    }
}

#[test]
fn an_item_that_lacks_a_string_field_is_kept_with_an_empty_one() {
    let r: VerifyReport = serde_json::from_str(
        r#"{"schema_version": "verify-report-v1", "verdict": {"ok": true, "failed_conditions": []},
            "active_sessions": {"count": 0, "verified_count": 0}, "stages": [],
            "closed_branch_set_aside": [{"object_type": "block"}]}"#,
    )
    .unwrap();
    assert_eq!(
        r.closed_branch_set_aside_notes(),
        [SetAsideNote {
            key_id: String::new(),
            ref_name: String::new(),
            message: String::new()
        }]
    );
    // an item with no name belongs to no branch that can be counted
    assert_eq!(r.closed_branch_set_aside_branches(), 0);
}
