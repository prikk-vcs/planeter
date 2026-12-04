//! The server proves its sandbox before it listens (RFC 010 Amendment 3, B; IS-87), shown with the real binary: each refusal, and the
//! pass. The refusals use stand-ins on the server's `PATH` and so run anywhere `prlimit` does; the last two go through the real
//! `bwrap` and ask the sandbox gate.

#[path = "../../planeter-prikk/tests/common/sandbox_gate.rs"]
mod sandbox_gate;
#[path = "common/stand_in_bwrap.rs"]
mod stand_in_bwrap;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const DOCUMENT: &str = "https://github.com/prikk-vcs/planeter/blob/main/docs/container.md";
const GOOD_PRIKK: &str = "echo 'prikk 0.63.0'";

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("atstart-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    dir
}

fn prlimit() -> Option<PathBuf> {
    ["/usr/bin/prlimit", "/bin/prlimit"]
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
}

macro_rules! need_prlimit {
    () => {
        let Some(prlimit) = prlimit() else {
            eprintln!("skipping: needs prlimit (util-linux)");
            return;
        };
        let _ = &prlimit;
    };
}

/// An executable `/bin/sh` script in the case's `bin`.
fn script(dir: &Path, name: &str, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("bin").join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    for _ in 0..200 {
        match Command::new(&path).arg("--version").output() {
            Err(e) if e.raw_os_error() == Some(26) => std::thread::sleep(Duration::from_millis(10)),
            Err(e) => panic!("{e}"),
            Ok(_) => break,
        }
    }
}

/// `PATH` for a case with nothing from the machine but `prlimit`: whatever else the server finds, the case put there.
fn only_ours(dir: &Path) -> String {
    let link = dir.join("bin/prlimit");
    std::os::unix::fs::symlink(prlimit().unwrap(), link).unwrap();
    dir.join("bin").display().to_string()
}

/// Start the server with `path` as its `PATH`; the lines it printed until it exited or said it was listening, and its exit code
/// (`None`: it was listening, and is killed).
fn start(dir: &Path, path: &str, provider: bool) -> (Vec<String>, Option<i32>) {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut command = Command::new(env!("CARGO_BIN_EXE_planeter"));
    command
        .env_clear()
        .env("PATH", path)
        .env("PLANETER_ADDR", format!("127.0.0.1:{port}"))
        .env("PLANETER_REPOS_ROOT", dir.join("repos"))
        .env("PLANETER_DB", dir.join("db.sqlite"))
        .env("PLANETER_CONTENT_ORIGIN", "https://raw.invalid")
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if provider {
        command
            .env("PLANETER_OIDC_ISSUER", "https://idp.invalid")
            .env("PLANETER_OIDC_CLIENT_ID", "planeter")
            .env(
                "PLANETER_OIDC_REDIRECT_URI",
                "https://forge.invalid/login/oidc/callback",
            );
    }
    let mut child = command.spawn().expect("spawn planeter");
    let stderr = child.stderr.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut lines: Vec<String> = Vec::new();
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(line) => {
                let up = line.starts_with("planeter listening on ");
                lines.push(line);
                if up {
                    let _ = child.kill();
                    let _ = child.wait();
                    return (lines, None);
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                let status = child.wait().unwrap();
                return (lines, Some(status.code().expect("exit code")));
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        }
        assert!(
            Instant::now() < end,
            "neither exited nor listening: {lines:?}"
        );
    }
}

fn refused(dir: &Path, outcome: (Vec<String>, Option<i32>), program: &str, said: &str) {
    let (lines, code) = outcome;
    assert_eq!(code, Some(1), "{lines:?}");
    assert_eq!(
        lines,
        vec![format!(
            "planeter: refusing to start: the sandbox cannot run `{program}` ({said}); what it needs is described in {DOCUMENT}"
        )],
        "one sentence, nothing else, no 'listening'"
    );
    assert!(
        !dir.join("db.sqlite").exists() && !dir.join("db.sqlite.lock").exists(),
        "nothing was opened or left behind"
    );
}

#[test]
fn without_bwrap_the_server_does_not_start_and_says_what_is_missing() {
    need_prlimit!();
    let dir = scratch("no-bwrap");
    script(&dir, "prikk", GOOD_PRIKK);
    let path = only_ours(&dir);
    let (lines, code) = start(&dir, &path, false);
    assert_eq!(code, Some(1), "{lines:?}");
    assert_eq!(lines.len(), 1, "{lines:?}");
    // The words are prlimit's own, which is what stands in front of bwrap in a call.
    assert!(
        lines[0].starts_with("planeter: refusing to start: the sandbox cannot run `prikk` (")
            && lines[0].contains("bwrap")
            && lines[0].ends_with(DOCUMENT),
        "{lines:?}"
    );
    assert!(!dir.join("db.sqlite").exists());
}

#[test]
fn a_bwrap_that_cannot_run_prikk_is_a_refusal_with_its_first_line_made_printable() {
    need_prlimit!();
    let dir = scratch("broken");
    script(&dir, "prikk", GOOD_PRIKK);
    script(
        &dir,
        "bwrap",
        "printf 'bwrap: execvp \\033[31mprikk: No such file or directory\\r\\nand a second line\\n' >&2; exit 1",
    );
    let path = only_ours(&dir);
    refused(
        &dir,
        start(&dir, &path, false),
        "prikk",
        "bwrap: execvp \\u{1b}[31mprikk: No such file or directory",
    );
}

#[test]
fn a_missing_prikk_is_not_checked_and_the_server_starts_as_before() {
    need_prlimit!();
    let dir = scratch("no-prikk");
    script(
        &dir,
        "bwrap",
        "echo 'bwrap: nothing works here' >&2; exit 1",
    );
    let path = only_ours(&dir);
    let (lines, code) = start(&dir, &path, false);
    assert_eq!(code, None, "{lines:?}");

    // In any language: `prlimit` translates the sentence by which a missing program is known (a Japanese host was refused here).
    // This one speaks English only when asked for the C locale, as the real one does where it has a translation.
    std::fs::remove_file(dir.join("bin/prlimit")).unwrap();
    script(
        &dir,
        "prlimit",
        "while [ \"$#\" -gt 0 ] && [ \"$1\" != -- ]; do shift; done
[ \"$#\" -gt 0 ] || exit 0
shift
command -v \"$1\" > /dev/null && exec \"$@\"
if [ \"$LC_ALL\" = C ]; then echo \"prlimit: failed to execute $1: No such file or directory\" >&2
else echo \"prlimit: $1 の実行に失敗しました\" >&2; fi
exit 127",
    );
    let (lines, code) = start(&dir, &path, false);
    assert_eq!(code, None, "{lines:?}");
}

#[test]
fn with_a_sign_in_provider_curl_is_proved_too() {
    need_prlimit!();
    // A bwrap that runs everything but curl.
    let only_curl_fails = "for a in \"$@\"; do [ \"$a\" = curl ] && { echo 'bwrap: execvp curl: No such file or directory' >&2; exit 1; }; done
while [ \"$#\" -gt 0 ]; do [ \"$1\" = -- ] && { shift; exec \"$@\"; }; shift; done
exit 1";
    let dir = scratch("curl");
    script(&dir, "prikk", GOOD_PRIKK);
    script(&dir, "bwrap", only_curl_fails);
    let path = only_ours(&dir);
    refused(
        &dir,
        start(&dir, &path, true),
        "curl",
        "bwrap: execvp curl: No such file or directory",
    );
    // Without a provider the same machine starts: curl is not used.
    let (lines, code) = start(&dir, &path, false);
    assert_eq!(code, None, "{lines:?}");
}

#[test]
fn a_sandbox_that_works_starts_with_and_without_a_provider() {
    need_prlimit!();
    let dir = scratch("stand-in-pass");
    script(&dir, "prikk", GOOD_PRIKK);
    script(&dir, "curl", "echo 'curl 8.0.0'");
    stand_in_bwrap::put_in(&dir.join("bin"));
    let path = only_ours(&dir);
    for provider in [false, true] {
        let (lines, code) = start(&dir, &path, provider);
        assert_eq!(code, None, "{provider}: {lines:?}");
        assert!(
            !lines.iter().any(|l| l.contains("refusing")),
            "{provider}: {lines:?}"
        );
    }
}

#[test]
fn the_real_sandbox_passes_with_the_machines_curl() {
    if !sandbox_gate::sandbox_works() {
        return;
    }
    let dir = scratch("real-pass");
    script(&dir, "prikk", GOOD_PRIKK);
    let path = format!("{}:/usr/bin:/bin", dir.join("bin").display());
    let (lines, code) = start(&dir, &path, true);
    assert_eq!(code, None, "{lines:?}");
}

#[test]
fn the_check_goes_through_the_real_sandbox_and_not_merely_past_it() {
    if !sandbox_gate::sandbox_works() {
        return;
    }
    // This "prikk" answers outside the sandbox, where `/etc/passwd` is, and fails inside it, where it is not.
    let dir = scratch("real-refusal");
    script(
        &dir,
        "prikk",
        "[ -e /etc/passwd ] && { echo 'prikk 0.63.0'; exit 0; }; echo 'stand-in: inside the sandbox' >&2; exit 7",
    );
    let path = format!("{}:/usr/bin:/bin", dir.join("bin").display());
    refused(
        &dir,
        start(&dir, &path, false),
        "prikk",
        "stand-in: inside the sandbox",
    );
}
