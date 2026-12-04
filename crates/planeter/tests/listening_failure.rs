//! IS-98: the failure of a wait for a "listening" line names the exit status and the end of the server's log (`common/listening.rs`).
//! The "server" here is a shell that says a few lines and then ends, or stays.
#![cfg(unix)]

#[path = "common/listening.rs"]
#[allow(dead_code)]
mod listening;
#[path = "common/reaped.rs"]
#[allow(dead_code)]
mod reaped;

use std::process::{Command, Stdio};
use std::time::Duration;

use listening::{LISTENING, TAIL, lines_up_to, try_wait_for};
use reaped::Reaped;

fn shell(script: &str) -> Reaped {
    Reaped::spawn(
        Command::new("sh")
            .args(["-c", script])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped()),
    )
}

/// The failure of a wait that must fail, as the test would print it.
fn no_line(
    child: &mut Reaped,
    wanted: &str,
    within: Duration,
    each: impl FnMut(&str) + Send + 'static,
) -> String {
    match try_wait_for(child, wanted, within, each) {
        Ok(_) => panic!("the line came"),
        Err(why) => why.to_string(),
    }
}

#[test]
fn a_server_that_ends_without_listening_is_named_with_its_status_and_its_last_words() {
    let mut s = shell("echo opening >&2; echo 'planeter: cannot listen' >&2; exit 3");
    let why = no_line(&mut s, LISTENING, Duration::from_secs(30), |_| {});
    assert!(why.contains("it ended (exit status: 3)"), "{why}");
    assert!(why.contains("last 2 of 2 lines"), "{why}");
    assert!(
        why.ends_with("\n  opening\n  planeter: cannot listen"),
        "{why}"
    );
}

#[test]
fn only_the_end_of_a_long_log_is_shown() {
    let mut s = shell("i=0; while [ $i -lt 100 ]; do i=$((i+1)); echo line-$i >&2; done; exit 1");
    let why = no_line(&mut s, LISTENING, Duration::from_secs(30), |_| {});
    assert!(why.contains(&format!("last {TAIL} of 100 lines")), "{why}");
    assert!(
        why.contains("\n  line-61\n") && why.ends_with("\n  line-100"),
        "{why}"
    );
    assert!(!why.contains("line-60\n"), "{why}");
}

#[test]
fn a_server_that_stays_silent_is_said_to_be_running_and_is_stopped() {
    // `exec`: the process that stays is the child itself, so stopping it closes the pipe
    let mut s = shell("echo still-here >&2; exec sleep 60");
    let why = no_line(&mut s, LISTENING, Duration::from_millis(500), |_| {});
    assert!(why.contains("it was still running (stopped now)"), "{why}");
    assert!(why.contains("still-here"), "{why}");
    assert!(s.try_wait().unwrap().is_some(), "the silent server is gone");
}

#[test]
fn the_line_that_comes_ends_the_wait_with_the_lines_up_to_it() {
    let mut s = shell("echo first >&2; echo 'planeter listening on x' >&2; echo after >&2");
    let lines = lines_up_to(&mut s, LISTENING, Duration::from_secs(30));
    assert_eq!(lines, ["first", "planeter listening on x"]);
}
