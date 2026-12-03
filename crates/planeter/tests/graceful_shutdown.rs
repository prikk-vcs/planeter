//! RFC 004 part 2, T0(b): the server shuts down **gracefully on SIGTERM and SIGINT** — it stops accepting, lets the
//! requests in flight finish within a bounded drain (`PLANETER_SHUTDOWN_DRAIN_SECS`), removes its lock file, and
//! exits 0; a second signal, or the end of the drain, stops it at once (exit 1). Real binary, real signals.
//! The in-flight cases need bubblewrap (the slow request is a read in the production sandbox) and self-skip
//! with a printed reason without it.

#[path = "common/exec_wait.rs"]
mod exec_wait;
#[path = "../../planeter-prikk/tests/common/sandbox_gate.rs"]
mod sandbox_gate;
#[allow(dead_code)]
#[path = "common/stand_in_bwrap.rs"]
mod stand_in_bwrap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use planeter_store::{
    Owner, RepoId, RepositoryRecord, RepositoryStore, SqliteDb, SqliteRepositoryStore, Visibility,
};

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("graceful-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn runs(tool: &str) -> bool {
    Command::new(tool)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// A stand-in `prikk`: answers the version pin, and for any other verb sleeps `secs` seconds then prints nothing.
fn stand_in(dir: &Path, secs: u32) -> PathBuf {
    let bin_dir = dir.join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let script = bin_dir.join("prikk");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\ncase \"$1\" in --version) echo 'prikk 0.62.0';; *) sleep {secs};; esac\n"
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    exec_wait::wait_until_runs(&script);
    bin_dir
}

/// A stand-in `prikk` whose slow call lasts **until the test creates `release` in the repository's directory** (the sandbox sees only that
/// one; a guard of a minute ends it if the test dies first): the order of events is the test's, not a number of seconds that a slow host
/// can outlast.
fn stand_in_held(dir: &Path) -> PathBuf {
    let bin_dir = dir.join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let script = bin_dir.join("prikk");
    std::fs::write(
        &script,
        "#!/bin/sh\ncase \"$1\" in --version) echo 'prikk 0.62.0';; *) i=0; while [ ! -e \"$PWD/release\" ] && [ $i -lt 1200 ]; do sleep 0.05; i=$((i+1)); done;; esac\n",
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    exec_wait::wait_until_runs(&script);
    bin_dir
}

/// A public repository record pointing at an empty store directory (admission measures `.prikk`).
fn seed(dir: &Path) -> PathBuf {
    let repo_dir = dir.join("repo");
    std::fs::create_dir_all(repo_dir.join(".prikk")).unwrap();
    std::fs::write(repo_dir.join(".prikk/FORMAT"), b"7\n").unwrap();
    let db = SqliteDb::open(dir.join("db.sqlite")).expect("db");
    SqliteRepositoryStore::new(db)
        .create(RepositoryRecord {
            repo_id: RepoId::new("r1"),
            owner: Owner::User("alice".into()),
            name: "open".into(),
            visibility: Visibility::Public,
            created_at: 0,
            prikk_format_version: None,
            proposals: Default::default(),
            path: repo_dir.clone(),
        })
        .expect("seed record");
    repo_dir
}

fn start(dir: &Path, bin_dir: &Path, drain: Option<&str>) -> (Child, u16) {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut c = Command::new(env!("CARGO_BIN_EXE_planeter"));
    c.env_clear()
        .env("PATH", format!("{}:/usr/bin:/bin", bin_dir.display()))
        .env("PLANETER_ADDR", format!("127.0.0.1:{port}"))
        .env("PLANETER_REPOS_ROOT", dir.join("repos"))
        .env("PLANETER_DB", dir.join("db.sqlite"))
        .env("PLANETER_CONTENT_ORIGIN", "https://raw.invalid")
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if let Some(d) = drain {
        c.env("PLANETER_SHUTDOWN_DRAIN_SECS", d);
    }
    let mut server = c.spawn().expect("spawn planeter");
    let lines = BufReader::new(server.stderr.take().unwrap());
    // Keep the log: the reader thread hands it back through a file next to the database.
    let log = dir.join("server.log");
    let log2 = log.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut f = std::fs::File::create(&log2).unwrap();
        let mut said = false;
        for line in lines.lines().map_while(Result::ok) {
            let _ = writeln!(f, "{line}");
            if !said && line.starts_with("planeter listening on ") {
                said = true;
                let _ = tx.send(());
            }
        }
    });
    rx.recv_timeout(Duration::from_secs(20))
        .expect("the server never listened");
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end && TcpStream::connect(("127.0.0.1", port)).is_err() {
        std::thread::sleep(Duration::from_millis(20));
    }
    (server, port)
}

fn signal(child: &Child, name: &str) {
    let ok = Command::new("kill")
        .args([&format!("-{name}"), &child.id().to_string()])
        .status()
        .unwrap();
    assert!(ok.success());
}

fn wait_exit(child: &mut Child, limit: Duration) -> Option<i32> {
    let end = Instant::now() + limit;
    while Instant::now() < end {
        if let Some(st) = child.try_wait().unwrap() {
            return Some(st.code().unwrap_or(-1));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

fn log_of(dir: &Path) -> String {
    std::thread::sleep(Duration::from_millis(100));
    std::fs::read_to_string(dir.join("server.log")).unwrap_or_default()
}

fn lock(dir: &Path) -> PathBuf {
    dir.join("db.sqlite.lock")
}

/// Processes of the slow call against `root` (the sandbox's command line names it).
fn procs_of(root: &Path) -> Vec<u32> {
    let root_s = root.to_string_lossy().into_owned();
    let me = std::process::id();
    let mut found = Vec::new();
    for e in std::fs::read_dir("/proc").unwrap().flatten() {
        let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        if pid == me {
            continue;
        }
        let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
        if !matches!(comm.trim(), "bwrap" | "sleep") {
            continue;
        }
        let cmd = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        if String::from_utf8_lossy(&cmd)
            .replace('\0', " ")
            .contains(&root_s)
        {
            found.push(pid);
        }
    }
    found
}

/// Whether **the request's own call** is running: `prikk log`, the history that [`slow_request`] asks for. Any sandbox process against
/// `root` is not evidence of it: right after listening the server also reads each repository on a thread of its own (RFC 013's record of
/// the trusted keys, `prikk trust maintainer list`), and that call is as slow. Waiting for "a process" let a signal reach a server that
/// had not yet taken the request, which then stopped at once, as an idle server does.
fn request_in_flight(root: &Path) -> bool {
    procs_of(root).iter().any(|pid| {
        let cmd = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        String::from_utf8_lossy(&cmd)
            .replace('\0', " ")
            .contains("/prikk log ")
    })
}

fn wait_for(limit: Duration, mut ok: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + limit;
    while Instant::now() < end {
        if ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    ok()
}

fn slow_request(port: u16) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let _ = s.write_all(
            b"GET /api/v1/repos/alice/open/history HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
        );
        let mut buf = Vec::new();
        let _ = s.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    })
}

#[test]
fn an_idle_server_stops_at_once_on_sigterm_and_on_sigint_and_removes_its_lock() {
    if !runs("prlimit") {
        eprintln!("skipping: needs prlimit (util-linux)");
        return;
    }
    for sig in ["TERM", "INT"] {
        let dir = scratch(&format!("idle-{sig}"));
        let bin = stand_in(&dir, 1);
        // The server proves its sandbox before it listens; this test's subject is not the sandbox.
        stand_in_bwrap::put_in(&bin);
        let (mut server, _) = start(&dir, &bin, None);
        assert!(lock(&dir).exists(), "the lock is held while it runs");
        signal(&server, sig);
        // The default drain is thirty seconds: an idle server that stopped within twenty-five did not wait it out (a guard no loaded host
        // reaches; the old form asked for under three seconds, which a slow host can exceed with nothing to drain).
        let code = wait_exit(&mut server, Duration::from_secs(25));
        assert_eq!(code, Some(0), "SIG{sig}: {}", log_of(&dir));
        assert!(
            !log_of(&dir).contains("the drain of"),
            "idle must stop at once, not at the end of a drain: {}",
            log_of(&dir)
        );
        assert!(!lock(&dir).exists(), "SIG{sig}: the lock file is removed");
        let log = log_of(&dir);
        assert!(
            log.contains(&format!("SIG{sig} received")) && log.contains("planeter: stopped"),
            "{log}"
        );
    }
}

#[test]
fn a_request_in_flight_finishes_when_sigterm_arrives_and_then_the_server_exits_cleanly() {
    if !sandbox_gate::sandbox_works() {
        eprintln!("skipping: needs bubblewrap (with user namespaces) and prlimit");
        return;
    }
    let dir = scratch("inflight");
    let bin = stand_in_held(&dir);
    let repo = seed(&dir);
    let (mut server, port) = start(&dir, &bin, None);
    let client = slow_request(port);
    assert!(
        wait_for(Duration::from_secs(15), || request_in_flight(&repo)),
        "the read never reached the sandbox"
    );
    signal(&server, "TERM");
    // No new connection is accepted once it is draining.
    assert!(
        wait_for(Duration::from_secs(30), || TcpStream::connect((
            "127.0.0.1",
            port
        ))
        .is_err()),
        "a draining server must stop accepting"
    );
    assert!(
        server.try_wait().unwrap().is_none(),
        "it must wait for the request in flight"
    );
    // The slow call is held until this test lets go, so the request cannot have been answered, and the server cannot have exited: the
    // server waits for it for as long as it lasts. (The old form timed the wait, at least two of the three seconds of a sleeping stand-in,
    // which a slow host can shorten.)
    assert!(
        !client.is_finished(),
        "the request in flight was answered before the slow call ended"
    );
    std::fs::write(repo.join("release"), b"").unwrap();
    let response = client.join().unwrap();
    assert!(
        response.starts_with("HTTP/1.1 "),
        "the request in flight got its answer: {response:?}"
    );
    let code = wait_exit(&mut server, Duration::from_secs(25));
    assert_eq!(code, Some(0), "{}", log_of(&dir));
    assert!(!lock(&dir).exists(), "the lock file is gone");
}

#[test]
fn a_second_signal_stops_at_once_and_so_does_the_end_of_the_drain() {
    if !sandbox_gate::sandbox_works() {
        eprintln!("skipping: needs bubblewrap (with user namespaces) and prlimit");
        return;
    }
    // Second signal.
    let dir = scratch("second");
    let bin = stand_in(&dir, 60);
    let repo = seed(&dir);
    let (mut server, port) = start(&dir, &bin, None);
    let client = slow_request(port);
    assert!(wait_for(Duration::from_secs(15), || request_in_flight(
        &repo
    )));
    signal(&server, "TERM");
    std::thread::sleep(Duration::from_millis(300));
    assert!(server.try_wait().unwrap().is_none());
    signal(&server, "TERM");
    assert_eq!(
        wait_exit(&mut server, Duration::from_secs(25)),
        Some(1),
        "{}",
        log_of(&dir)
    );
    assert!(!lock(&dir).exists());
    assert!(
        wait_for(Duration::from_secs(25), || procs_of(&repo).is_empty()),
        "no sandbox process survives"
    );
    let _ = client.join();
    assert!(log_of(&dir).contains("received again: stopping at once"));

    // The end of the drain.
    let dir = scratch("deadline");
    let bin = stand_in(&dir, 60);
    let repo = seed(&dir);
    let (mut server, port) = start(&dir, &bin, Some("1"));
    let client = slow_request(port);
    assert!(wait_for(Duration::from_secs(15), || request_in_flight(
        &repo
    )));
    signal(&server, "INT");
    // The drain is one second and the slow call would last a minute: a server that stopped with the deadline's status (1) within twenty-five
    // seconds was stopped by the end of the drain, not by the call (a guard no loaded host reaches; the old limit was four seconds in all).
    assert_eq!(
        wait_exit(&mut server, Duration::from_secs(25)),
        Some(1),
        "{}",
        log_of(&dir)
    );
    assert!(!lock(&dir).exists());
    assert!(wait_for(Duration::from_secs(5), || procs_of(&repo).is_empty()));
    let _ = client.join();
    assert!(log_of(&dir).contains("the drain of 1 s ended"));
}

#[test]
fn a_bad_drain_setting_is_refused_at_start_and_leaves_no_lock() {
    if !runs("prlimit") {
        eprintln!("skipping: needs prlimit (util-linux)");
        return;
    }
    let dir = scratch("bad");
    let bin = stand_in(&dir, 1);
    // The server proves its sandbox before it listens; this test's subject is not the sandbox.
    stand_in_bwrap::put_in(&bin);
    for bad in ["0", "-1", "soon", "1.5"] {
        let out = Command::new(env!("CARGO_BIN_EXE_planeter"))
            .env_clear()
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .env("PLANETER_ADDR", "127.0.0.1:0")
            .env("PLANETER_REPOS_ROOT", dir.join("repos"))
            .env("PLANETER_DB", dir.join("db.sqlite"))
            .env("PLANETER_CONTENT_ORIGIN", "https://raw.invalid")
            .env("PLANETER_SHUTDOWN_DRAIN_SECS", bad)
            .current_dir(&dir)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{bad}: {stderr}");
        assert!(stderr.contains("PLANETER_SHUTDOWN_DRAIN_SECS"), "{stderr}");
        assert!(!lock(&dir).exists());
    }
}
