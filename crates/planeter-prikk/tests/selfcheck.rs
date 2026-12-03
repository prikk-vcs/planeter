//! The start-up check of a sandbox (RFC 010 Amendment 3, B): what it makes of each way a `--version` can end. No `bwrap` is run
//! here, so nothing here skips; the real binary's refusals are `planeter/tests/sandbox_at_start.rs`.

use std::ffi::OsStr;
use std::process::Command;
use std::time::Duration;

use planeter_prikk::Sandbox;
use planeter_prikk::selfcheck::{self, DOCUMENT, SandboxFault};

fn sh(script: &str) -> Command {
    let mut c = Command::new("/bin/sh");
    c.args(["-c", script]);
    c
}

fn said(script: &str, deadline: Duration) -> String {
    selfcheck::run("prikk", sh(script), deadline)
        .expect_err(script)
        .said
}

const LONG: Duration = Duration::from_secs(20);

#[test]
fn success_is_the_only_pass() {
    assert_eq!(selfcheck::run("prikk", sh("echo ok"), LONG), Ok(()));
    assert_eq!(
        selfcheck::run("prikk", sh("echo noise >&2; exit 0"), LONG),
        Ok(())
    );
}

#[test]
fn a_failure_repeats_the_first_line_that_says_something() {
    assert_eq!(
        said("printf '\\n  bwrap: no  \\nmore\\n' >&2; exit 1", LONG),
        "bwrap: no"
    );
    let silent = said("exit 3", LONG);
    assert!(
        silent.starts_with("it ended with ") && silent.ends_with(" and said nothing"),
        "{silent}"
    );
}

#[test]
fn the_line_is_made_printable_and_is_not_endless() {
    assert_eq!(
        said("printf 'a\\033[2Jb\\tc\\n' >&2; exit 1", LONG),
        "a\\u{1b}[2Jb\\u{9}c"
    );
    let long = said("printf '%0400d\\n' 0 >&2; exit 1", LONG);
    assert_eq!(long.chars().count(), 301);
    assert!(long.ends_with('…'), "{long}");
}

#[test]
fn a_check_is_bounded_in_time_and_in_output() {
    assert_eq!(
        said("exec sleep 30", Duration::from_secs(1)),
        "it did not finish in 1 s"
    );
    assert_eq!(said("exec yes", LONG), "it printed more than 65536 bytes");
}

#[test]
fn a_program_that_cannot_be_started_is_named() {
    let fault = selfcheck::run("curl", Command::new("/nonexistent/bwrap"), LONG).unwrap_err();
    assert!(
        fault
            .said
            .starts_with("`/nonexistent/bwrap` cannot be started: "),
        "{fault}"
    );
}

#[test]
fn the_refusal_is_one_sentence_with_the_program_the_line_and_the_document() {
    let fault = SandboxFault {
        program: "prikk",
        said: "bwrap: no".to_owned(),
    };
    assert_eq!(
        fault.to_string(),
        format!(
            "the sandbox cannot run `prikk` (bwrap: no); what it needs is described in {DOCUMENT}"
        )
    );
    assert_eq!(
        DOCUMENT,
        "https://github.com/prikk-vcs/planeter/blob/main/docs/container.md"
    );
}

#[test]
fn prikks_check_runs_under_the_policy_it_is_given() {
    // The dev-only unconfined policy needs no bwrap: the builder, the ceiling's `prlimit` and the directory are the call's own.
    if !std::path::Path::new("/usr/bin/prlimit").is_file() {
        eprintln!("skipping: needs prlimit (util-linux)");
        return;
    }
    assert_eq!(
        selfcheck::prikk(&Sandbox::Unconfined, OsStr::new("/usr/bin/true")),
        Ok(())
    );
    assert_eq!(
        selfcheck::prikk(&Sandbox::Unconfined, OsStr::new("/usr/bin/false"))
            .unwrap_err()
            .program,
        "prikk"
    );
}
