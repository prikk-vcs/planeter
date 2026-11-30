//! prikk 0.60.0 (RFC 172, design D; ledger PK-96): history received under a key the repository has not adopted is reported in
//! `verify-report-v1`'s **`received_unadopted[]`** and `verify` **exits 0** on it. On 0.58.0 and 0.59.0 the same repository failed the
//! verdict with a `publication-trust` condition (exit 1) and the report has no such array.
//!
//! The fixtures are **real documents**: `verify --format json` of one repository (made by importing, without adopting, the archive of another
//! maintainer who signs with another key), once by the released prikk 0.60.0 and once by the released prikk 0.58.0.

use std::path::Path;

use planeter_prikk::model::{PUBLICATION_TRUST_CONDITION, ReceivedUnadoptedNote, VerifyReport};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

#[test]
fn the_real_0_60_0_report_parses_and_its_items_are_kept() {
    let r: VerifyReport =
        serde_json::from_str(&fixture("verify-0.60.0-received-unadopted.json")).unwrap();
    // prikk says the verification passed: it did not fail, and the history is not verified
    assert!(r.verdict.ok && r.verdict.failed_conditions.is_empty());
    assert!(
        r.publication_trust_issues.is_empty(),
        "never an item of publication_trust_issues"
    );
    // two items: the block and the ref-state the received ref consists of, both under the one key
    assert_eq!(r.received_unadopted.len(), 2);
    let kinds: Vec<&str> = r
        .received_unadopted
        .iter()
        .map(|i| i["object_type"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["block", "ref-state"]);
    for i in &r.received_unadopted {
        assert_eq!(i["code"], "PRIKK-TRUST-RECEIVED-UNADOPTED");
        assert_eq!(i["object_id"].as_str().unwrap().len(), 64);
    }
    // what a page may show: the key id and prikk's own sentence, as they came
    let notes = r.received_unadopted_notes();
    assert_eq!(notes.len(), 2);
    for n in &notes {
        assert_eq!(n.key_id, "ed25519-556028638114dea3");
        assert!(
            n.message.contains("is not verified")
                && n.message.contains("prikk trust maintainer add"),
            "{}",
            n.message
        );
    }
    assert_eq!(
        notes[0],
        ReceivedUnadoptedNote {
            key_id: "ed25519-556028638114dea3".into(),
            message: r.received_unadopted[0]["message"].as_str().unwrap().into(),
        }
    );
}

#[test]
fn the_real_0_58_0_report_of_the_same_repository_fails_the_verdict_and_has_no_array() {
    let r: VerifyReport =
        serde_json::from_str(&fixture("verify-0.58.0-received-unadopted.json")).unwrap();
    assert!(!r.verdict.ok);
    assert_eq!(
        r.verdict.failed_conditions[0].id,
        PUBLICATION_TRUST_CONDITION
    );
    assert!(
        r.received_unadopted.is_empty(),
        "absent on 0.58.0: empty (it said so by failing)"
    );
    assert!(r.received_unadopted_notes().is_empty());
}

#[test]
fn creation_reads_the_two_versions_the_same_way() {
    let new: VerifyReport =
        serde_json::from_str(&fixture("verify-0.60.0-received-unadopted.json")).unwrap();
    let old: VerifyReport =
        serde_json::from_str(&fixture("verify-0.58.0-received-unadopted.json")).unwrap();
    // what a person saw on 0.58.0: not verified, with the `publication-trust` condition ...
    assert!(!old.verified_for_creation());
    assert_eq!(
        old.failure_ids_for_creation(),
        [PUBLICATION_TRUST_CONDITION]
    );
    // ... is what 0.60.0's `received_unadopted` gives, though its verdict is ok
    assert!(!new.verified_for_creation());
    assert_eq!(
        new.failure_ids_for_creation(),
        [PUBLICATION_TRUST_CONDITION]
    );
}

#[test]
fn a_clean_report_stays_verified_and_names_nothing_on_either_version() {
    // 0.60.0: the array is present and empty
    let r: VerifyReport = serde_json::from_str(
        r#"{"schema_version": "verify-report-v1", "verdict": {"ok": true, "failed_conditions": []},
            "active_sessions": {"count": 0, "verified_count": 0}, "stages": [], "received_unadopted": []}"#,
    )
    .unwrap();
    assert!(r.verified_for_creation() && r.failure_ids_for_creation().is_empty());
    // 0.58.0 and 0.59.0: the array is absent
    let r: VerifyReport = serde_json::from_str(
        r#"{"schema_version": "verify-report-v1", "verdict": {"ok": true, "failed_conditions": []},
            "active_sessions": {"count": 0, "verified_count": 0}, "stages": []}"#,
    )
    .unwrap();
    assert!(r.received_unadopted.is_empty());
    assert!(r.verified_for_creation() && r.failure_ids_for_creation().is_empty());
}

#[test]
fn a_failed_verdict_keeps_its_own_conditions_and_the_array_adds_publication_trust_only_once() {
    let r: VerifyReport = serde_json::from_str(
        r#"{"schema_version": "verify-report-v1",
            "verdict": {"ok": false, "failed_conditions": [{"id": "stage-failure", "message": "m"}, {"id": "publication-trust", "message": "p"}]},
            "active_sessions": {"count": 0, "verified_count": 0}, "stages": [],
            "received_unadopted": [{"code": "C", "key_id": "k", "message": "x", "object_id": "o", "object_type": "block"}]}"#,
    )
    .unwrap();
    assert!(!r.verified_for_creation());
    assert_eq!(
        r.failure_ids_for_creation(),
        ["stage-failure", "publication-trust"]
    );
    // an item that lacks a string field is kept, with an empty one
    let r: VerifyReport = serde_json::from_str(
        r#"{"schema_version": "verify-report-v1", "verdict": {"ok": true, "failed_conditions": []},
            "active_sessions": {"count": 0, "verified_count": 0}, "stages": [],
            "received_unadopted": [{"object_type": "block"}]}"#,
    )
    .unwrap();
    assert_eq!(
        r.received_unadopted_notes(),
        [ReceivedUnadoptedNote {
            key_id: String::new(),
            message: String::new()
        }]
    );
    assert!(!r.verified_for_creation());
}
