//! D-260 / D-262: what recovery makes of an incomplete end of a container, read from the **exact `doctor` text of prikk 0.72.0** (captured from the real binary
//! by `.git-exclude/review-requests/prikk-0-72-0-torn-containers-logs/scripts/n2_*.py`; the repository's path is replaced):
//!
//! * an incomplete end of an **object** container (`PRIKK-DOCTOR-OBJECT-CONTAINER-TRAILING-PARTIAL`: "no automated repair"; prikk's answer is that readers
//!   step over it and a repair is not needed) is a remnant: **neither a blocker nor a repair**; so is the same end once a later write has appended behind it
//!   (`PRIKK-DOCTOR-OBJECT-INTERRUPTED-APPEND`: "no repair is required"); **for no other code**;
//! * everything about the ref log (and the received index, the pointer index, the WAL) stays as it was: `--repair-tails` alone is allowed, anything beside
//!   it that names another repair or sends the reader to another prikk command (`ref complete`, which signs) makes the plan a refusal.

use planeter_prikk::maintenance::{
    OBJECT_CONTAINER_REMNANT_CODES, OBJECT_CONTAINER_TRAILING_PARTIAL_CODE,
    OBJECT_INTERRUPTED_APPEND_CODE, Repair, RepairPlan, parse_doctor_output,
};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

/// The diagnostic lines (with their recommendation lines) of a fixture, to build a report of two real ones.
fn diagnostics_of(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        if line.starts_with("warning [")
            || line.starts_with("error [")
            || line.starts_with("info [")
        {
            out.push(line.to_owned());
        } else if let (true, Some(last)) = (line.starts_with("  recommendation:"), out.last_mut()) {
            last.push('\n');
            last.push_str(line);
        }
    }
    out
}

/// A report made of real diagnostics (each exactly as prikk printed it) and the summary that counts them.
fn report_of(parts: &[String]) -> String {
    let count = |p: &str| parts.iter().filter(|d| d.starts_with(p)).count();
    format!(
        "doctor repository: /srv/repo/.prikk\n{}\nissue summary: errors={}, warnings={}, info={}\n",
        parts.join("\n"),
        count("error ["),
        count("warning ["),
        count("info [")
    )
}

fn only(text: &str, code: &str) -> String {
    diagnostics_of(text)
        .into_iter()
        .find(|d| d.contains(&format!("[{code}]")))
        .unwrap_or_else(|| panic!("no {code} in the fixture"))
}

#[test]
fn an_incomplete_end_of_an_object_container_alone_is_a_remnant_recovery_goes_past() {
    let r = parse_doctor_output(&fixture("doctor-0.72.0-object-container-tail.txt")).unwrap();
    assert_eq!((r.errors, r.warnings), (0, 1));
    let d = r
        .diagnostics
        .iter()
        .find(|d| d.code == OBJECT_CONTAINER_TRAILING_PARTIAL_CODE)
        .expect("the finding");
    assert!(d.named_flags().is_empty(), "it names no repair: {d:?}");
    assert!(d.is_object_container_remnant() && d.is_note());
    assert_eq!(r.object_container_remnants(), 1);
    assert!(r.is_clean_for_recovery(), "{r:?}");
    // as `info` is: neither a blocker nor a repair
    assert_eq!(r.repair_plan(), RepairPlan::Nothing);
    assert!(r.named_repairs().is_empty());
}

#[test]
fn the_remnant_beside_a_finding_about_the_ref_log_is_refused_as_before() {
    // the remnant and, exactly as prikk printed them, the ref log's incomplete end with no pointer lead (an error that names `--rebuild-pointer-index`)
    let ref_log = fixture("doctor-0.72.0-ref-log-incomplete-no-pointer-lead.txt");
    let mut parts = vec![only(
        &fixture("doctor-0.72.0-object-container-tail.txt"),
        OBJECT_CONTAINER_TRAILING_PARTIAL_CODE,
    )];
    parts.extend(diagnostics_of(&ref_log));
    let r = parse_doctor_output(&report_of(&parts)).unwrap();
    assert!(!r.is_clean_for_recovery());
    // (the error's own text names `--rebuild-pointer-index` and sends the reader to `prikk setup <new-dir>`: either is a person's)
    assert!(
        matches!(r.repair_plan(), RepairPlan::Refused(_)),
        "{:?}",
        r.repair_plan()
    );
    // and the same without the remnant
    let alone = parse_doctor_output(&ref_log).unwrap();
    assert_eq!(alone.repair_plan(), r.repair_plan());
}

#[test]
fn the_remnant_beside_the_incomplete_ref_log_end_that_names_only_repair_tails_is_that_repair_as_before()
 {
    let tail = fixture("doctor-0.72.0-ref-log-tail-alone.txt");
    let alone = parse_doctor_output(&tail).unwrap();
    assert_eq!(
        alone.repair_plan(),
        RepairPlan::Allowed(vec![Repair::Tails])
    );
    let mut parts = vec![only(
        &fixture("doctor-0.72.0-object-container-tail.txt"),
        OBJECT_CONTAINER_TRAILING_PARTIAL_CODE,
    )];
    parts.extend(
        diagnostics_of(&tail)
            .into_iter()
            .filter(|d| d.starts_with("warning [")),
    );
    let both = parse_doctor_output(&report_of(&parts)).unwrap();
    assert!(!both.is_clean_for_recovery());
    assert_eq!(both.repair_plan(), RepairPlan::Allowed(vec![Repair::Tails]));
    assert_eq!(both.named_repairs(), vec!["--repair-tails".to_owned()]);
}

#[test]
fn a_ref_log_end_that_also_names_ref_complete_is_refused_run_neither() {
    // the state prikk describes: `verify` names the incomplete end (`--repair-tails`) and `ref complete` (an error: the pointer leads the log)
    let both =
        parse_doctor_output(&fixture("doctor-0.72.0-ref-log-pointer-leads-log.txt")).unwrap();
    assert_eq!((both.errors, both.warnings), (1, 1));
    match both.repair_plan() {
        RepairPlan::Refused(why) => {
            assert!(why.contains("`prikk ref complete heads/main`"), "{why}");
            assert!(why.contains("PRIKK-VERIFY-REF-POINTER-LEADS-LOG"), "{why}");
        }
        other => panic!("{other:?}"),
    }
    // the `--repair-tails` warning of it, read alone, is still the allowed repair
    let tail = parse_doctor_output(&report_of(
        &diagnostics_of(&fixture("doctor-0.72.0-ref-log-pointer-leads-log.txt"))
            .into_iter()
            .filter(|d| d.starts_with("warning ["))
            .collect::<Vec<_>>(),
    ))
    .unwrap();
    assert_eq!(tail.repair_plan(), RepairPlan::Allowed(vec![Repair::Tails]));
}

#[test]
fn one_diagnostic_that_names_both_repair_tails_and_ref_complete_is_refused_not_run_as_the_repair() {
    // not a state prikk prints today: the old reading ran `--repair-tails` here, because it saw only a flag
    let text = "doctor repository: /srv/repo/.prikk\n\
        warning [PRIKK-DOCTOR-APPENDED-FILE-TRAILING-PARTIAL]: ref log has 1 trailing byte(s) at offset 394 that look like an incomplete final record\n  \
        recommendation: run `prikk doctor --repair-tails` to truncate the incomplete bytes, or `prikk ref complete heads/main` (it signs)\n\
        issue summary: errors=0, warnings=1, info=0\n";
    let r = parse_doctor_output(text).unwrap();
    assert_eq!(
        r.diagnostics[0].named_flags(),
        vec!["--repair-tails".to_owned()]
    );
    match r.repair_plan() {
        RepairPlan::Refused(why) => {
            assert!(why.contains("`prikk ref complete heads/main`"), "{why}")
        }
        other => panic!("{other:?}"),
    }
    // a command of another verb that is not `ref complete` is the same: a person's
    let other = text.replace(
        "prikk ref complete heads/main",
        "prikk seal --allow-no-audit",
    );
    assert!(matches!(
        parse_doctor_output(&other).unwrap().repair_plan(),
        RepairPlan::Refused(w) if w.contains("`prikk seal --allow-no-audit`")
    ));
}

#[test]
fn only_that_one_code_is_a_remnant_any_other_container_or_shape_is_not() {
    // (synthetic: the family of codes is closed to the one the real text above carries)
    let make = |severity: &str, code: &str, recommendation: &str| {
        format!(
            "doctor repository: /srv/repo/.prikk\n{severity} [{code}]: x container has 5 trailing byte(s) that look like an incomplete final record\n  recommendation: {recommendation}\nissue summary: errors={}, warnings={}, info=0\n",
            u8::from(severity == "error"),
            u8::from(severity == "warning")
        )
    };
    // the right code
    assert!(
        parse_doctor_output(&make(
            "warning",
            "PRIKK-DOCTOR-OBJECT-CONTAINER-TRAILING-PARTIAL",
            "no automated repair"
        ))
        .unwrap()
        .is_clean_for_recovery()
    );
    // other containers' codes with the same shape, and a code that only ends the same way
    for code in [
        "PRIKK-DOCTOR-WAL-TRAILING-PARTIAL",
        "PRIKK-DOCTOR-RECEIVED-INDEX-TRAILING-PARTIAL",
        "PRIKK-DOCTOR-POINTER-INDEX-TRAILING-PARTIAL",
        "PRIKK-DOCTOR-APPENDED-FILE-TRAILING-PARTIAL",
    ] {
        let r = parse_doctor_output(&make("warning", code, "no automated repair")).unwrap();
        assert!(!r.is_clean_for_recovery(), "{code}");
        assert!(
            matches!(r.repair_plan(), RepairPlan::Refused(w) if w.contains("names no repair")),
            "{code}"
        );
    }
    // the right code as an error, or naming a repair we do not run: not a remnant either
    let as_error = parse_doctor_output(&make(
        "error",
        "PRIKK-DOCTOR-OBJECT-CONTAINER-TRAILING-PARTIAL",
        "no automated repair",
    ))
    .unwrap();
    assert!(!as_error.is_clean_for_recovery());
    let with_repair = parse_doctor_output(&make(
        "warning",
        "PRIKK-DOCTOR-OBJECT-CONTAINER-TRAILING-PARTIAL",
        "run `prikk doctor --rebuild-pointer-index`",
    ))
    .unwrap();
    assert!(!with_repair.is_clean_for_recovery());
    assert!(matches!(with_repair.repair_plan(), RepairPlan::Refused(_)));
}

// ---- F2: the second code, after a later write has appended behind the incomplete record

#[test]
fn the_interrupted_append_after_the_resend_is_a_remnant_on_the_same_terms() {
    // the real `doctor` text of a repository stopped inside a record and then written to again (the resend), prikk 0.72.0
    let r = parse_doctor_output(&fixture(
        "doctor-0.72.0-object-container-interrupted-append.txt",
    ))
    .unwrap();
    assert_eq!((r.errors, r.warnings), (0, 1));
    let d = r
        .diagnostics
        .iter()
        .find(|d| d.code == OBJECT_INTERRUPTED_APPEND_CODE)
        .expect("the finding");
    assert!(d.named_flags().is_empty(), "it names no repair: {d:?}");
    assert!(d.is_object_container_remnant() && d.is_note());
    assert_eq!(r.object_container_remnants(), 1);
    assert!(r.is_clean_for_recovery(), "{r:?}");
    assert_eq!(r.repair_plan(), RepairPlan::Nothing);
    assert!(r.named_repairs().is_empty());
}

#[test]
fn the_interrupted_append_beside_a_ref_log_finding_is_refused_as_before() {
    let ref_log = fixture("doctor-0.72.0-ref-log-pointer-leads-log.txt");
    let mut parts = vec![only(
        &fixture("doctor-0.72.0-object-container-interrupted-append.txt"),
        OBJECT_INTERRUPTED_APPEND_CODE,
    )];
    parts.extend(diagnostics_of(&ref_log));
    let r = parse_doctor_output(&report_of(&parts)).unwrap();
    assert!(!r.is_clean_for_recovery());
    assert!(
        matches!(r.repair_plan(), RepairPlan::Refused(w) if w.contains("ref complete")),
        "{:?}",
        r.repair_plan()
    );
    // beside the `--repair-tails`-only warning: that repair, as before
    let tail = fixture("doctor-0.72.0-ref-log-tail-alone.txt");
    let mut parts = vec![only(
        &fixture("doctor-0.72.0-object-container-interrupted-append.txt"),
        OBJECT_INTERRUPTED_APPEND_CODE,
    )];
    parts.extend(
        diagnostics_of(&tail)
            .into_iter()
            .filter(|d| d.starts_with("warning [")),
    );
    let both = parse_doctor_output(&report_of(&parts)).unwrap();
    assert_eq!(both.repair_plan(), RepairPlan::Allowed(vec![Repair::Tails]));
}

#[test]
fn the_two_codes_are_exactly_two_and_a_code_that_only_resembles_them_is_not_a_remnant() {
    assert_eq!(
        OBJECT_CONTAINER_REMNANT_CODES,
        [
            "PRIKK-DOCTOR-OBJECT-CONTAINER-TRAILING-PARTIAL",
            "PRIKK-DOCTOR-OBJECT-INTERRUPTED-APPEND"
        ]
    );
    let make = |severity: &str, code: &str, recommendation: &str| {
        format!(
            "doctor repository: /srv/repo/.prikk\n{severity} [{code}]: x frame that does not parse\n  recommendation: {recommendation}\nissue summary: errors={}, warnings={}, info=0\n",
            u8::from(severity == "error"),
            u8::from(severity == "warning")
        )
    };
    for code in OBJECT_CONTAINER_REMNANT_CODES {
        assert!(
            parse_doctor_output(&make("warning", code, "no repair is required"))
                .unwrap()
                .is_clean_for_recovery(),
            "{code}"
        );
        // an error of the code, or a warning that names a repair: read as before
        assert!(
            !parse_doctor_output(&make("error", code, "no repair is required"))
                .unwrap()
                .is_clean_for_recovery(),
            "{code} as an error"
        );
        let named =
            parse_doctor_output(&make("warning", code, "run `prikk doctor --repair-tails`"))
                .unwrap();
        assert!(!named.is_clean_for_recovery(), "{code} naming a flag");
    }
    // codes that contain the same words, or end in an append: not remnants
    for code in [
        "PRIKK-DOCTOR-APPENDED-FILE-TRAILING-PARTIAL",
        "PRIKK-DOCTOR-WAL-INTERRUPTED-APPEND",
        "PRIKK-DOCTOR-REF-LOG-INTERRUPTED-APPEND",
        "PRIKK-DOCTOR-OBJECT-INTERRUPTED-APPEND-X",
        "PRIKK-DOCTOR-INTERRUPTED-APPEND",
    ] {
        let r = parse_doctor_output(&make("warning", code, "no repair is required")).unwrap();
        assert!(!r.is_clean_for_recovery(), "{code}");
    }
}
