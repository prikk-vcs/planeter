//! prikk 0.60.0 promises the id `lock-conflict` in the `refusal-v1` document it prints on stdout when it refuses (`details: {holder_pid}` when it
//! read a pid); its prose is not promised. The driver takes **the id or the words "lock conflict" on stderr**: the words cover a call that prints no
//! document, and `archive import`, which answers `refused` up to prikk 0.63.0. One test per source, with a stand-in `prikk` that prints what prikk
//! prints in each case.
//! (prikk prints the document only for a call that asks for JSON; the driver's text-form `sync accept` therefore still reads the words, on 0.60.0 too.)

use std::path::{Path, PathBuf};

use planeter_prikk::{PrikkError, PrikkRepo, cli::CliPrikkRepo};

fn standin(name: &str, script_body: &str) -> (PathBuf, PathBuf) {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("lock-conflict-id-{name}"));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let bin = base.join("prikk");
    std::fs::write(&bin, format!("#!/bin/sh\n{script_body}\n")).unwrap();
    let st = std::process::Command::new("chmod")
        .arg("+x")
        .arg(&bin)
        .status()
        .unwrap();
    assert!(st.success());
    (base, bin)
}

fn failure(name: &str, script_body: &str) -> PrikkError {
    let (base, bin) = standin(name, script_body);
    // `sync accept` of a file that need not exist: the stand-in answers whatever it is asked
    CliPrikkRepo::with_binary(&base, &bin)
        .with_sandbox(planeter_prikk::Sandbox::Unconfined)
        .sync_accept(Path::new("/x"))
        .expect_err("the stand-in refuses")
}

const DOC_LOCK: &str = r#"printf '%s\n' '{"schema_version": "refusal-v1", "command": "sync-accept", "refusal": "lock-conflict", "reason": null, "message": "m", "details": {"holder_pid": 4242}}'"#;

#[test]
fn the_id_in_the_document_is_a_lock_conflict_though_the_words_are_not_there() {
    // 0.60.0: the document on stdout, and prose that does not say "lock conflict"
    let e = failure(
        "id",
        &format!(
            "{DOC_LOCK}\necho 'error: the repository is in use by another process' >&2\nexit 1"
        ),
    );
    match &e {
        PrikkError::Command {
            code,
            refusal,
            stderr,
            ..
        } => {
            assert_eq!(*code, Some(1));
            assert_eq!(refusal.as_deref(), Some("lock-conflict"));
            assert!(!stderr.contains("lock conflict"));
        }
        other => panic!("{other:?}"),
    }
    assert!(e.is_lock_conflict());
}

/// IS-104: **what `archive import` answers over a held lock from prikk 0.60.0 to 0.63.0** (measured on 0.63.0): the id is `refused`, and only the
/// words say it is the lock. It is a lock conflict all the same; reading the id alone, or the words only where there is no document, would call it
/// a refusal of the archive.
#[test]
fn a_refused_document_whose_words_say_lock_conflict_is_a_lock_conflict() {
    let (base, bin) = standin(
        "refused-words",
        r#"printf '%s\n' '{"schema_version": "refusal-v1", "command": "archive-import", "refusal": "refused", "reason": null, "message": "lock conflict: container:object-store lock already exists: /x -- its holder, pid 4242, appears to be running", "details": null}'
echo 'error: lock conflict: container:object-store lock already exists: /x -- its holder, pid 4242, appears to be running' >&2
exit 1"#,
    );
    let e = CliPrikkRepo::with_binary(&base, &bin)
        .with_sandbox(planeter_prikk::Sandbox::Unconfined)
        .archive_import(Path::new("/x"), false)
        .expect_err("the stand-in refuses");
    match &e {
        PrikkError::Command { refusal, .. } => assert_eq!(refusal.as_deref(), Some("refused")),
        other => panic!("{other:?}"),
    }
    assert!(e.is_lock_conflict());
}

#[test]
fn without_a_document_the_words_on_stderr_are_the_fallback() {
    // the text-form `sync accept` (every prikk version, 0.60.0 included): nothing on stdout
    let e = failure(
        "words",
        "echo 'error: lock conflict: container:object-store lock already exists: /x' >&2\nexit 1",
    );
    match &e {
        PrikkError::Command { refusal, .. } => assert_eq!(*refusal, None),
        other => panic!("{other:?}"),
    }
    assert!(e.is_lock_conflict());
}

#[test]
fn another_refusal_is_not_a_lock_conflict() {
    // a document with another id, and prose that does not say it
    let e = failure(
        "other",
        r#"printf '%s\n' '{"schema_version": "refusal-v1", "command": "sync-accept", "refusal": "input-not-found", "reason": null, "message": "m", "details": null}'
echo 'error: failed to open sync exchange artifact' >&2
exit 1"#,
    );
    match &e {
        PrikkError::Command { refusal, .. } => {
            assert_eq!(refusal.as_deref(), Some("input-not-found"))
        }
        other => panic!("{other:?}"),
    }
    assert!(!e.is_lock_conflict());
    // no document and no words
    assert!(!failure("plain", "echo 'error: damaged' >&2\nexit 1").is_lock_conflict());
}

#[test]
fn only_an_exit_status_of_one_is_a_refusal_and_only_a_refusal_document_carries_an_id() {
    // the id on an exit 2 (a usage error) is not a refusal of the repository's lock
    assert!(
        !failure(
            "exit2",
            &format!("{DOC_LOCK}\necho 'error: usage' >&2\nexit 2"),
        )
        .is_lock_conflict()
    );
    // another schema, or an id that is not a short kebab-case word, is not an id
    for (name, doc) in [
        (
            "schema",
            r#"{"schema_version": "extract-report-v1", "refusal": "lock-conflict"}"#,
        ),
        (
            "shape",
            r#"{"schema_version": "refusal-v1", "refusal": "Lock Conflict!"}"#,
        ),
        ("notjson", "lock-conflict"),
    ] {
        let e = failure(
            name,
            &format!("printf '%s\\n' '{doc}'\necho 'error: x' >&2\nexit 1"),
        );
        match &e {
            PrikkError::Command { refusal, .. } => assert_eq!(*refusal, None, "{name}"),
            other => panic!("{other:?}"),
        }
        assert!(!e.is_lock_conflict(), "{name}");
    }
}
