//! The read model of prikk 0.66.0's `closed_branch_set_aside[]` (IS-115): what `VerifyView` makes of the real document, and that with nothing set
//! aside the JSON is byte-identical to what it was (the three fields are absent), as for `received_unadopted`.

use planeter_core::read::VerifyView;
use planeter_prikk::model::VerifyReport;

fn report(name: &str) -> VerifyReport {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../planeter-prikk/tests/fixtures")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn the_real_document_gives_a_listed_view_that_keeps_the_verdict_and_the_badge() {
    let v = VerifyView::from_verify(&report("verify-0.68.0-closed-branch-set-aside.json"));
    assert!(v.ok && v.failed_conditions.is_empty());
    // the badge is prikk's: every stage evaluated and the verdict ok
    assert_eq!(v.assurance(), planeter_core::read::Assurance::PrikkVerified);
    assert_eq!(v.closed_branch_set_aside.len(), 6);
    assert_eq!(v.closed_branch_set_aside_total, 6);
    assert_eq!(v.closed_branch_set_aside_branches, 1);
    assert!(v.received_unadopted.is_empty());
    assert!(
        v.closed_branch_set_aside
            .iter()
            .all(|i| i.ref_name == "heads/old" && i.message.contains("set aside"))
    );
    let j = serde_json::to_value(&v).unwrap();
    assert_eq!(j["closed_branch_set_aside_branches"], 1);
    assert_eq!(j["ok"], true);
}

#[test]
fn a_long_list_is_cut_at_the_same_number_as_the_received_ones_and_the_total_is_kept() {
    let n = planeter_prikk::findings::RECEIVED_UNADOPTED_LISTED_MAX + 5;
    let items: Vec<String> = (0..n)
        .map(|i| {
            format!(
                r#"{{"code": "C", "key_id": "k", "message": "m{i}", "object_id": "o{i}", "object_type": "block", "ref_name": "heads/old{}"}}"#,
                i % 3
            )
        })
        .collect();
    let doc = format!(
        r#"{{"schema_version": "verify-report-v1", "verdict": {{"ok": true, "failed_conditions": []}},
            "active_sessions": {{"count": 0, "verified_count": 0}}, "stages": [], "closed_branch_set_aside": [{}]}}"#,
        items.join(",")
    );
    let v = VerifyView::from_verify(&serde_json::from_str(&doc).unwrap());
    assert_eq!(
        v.closed_branch_set_aside.len(),
        planeter_prikk::findings::RECEIVED_UNADOPTED_LISTED_MAX
    );
    assert_eq!(v.closed_branch_set_aside_total, n as u64);
    assert_eq!(v.closed_branch_set_aside_branches, 3);
}

#[test]
fn with_nothing_set_aside_the_document_has_none_of_the_three_fields() {
    // the real 0.60.0 report has none (it was made before the array existed); an empty one reads the same
    let v = VerifyView::from_verify(&report("verify-0.60.0-received-unadopted.json"));
    let j = serde_json::to_string(&v).unwrap();
    assert!(!j.contains("closed_branch_set_aside"), "{j}");
    // and the received ones do not show up in the other list
    assert!(v.closed_branch_set_aside.is_empty());
    assert_eq!(v.closed_branch_set_aside_total, 0);
    assert_eq!(v.closed_branch_set_aside_branches, 0);
}
