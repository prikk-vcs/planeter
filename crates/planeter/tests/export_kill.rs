//! IS-144 / D-258, the real server, real prikk and the real sandbox: **an `archive export` that ends without success inside the window in
//! which it holds its five locks** leaves nothing behind. Before this change the five lock files stayed for good (0.70.0 and 0.71.0): downloads
//! were refused with `lock conflict`, the next proposal failed with `needs_recovery`, and recovery refused (`unexpected_lock`).
//!
//! **Where the export is stopped is a size, not a moment** (as `propose_kill.rs`): the repository holds one 32 MB file, and the **next** `archive export`
//! runs under a 16 MiB memory limit (a stand-in `prlimit` first on the server's `PATH` lowers the `--data` of that one call; a file named `arm` in its
//! directory says what to do, and is removed by the call). prikk takes its five locks and then reads the object: the allocation fails and it aborts (exit
//! 134) **with the locks taken**, on any machine and at any speed. (A limit on the size of the archive file does not do this: the archive is written
//! after the locks are released.) The rows:
//!
//! * **kill**: prikk dies, the server sees it end (what a `SIGKILL` of prikk, an out-of-memory kill or a bug of prikk's leaves);
//! * **server**: the stand-in also SIGKILLs the server before it can see anything; the next start clears the five from the dead lease record;
//! * **deadline**: prikk dies and the call then hangs, so the server's own deadline (`PLANETER_EXPORT_DEADLINE_SECS`) ends it;
//! * **memory**: the server's own memory ceiling (`PLANETER_EXPORT_MEMORY_MB=16`) ends the export after it took its locks (no stand-in; the server is restarted at its default ceiling for the next download);
//! * **control**: an export that succeeds makes **no** `unlock` call (the stand-in logs every one).
//!
//! After each row: no lock listed, the next download is 200, the next proposal is 201, the repository is not flagged, and **every file of the
//! repository that is not a lock has the bytes it had before**. Self-skip (printing why) without prikk, prlimit or bubblewrap.

#[path = "common/listening.rs"]
#[allow(dead_code)]
mod listening;
#[path = "common/reaped.rs"]
#[allow(dead_code)]
mod reaped;
#[path = "../../planeter-prikk/tests/common/sandbox_gate.rs"]
mod sandbox_gate;
use reaped::{Reaped, server_command};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use planeter_auth::{Sha256TokenHasher, TokenHasher, TokenRecord};
use planeter_core::{RepoScope, Scope, ScopeAccess};
use planeter_store::{Owner, RepoId, RepositoryRecord, UserId, Visibility};
use planeter_store_sqlite::Stores;

fn runs(tool: &str) -> bool {
    Command::new(tool)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn needs_tools() -> bool {
    if !runs("prikk") || !runs("prlimit") {
        eprintln!("skipping: needs prikk and prlimit on PATH");
        return true;
    }
    !sandbox_gate::sandbox_works()
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("export-kill-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn prikk(dir: &Path, keys: &Path, args: &[&str]) -> String {
    let out = Command::new("prikk")
        .args(args)
        .current_dir(dir)
        .env("HOME", keys)
        .env("XDG_CONFIG_HOME", keys)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "prikk {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn json_str(text: &str, key: &str) -> Option<String> {
    let at = text.find(&format!("\"{key}\""))? + key.len() + 2;
    let rest = text[at..].trim_start().strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    Some(rest[..rest.find('"')?].to_owned())
}

fn frame(meta: &str, artifact: &[u8]) -> Vec<u8> {
    let mut out = b"PLANETER-PROPOSE-1\n".to_vec();
    out.extend_from_slice(&(meta.len() as u64).to_be_bytes());
    out.extend_from_slice(meta.as_bytes());
    out.extend_from_slice(artifact);
    out
}

/// A forge that adopted a client's key and the artifact of one patch that closes the gap (the proposal of every row).
struct Fixture {
    dir: PathBuf,
    forge_pristine: PathBuf,
    forge_keys: PathBuf,
    art: Vec<u8>,
}

fn build_fixture(name: &str) -> Fixture {
    let dir = scratch(name);
    let (client, client_keys) = (dir.join("client"), dir.join("client-keys"));
    let (forge, forge_keys) = (dir.join("forge-pristine"), dir.join("forge-keys"));
    for d in [&client, &client_keys, &forge, &forge_keys] {
        std::fs::create_dir_all(d).unwrap();
    }
    prikk(&client, &client_keys, &["setup"]);
    std::fs::write(client.join("README.md"), b"# export kill\n").unwrap();
    // One 32 MB file of bytes that do not compress (a xorshift stream, the same every time): an export of this repository needs more than 16 MiB
    // of memory, **after** it took its five locks (it reads the object before it writes anything).
    {
        let mut f = std::fs::File::create(client.join("big.bin")).unwrap();
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut buf = vec![0u8; 1 << 20];
        for _ in 0..32 {
            for chunk in buf.chunks_mut(8) {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                chunk.copy_from_slice(&x.to_le_bytes()[..chunk.len()]);
            }
            f.write_all(&buf).unwrap();
        }
    }
    prikk(
        &client,
        &client_keys,
        &["commit", "--from-worktree", "-m", "init"],
    );
    prikk(&client, &client_keys, &["seal", "--allow-no-audit"]);
    let archive = dir.join("client.archive");
    prikk(
        &client,
        &client_keys,
        &["archive", "export", archive.to_str().unwrap()],
    );
    prikk(&forge, &forge_keys, &["init", "."]);
    let verify = prikk(
        &forge,
        &forge_keys,
        &[
            "archive",
            "verify",
            archive.to_str().unwrap(),
            "--format",
            "json",
        ],
    );
    let keys_part = &verify[verify.find("\"maintainer_keys\"").expect("maintainer_keys")..];
    let key_id = json_str(keys_part, "key_id").expect("key_id");
    let public_key = json_str(keys_part, "public_key").expect("public_key");
    prikk(
        &forge,
        &forge_keys,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            &key_id,
            "--public-key",
            &public_key,
        ],
    );
    prikk(
        &forge,
        &forge_keys,
        &["archive", "import", archive.to_str().unwrap(), "--adopt"],
    );
    std::fs::write(client.join("f0.txt"), b"patch 0\n").unwrap();
    prikk(
        &client,
        &client_keys,
        &["commit", "--from-worktree", "-m", "p0"],
    );
    prikk(&client, &client_keys, &["seal", "--allow-no-audit"]);
    let have = dir.join("forge.have");
    prikk(
        &forge,
        &forge_keys,
        &[
            "sync",
            "have",
            "heads/main",
            "--output",
            have.to_str().unwrap(),
        ],
    );
    let art_path = dir.join("one.art");
    prikk(
        &client,
        &client_keys,
        &[
            "sync",
            "build",
            "heads/main",
            "--have",
            have.to_str().unwrap(),
            "--output",
            art_path.to_str().unwrap(),
        ],
    );
    Fixture {
        dir,
        forge_pristine: forge,
        forge_keys,
        art: std::fs::read(&art_path).unwrap(),
    }
}

struct Instance {
    dir: PathBuf,
    forge: PathBuf,
    keys: PathBuf,
}

fn instance(fx: &Fixture, tag: &str) -> Instance {
    let dir = fx.dir.join(format!("inst-{tag}"));
    std::fs::create_dir_all(&dir).unwrap();
    let forge = dir.join("forge");
    assert!(
        Command::new("cp")
            .arg("-a")
            .arg(&fx.forge_pristine)
            .arg(&forge)
            .status()
            .unwrap()
            .success()
    );
    let db = Stores::open(dir.join("db.sqlite")).unwrap();
    db.repositories
        .clone()
        .create(RepositoryRecord {
            repo_id: RepoId::new("r1"),
            owner: Owner::User("alice".into()),
            name: "forge".into(),
            visibility: Visibility::Public,
            created_at: 0,
            prikk_format_version: None,
            proposals: Default::default(),
            path: forge.clone(),
        })
        .unwrap();
    db.credential_setup()
        .add_token(TokenRecord {
            id: String::new(),
            name: String::new(),
            created_at: None,
            last_used_at: None,
            hash: TokenHasher::hash(&Sha256TokenHasher, "tok-alice"),
            user: UserId::new("alice"),
            scope: Scope {
                access: ScopeAccess::Full,
                repos: RepoScope::All,
                expires_at: None,
            },
        })
        .unwrap();
    Instance {
        dir,
        forge,
        keys: fx.forge_keys.clone(),
    }
}

struct Server {
    child: Reaped,
    port: u16,
    log: Arc<Mutex<String>>,
}

impl Server {
    fn log(&self) -> String {
        self.log.lock().unwrap().clone()
    }
}

fn start(dir: &Path, stand_in: &Path, env: &[(&str, &str)]) -> Server {
    let path = format!(
        "{}:{}",
        stand_in.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut cmd = server_command(env!("CARGO_BIN_EXE_planeter"));
    cmd.env("PATH", path)
        .env("PLANETER_ADDR", format!("127.0.0.1:{port}"))
        .env("PLANETER_REPOS_ROOT", dir.join("repos"))
        .env("PLANETER_DB", dir.join("db.sqlite"))
        .env("PLANETER_CONTENT_ORIGIN", "https://raw.invalid")
        .env("PLANETER_ARTIFACT_DIR", dir.join("artifacts"))
        .env("PLANETER_SPOOL_DIR", dir.join("spool"))
        .env("PLANETER_SPOOL_BUDGET_MB", "256")
        .env("PLANETER_AUTOMATIC_RECOVERY", "on")
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = Reaped::spawn(&mut cmd);
    let log = Arc::new(Mutex::new(String::new()));
    let sink = log.clone();
    listening::wait_for(
        &mut child,
        listening::LISTENING,
        Duration::from_secs(30),
        move |line| {
            let mut s = sink.lock().unwrap();
            s.push_str(line);
            s.push('\n');
        },
    );
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end && TcpStream::connect(("127.0.0.1", port)).is_err() {
        std::thread::sleep(Duration::from_millis(20));
    }
    Server { child, port, log }
}

fn http(
    port: u16,
    method: &str,
    path: &str,
    headers: &[(&str, String)],
    body: &[u8],
) -> (u16, Vec<u8>) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n");
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
    s.write_all(req.as_bytes()).unwrap();
    let _ = s.write_all(body);
    let mut raw = Vec::new();
    let _ = s.read_to_end(&mut raw);
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or(raw.len().saturating_sub(4));
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split(' ').nth(1))
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    (status, raw.get(split + 4..).unwrap_or(&[]).to_vec())
}

const FETCH: &str = "/api/v1/repos/alice/forge/transport/fetch?kind=archive";
const PROPOSE: &str = "/api/v1/repos/alice/forge/transport/propose";

fn bearer() -> Vec<(&'static str, String)> {
    vec![("Authorization", "Bearer tok-alice".to_owned())]
}

fn download(port: u16) -> u16 {
    http(port, "GET", FETCH, &bearer(), b"").0
}

fn propose(port: u16, art: &[u8]) -> (u16, String) {
    let mut h = bearer();
    h.push(("Content-Type", "application/octet-stream".to_owned()));
    let (s, b) = http(
        port,
        "POST",
        PROPOSE,
        &h,
        &frame(r#"{"title":"after","client":"export-kill/1"}"#, art),
    );
    (s, String::from_utf8_lossy(&b).into_owned())
}

fn flagged(inst: &Instance) -> bool {
    Stores::open(inst.dir.join("db.sqlite"))
        .unwrap()
        .changes
        .repo_flags(&RepoId::new("r1"))
        .unwrap()
        .needs_recovery
}

/// The lock files under `.prikk`, as paths from the forge.
fn lock_files(forge: &Path) -> Vec<String> {
    fn walk(root: &Path, p: &Path, out: &mut Vec<String>) {
        if let Ok(rd) = std::fs::read_dir(p) {
            for e in rd.flatten() {
                let path = e.path();
                if path.is_dir() {
                    walk(root, &path, out);
                } else if path.extension().is_some_and(|x| x == "lock") {
                    out.push(path.strip_prefix(root).unwrap().display().to_string());
                }
            }
        }
    }
    let mut v = Vec::new();
    walk(forge, &forge.join(".prikk"), &mut v);
    v.sort();
    v
}

/// What prikk itself lists (`prikk unlock`): the number of locks it names.
fn listed_locks(inst: &Instance) -> usize {
    prikk(&inst.forge, &inst.keys, &["unlock"])
        .lines()
        .filter(|l| l.trim_end().ends_with(".lock"))
        .count()
}

/// Every file of the repository that is not a lock, by path, with its bytes.
fn contents(forge: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, p: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        if let Ok(rd) = std::fs::read_dir(p) {
            for e in rd.flatten() {
                let path = e.path();
                if path.is_dir() {
                    walk(root, &path, out);
                } else if !path.to_string_lossy().ends_with(".lock") {
                    out.insert(
                        path.strip_prefix(root).unwrap().display().to_string(),
                        std::fs::read(&path).unwrap_or_default(),
                    );
                }
            }
        }
    }
    let mut m = BTreeMap::new();
    walk(forge, forge, &mut m);
    m
}

fn find_in_path(tool: &str) -> PathBuf {
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .map(|d| d.join(tool))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("{tool} is not on the PATH"))
}

/// A directory with a stand-in `prlimit`, to put first on the server's `PATH`. Every call goes on to the real `prlimit`, except that
///
/// * every call with `unlock` among its arguments is logged to `unlock.log` first;
/// * the **next** call with `archive export` among its arguments, **if a file named `arm` holds a word** (it is removed by the call), has its
///   memory limit (`--data=…`) lowered to 16 MiB, with `--core=0`: prikk reads the 32 MB object **after it took its five locks**, its allocation
///   fails and it aborts (exit 134, written to `export-status`), on any machine and at any speed. Then the word says what happens: `kill` (nothing:
///   the server sees it end), `server` (SIGKILL of the parent, the server, before it can see anything), `hang` (the call goes on for an hour: the
///   server's deadline ends it).
fn stand_in_prlimit(dir: &Path) -> PathBuf {
    let bin = dir.join("stand-in");
    std::fs::create_dir_all(&bin).unwrap();
    let real = find_in_path("prlimit");
    let real = real.to_str().expect("a path of text");
    assert!(!real.contains('\''), "{real}");
    let script = format!(
        "#!/bin/sh\n\
         real='{real}'\n\
         here=$(dirname \"$0\")\n\
         case \" $* \" in\n\
         *\" unlock \"*|*\" unlock\") echo \"$*\" >> \"$here/unlock.log\" ;;\n\
         esac\n\
         case \" $* \" in\n\
         *\" archive export \"*)\n\
         \x20 mode=$(cat \"$here/arm\" 2>/dev/null)\n\
         \x20 if [ -n \"$mode\" ]; then\n\
         \x20   rm -f \"$here/arm\"\n\
         \x20   n=$#; i=0\n\
         \x20   while [ $i -lt $n ]; do a=$1; shift; case \"$a\" in --data=*) a=--data=16777216 ;; esac; set -- \"$@\" \"$a\"; i=$((i+1)); done\n\
         \x20   \"$real\" --core=0 \"$@\"\n\
         \x20   rc=$?\n\
         \x20   echo \"$rc\" > \"$here/export-status\"\n\
         \x20   case \"$mode\" in\n\
         \x20     server) kill -KILL \"$PPID\" ;;\n\
         \x20     hang) exec sleep 3600 ;;\n\
         \x20   esac\n\
         \x20   exit \"$rc\"\n\
         \x20 fi ;;\n\
         esac\n\
         exec \"$real\" \"$@\"\n"
    );
    let path = bin.join("prlimit");
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

fn arm(stand_in: &Path, mode: &str) {
    std::fs::write(stand_in.join("arm"), mode).unwrap();
}

fn unlock_calls(stand_in: &Path) -> Vec<String> {
    std::fs::read_to_string(stand_in.join("unlock.log"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn export_status(stand_in: &Path) -> String {
    std::fs::read_to_string(stand_in.join("export-status"))
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn wait_until(what: &str, within: Duration, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + within;
    while !done() {
        assert!(Instant::now() < end, "gave up waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// One row of the matrix, as the review request prints it.
#[derive(Debug)]
#[allow(dead_code)]
struct Row {
    row: &'static str,
    locks_after: usize,
    failed_download: u16,
    next_download: u16,
    next_proposal: u16,
    flagged: bool,
    unlock_calls: usize,
}

/// The common after: the five locks the kill left, the state afterwards, the next download and the next proposal.
fn row(
    fx: &Fixture,
    name: &'static str,
    mode: &str,
    env_first: &[(&str, &str)],
    restart_between: bool,
) -> Row {
    let inst = instance(fx, name);
    let before = contents(&inst.forge);
    let stand_in = stand_in_prlimit(&inst.dir);
    let mut server = start(&inst.dir, &stand_in, env_first);
    if mode != "memory" {
        arm(&stand_in, mode);
    }
    // The failing download. (In the `server` row the server is gone before it can answer.)
    let port = server.port;
    let failed = std::thread::spawn(move || download(port));
    let mut failed_status = 0;
    if mode == "server" {
        wait_until("the server to be killed", Duration::from_secs(60), || {
            server.child.try_wait().unwrap().is_some()
        });
        let _ = failed.join();
        assert_eq!(
            export_status(&stand_in),
            "134",
            "the export died of its memory limit"
        );
        let left = lock_files(&inst.forge);
        assert_eq!(
            left.len(),
            5,
            "the killed export left its five locks: {left:?}"
        );
        // A restart: the server finds the dead record of the export and clears the five.
        let restarted = start(&inst.dir, &stand_in, &[]);
        wait_until("the start-up clean-up", Duration::from_secs(60), || {
            lock_files(&inst.forge).is_empty()
        });
        wait_until("the log line", Duration::from_secs(10), || {
            restarted.log().contains("cleared 5 lock(s)")
        });
        server = restarted;
    } else {
        failed_status = failed.join().unwrap();
        if mode != "memory" {
            assert_eq!(
                export_status(&stand_in),
                "134",
                "the export died of its memory limit"
            );
        }
        assert_ne!(failed_status, 200, "the download failed");
        wait_until(
            &format!("the log line of {name}; the server said:\n{}", server.log()),
            Duration::from_secs(10),
            || server.log().contains("cleared 5 lock(s)"),
        );
    }
    let locks_after_failure = lock_files(&inst.forge).len();
    assert!(
        contents(&inst.forge) == before,
        "[{name}] a file that is not a lock changed"
    );
    let listed = listed_locks(&inst);
    if restart_between {
        // The memory row needs the server back at its default ceiling for the next download.
        drop(server);
        server = start(&inst.dir, &stand_in, &[]);
    }
    let next_download = download(server.port);
    let (next_proposal, body) = propose(server.port, &fx.art);
    assert_eq!(next_proposal, 201, "{body}");
    assert!(
        locks_after_failure == 0 && listed == 0,
        "[{name}] locks left: {locks_after_failure} files, {listed} listed"
    );
    Row {
        row: name,
        locks_after: locks_after_failure.max(listed),
        failed_download: failed_status,
        next_download,
        next_proposal,
        flagged: flagged(&inst),
        unlock_calls: unlock_calls(&stand_in).len(),
    }
}

#[test]
fn a_failed_archive_export_leaves_no_lock_and_the_next_download_and_proposal_work() {
    if needs_tools() {
        return;
    }
    let fx = build_fixture("matrix");
    let rows = [
        row(&fx, "kill", "kill", &[], false),
        row(&fx, "server", "server", &[], false),
        row(
            &fx,
            "deadline",
            "hang",
            &[("PLANETER_EXPORT_DEADLINE_SECS", "3")],
            false,
        ),
        row(
            &fx,
            "memory",
            "memory",
            &[("PLANETER_EXPORT_MEMORY_MB", "16")],
            true,
        ),
    ];
    for r in &rows {
        eprintln!("{r:?}");
        assert_eq!(r.locks_after, 0, "{r:?}");
        assert_eq!(r.next_download, 200, "{r:?}");
        assert_eq!(r.next_proposal, 201, "{r:?}");
        assert!(!r.flagged, "{r:?}");
    }
}

#[test]
fn a_download_that_succeeds_makes_no_unlock_call() {
    if needs_tools() {
        return;
    }
    let fx = build_fixture("control");
    let inst = instance(&fx, "control");
    let stand_in = stand_in_prlimit(&inst.dir);
    let server = start(&inst.dir, &stand_in, &[]);
    assert_eq!(download(server.port), 200);
    assert_eq!(propose(server.port, &fx.art).0, 201);
    assert_eq!(download(server.port), 200);
    assert_eq!(unlock_calls(&stand_in), Vec::<String>::new());
    assert_eq!(lock_files(&inst.forge), Vec::<String>::new());
}
