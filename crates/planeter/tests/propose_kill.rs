//! RFC 004 parts 3b and 4: the real server, real prikk and the real sandbox; the server is **SIGKILLed in the middle of
//! an accept**. Afterwards, for each kill:
//!
//! * the store has an **open intent** with the first attempt's list, and no revision;
//! * the next start flags the repository `needs-recovery` (the killed server could not), from the durable lease record;
//!   with automatic recovery off, reads still work, a new proposal is refused with `needs_recovery`, `verify` and
//!   `doctor` are clean (U-13), and the administrator's door shows a plan that may run unattended;
//! * with automatic recovery on, **the next start clears the flag by itself** (the stale locks cleared, `verify` passed,
//!   the dead lease record removed) and writes a recovery record that shows the steps;
//! * re-sending **the same artifact** resumes the intent, completes, and records **exactly one** revision, derived from
//!   the first attempt's list, though by then a prefix of the patches was already pending.
//!
//! Three tests: one over a 1,000-patch artifact killed once (as part 3b), one over a 300-patch artifact killed at four points (between records), one killed at two points **inside a record** (the container ends in an incomplete record: prikk's remnant, which recovery lets pass; D-260). **Where the accept
//! is killed is a size, not a moment.** prikk 0.71.0 waits for the disk once per chunk and not once per object, so a 300-patch accept takes
//! 55 ms to 0.3 s instead of 5 to 24 s, and a poll of the bytes under `.prikk` cannot land inside it on a fast machine (CI's runner: the window was
//! missed). The accept's writes, in order: one append per patch to `containers/patch/a.container`, one per blob to `containers/blob/a.container`,
//! **one** write of `containers/index.container`, **one** of the claims (the claims last: nothing is pending until they are written). The test starts
//! the server with a stand-in `prlimit` first on its `PATH` (a short script it writes), which adds `--fsize=N` to the accept's call and, **when
//! the accept dies**, SIGKILLs the server before it can see the child end: the kernel stops the accept at the write that would take a file past N bytes
//! (`SIGXFSZ`), wherever the machine's speed has got it. No sleep, no poll and no timing is the synchronisation; the test waits for the server to be gone
//! and asserts that **a file under `.prikk` is exactly N bytes** (the limit stopped it, not something else). The four points: early and late in the patch
//! appends, early and late in the blob appends (the fixture's files are big enough that the blob container ends larger than the patch container, so
//! that a size between the two is inside the blob appends). A **guard** still makes a kill outside the accept fail the test instead of passing: before
//! it wrote anything, or after it finished. The index write and the claims write are single writes: the states between them are not reachable by a size
//! (the first file past N is always an earlier one); the state "everything stored, the claims not written" is the test of a write error below. Also here
//! (re-baseline v2, B7): a write error after the patches and blobs are stored is *incomplete* (flag, intent and artifact kept, recovery converges, a
//! resend records one revision), and the refusals that change nothing are still *refused* with no flag. Self-skip (printing why) without prikk, prlimit or bubblewrap.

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
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use planeter_auth::{Sha256TokenHasher, TokenHasher, TokenRecord};
use planeter_core::{RepoScope, Scope, ScopeAccess};
use planeter_store::{IntentState, Owner, RepoId, RepositoryRecord, UserId, Visibility};

use planeter_store_sqlite::Stores;

fn runs(tool: &str) -> bool {
    Command::new(tool)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("propose-kill-{name}"));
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

fn pending_count(forge: &Path, keys: &Path) -> usize {
    let out = prikk(forge, keys, &["sync", "pending"]);
    out.lines()
        .filter(|l| {
            let t = l.trim();
            t.len() == 64 && t.bytes().all(|b| b.is_ascii_hexdigit())
        })
        .count()
}

/// The apparent bytes of every regular file under `<forge>/.prikk` (the in-flight signal of an accept).
fn prikk_bytes(forge: &Path) -> u64 {
    fn walk(p: &Path) -> u64 {
        let mut n = 0;
        if let Ok(rd) = std::fs::read_dir(p) {
            for e in rd.flatten() {
                let Ok(m) = e.metadata() else { continue };
                n += if m.is_dir() { walk(&e.path()) } else { m.len() };
            }
        }
        n
    }
    walk(&forge.join(".prikk"))
}

/// The apparent size of every regular file under `<forge>/.prikk`, by its path from `forge`.
fn file_sizes(forge: &Path) -> BTreeMap<PathBuf, u64> {
    fn walk(root: &Path, p: &Path, into: &mut BTreeMap<PathBuf, u64>) {
        if let Ok(rd) = std::fs::read_dir(p) {
            for e in rd.flatten() {
                let Ok(m) = e.metadata() else { continue };
                if m.is_dir() {
                    walk(root, &e.path(), into);
                } else {
                    into.insert(e.path().strip_prefix(root).unwrap().to_path_buf(), m.len());
                }
            }
        }
    }
    let mut sizes = BTreeMap::new();
    walk(forge, &forge.join(".prikk"), &mut sizes);
    sizes
}

struct Server {
    child: Reaped,
    port: u16,
}

fn start(dir: &Path, automatic_recovery: bool) -> Server {
    start_with(dir, automatic_recovery, None)
}

/// [`start`], with `stand_in` (a directory) first on the server's `PATH`: the programs in it are found before the real ones.
fn start_with(dir: &Path, automatic_recovery: bool, stand_in: Option<&Path>) -> Server {
    let path = std::env::var("PATH").unwrap_or_default();
    let path = match stand_in {
        Some(d) => format!("{}:{path}", d.display()),
        None => path,
    };
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut child = Reaped::spawn(
        server_command(env!("CARGO_BIN_EXE_planeter"))
            .env("PATH", path)
            .env("PLANETER_ADDR", format!("127.0.0.1:{port}"))
            .env("PLANETER_REPOS_ROOT", dir.join("repos"))
            .env("PLANETER_DB", dir.join("db.sqlite"))
            .env("PLANETER_CONTENT_ORIGIN", "https://raw.invalid")
            .env("PLANETER_ARTIFACT_DIR", dir.join("artifacts"))
            .env("PLANETER_SPOOL_DIR", dir.join("spool"))
            .env("PLANETER_SPOOL_BUDGET_MB", "64")
            .env(
                "PLANETER_AUTOMATIC_RECOVERY",
                if automatic_recovery { "on" } else { "off" },
            )
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped()),
    );
    listening::wait_for(
        &mut child,
        listening::LISTENING,
        Duration::from_secs(30),
        |_| {},
    );
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end && TcpStream::connect(("127.0.0.1", port)).is_err() {
        std::thread::sleep(Duration::from_millis(20));
    }
    Server { child, port }
}

/// One request/response on a fresh connection.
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

/// The text after `"key":` (whitespace skipped), for the flat JSON of the replies and of prikk's reports.
fn after_key<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let at = text.find(&format!("\"{key}\""))? + key.len() + 2;
    Some(text[at..].trim_start().strip_prefix(':')?.trim_start())
}

/// The first string value of `"key": "…"` in `text`.
fn json_str(text: &str, key: &str) -> Option<String> {
    let rest = after_key(text, key)?.strip_prefix('"')?;
    Some(rest[..rest.find('"')?].to_owned())
}

/// The first number value of `"key": N` in `text`.
fn json_num(text: &str, key: &str) -> Option<u64> {
    let digits: String = after_key(text, key)?
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

fn frame(meta: &str, artifact: &[u8]) -> Vec<u8> {
    let mut out = b"PLANETER-PROPOSE-1\n".to_vec();
    out.extend_from_slice(&(meta.len() as u64).to_be_bytes());
    out.extend_from_slice(meta.as_bytes());
    out.extend_from_slice(artifact);
    out
}

// ------------------------------------------------------------------------------------------------ the fixture

/// A keyed client with `patches` queued patches sealed into one block, a keyless forge that adopted its key (kept
/// pristine), and the artifact that closes the gap. Each kill gets a copy of the forge and a database of its own.
struct Fixture {
    dir: PathBuf,
    forge_pristine: PathBuf,
    forge_keys: PathBuf,
    art: Vec<u8>,
    patches: u32,
    /// How many bytes the whole accept adds under `.prikk` (measured once, by accepting the artifact into a copy of the pristine forge).
    full_growth: u64,
    /// What the same accept does to the patch container and to the blob container: the sizes they start and end at.
    patch_file: Span,
    blob_file: Span,
    /// The largest size any file under `.prikk` has before the accept: a size limit below it would stop the accept at its first append.
    largest_start: u64,
}

/// The size of one file before and after the accept.
#[derive(Clone, Copy)]
struct Span {
    start: u64,
    end: u64,
}

/// The two containers an accept appends to, one record per object, in this order (the patches, then the blobs).
const PATCH_CONTAINER: &str = ".prikk/containers/patch/a.container";
const BLOB_CONTAINER: &str = ".prikk/containers/blob/a.container";

impl Fixture {
    /// The size limit that stops the accept `pct` % of the way through its appends to the **patch** container.
    fn fsize_in_the_patches(&self, pct: u64) -> u64 {
        self.patch_file.start + (self.patch_file.end - self.patch_file.start) * pct / 100
    }

    /// The size limit that stops the accept `pct` % of the way through its appends to the **blob** container: the patch container is done
    /// by then (it is the smaller), so the first file to pass the limit is the blob container.
    fn fsize_in_the_blobs(&self, pct: u64) -> u64 {
        self.patch_file.end + (self.blob_file.end - self.patch_file.end) * pct / 100
    }
}

/// `file_repeat`: how many times each patch's file repeats its line (the kill tests make the blobs larger than the patches).
fn build_fixture(name: &str, patches: u32, file_repeat: usize) -> Fixture {
    let dir = scratch(name);
    let (client, client_keys) = (dir.join("client"), dir.join("client-keys"));
    let (forge, forge_keys) = (dir.join("forge-pristine"), dir.join("forge-keys"));
    for d in [&client, &client_keys, &forge, &forge_keys] {
        std::fs::create_dir_all(d).unwrap();
    }
    prikk(&client, &client_keys, &["setup"]);
    std::fs::write(client.join("README.md"), b"# kill\n").unwrap();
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
    let built = Instant::now();
    // Queued patches are sealed in batches of 1,000 (a queue holds at most that many).
    for i in 0..patches {
        std::fs::write(
            client.join(format!("f{i}.txt")),
            format!("patch {i}\n").repeat(file_repeat),
        )
        .unwrap();
        prikk(
            &client,
            &client_keys,
            &["commit", "--from-worktree", "-m", &format!("p{i}")],
        );
        if i % 1000 == 999 {
            prikk(&client, &client_keys, &["seal", "--allow-no-audit"]);
        }
    }
    if !patches.is_multiple_of(1000) {
        prikk(&client, &client_keys, &["seal", "--allow-no-audit"]);
    }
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
    let art_path = dir.join("big.art");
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
    let art = std::fs::read(&art_path).unwrap();
    eprintln!(
        "built {patches} patches and a {} byte artifact in {:?}",
        art.len(),
        built.elapsed()
    );
    // The probe: the same accept, run by prikk itself on a copy, to learn how much it adds.
    let probe = dir.join("growth-probe");
    let st = Command::new("cp")
        .arg("-a")
        .arg(&forge)
        .arg(&probe)
        .status()
        .unwrap();
    assert!(st.success());
    let before = prikk_bytes(&probe);
    let sizes_before = file_sizes(&probe);
    prikk(
        &probe,
        &forge_keys,
        &["sync", "accept", art_path.to_str().unwrap()],
    );
    let full_growth = prikk_bytes(&probe).saturating_sub(before);
    assert!(full_growth > 0);
    let sizes_after = file_sizes(&probe);
    let span = |rel: &str| Span {
        start: sizes_before.get(Path::new(rel)).copied().unwrap_or(0),
        end: sizes_after.get(Path::new(rel)).copied().unwrap_or(0),
    };
    let (patch_file, blob_file) = (span(PATCH_CONTAINER), span(BLOB_CONTAINER));
    let largest_start = sizes_before.values().copied().max().unwrap_or(0);
    Fixture {
        dir,
        forge_pristine: forge,
        forge_keys,
        art,
        patches,
        full_growth,
        patch_file,
        blob_file,
        largest_start,
    }
}

/// A server directory: a copy of the pristine forge, a database with the repository and the owner's token.
struct Instance {
    dir: PathBuf,
    forge: PathBuf,
}

fn instance(fx: &Fixture, tag: &str) -> Instance {
    let dir = fx.dir.join(format!("inst-{tag}"));
    std::fs::create_dir_all(&dir).unwrap();
    let forge = dir.join("forge");
    let st = Command::new("cp")
        .arg("-a")
        .arg(&fx.forge_pristine)
        .arg(&forge)
        .status()
        .unwrap();
    assert!(st.success());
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
            // `Full`: the token of an administrator (it may use the recovery door).
            scope: Scope {
                access: ScopeAccess::Full,
                repos: RepoScope::All,
                expires_at: None,
            },
        })
        .unwrap();
    Instance { dir, forge }
}

const PROPOSE: &str = "/api/v1/repos/alice/forge/transport/propose";
const RECOVERY: &str = "/api/v1/repos/alice/forge/recovery";

fn bearer() -> Vec<(&'static str, String)> {
    vec![("Authorization", "Bearer tok-alice".to_owned())]
}

fn propose_headers() -> Vec<(&'static str, String)> {
    let mut h = bearer();
    h.push(("Content-Type", "application/octet-stream".to_owned()));
    h
}

/// How long a plan may keep a blocker that is only a process before it is a finding, and how often it is read again.
const PLAN_SETTLES_WITHIN: Duration = Duration::from_secs(10);
const PLAN_STEP: Duration = Duration::from_millis(100);

/// **A plan with no blocker, read until it has none (IS-156).** A plan is one look at the host's processes, taken at one instant: a process of the
/// recovery's own listing that is only just ending is "uninspected" (`processes_uninspected`, or `foreign_process`) in a plan read at that instant and
/// gone in the next. So the plan is read again every `step`, for at most `bound`, **only while the blockers are all of those two kinds**: any other
/// blocker is in the way for a reason, and fails at once. A blocker that persists for the whole bound is a finding, not a flake: the test fails with the
/// **last plan, whole** (its `processes_uninspected` line included). `fetch` reads the plan (the reply's text); returns the last reply's text and its JSON.
fn settled_plan(
    mut fetch: impl FnMut() -> String,
    bound: Duration,
    step: Duration,
    what: &str,
) -> (String, serde_json::Value) {
    let since = Instant::now();
    loop {
        let text = fetch();
        let reply: serde_json::Value = serde_json::from_str(&text)
            .unwrap_or_else(|e| panic!("{what}: the plan is not JSON ({e}): {text}"));
        let blockers = reply["plan"]["blockers"]
            .as_array()
            .unwrap_or_else(|| panic!("{what}: no blockers in {text}"));
        if blockers.is_empty() {
            return (text, reply);
        }
        let only_processes = blockers.iter().all(|b| {
            matches!(
                b["code"].as_str(),
                Some("foreign_process" | "processes_uninspected")
            )
        });
        assert!(
            only_processes,
            "{what}: the plan has a blocker that is not a process: {text}"
        );
        assert!(
            since.elapsed() + step <= bound,
            "{what}: the plan still has blockers after {} ms (the last plan, whole): {text}",
            bound.as_millis()
        );
        std::thread::sleep(step);
    }
}

/// The recovery plan as `GET RECOVERY` answers it with `headers` (the administrator's bearer, and a language when the test reads both), asserted 200.
fn read_plan(port: u16, headers: &[(&'static str, String)]) -> String {
    let (status, body) = http(port, "GET", RECOVERY, headers, b"");
    let text = String::from_utf8_lossy(&body).into_owned();
    assert_eq!(status, 200, "{text}");
    text
}

/// The administrator's read-only plan, where nothing should stand in the way: the plan, once it has no blocker (see [`settled_plan`]).
fn clean_plan(port: u16) -> String {
    settled_plan(
        || read_plan(port, &bearer()),
        PLAN_SETTLES_WITHIN,
        PLAN_STEP,
        "the plan",
    )
    .0
}

/// The same, in the language `lang` (`en`, `ja`): the plan, once it has no blocker; the text and the JSON of the last read.
fn clean_plan_in(port: u16, lang: &str, tag: &str) -> (String, serde_json::Value) {
    let headers = [bearer()[0].clone(), ("Accept-Language", lang.to_owned())];
    settled_plan(
        || read_plan(port, &headers),
        PLAN_SETTLES_WITHIN,
        PLAN_STEP,
        &format!("[{tag}/{lang}]"),
    )
}

#[cfg(test)]
mod settled_plan_tests {
    use super::*;

    fn plan(codes: &[&str]) -> String {
        let blockers: Vec<_> = codes
            .iter()
            .map(|c| format!(r#"{{"code":"{c}"}}"#))
            .collect();
        format!(
            r#"{{"plan":{{"blockers":[{}],"flagged":false}}}}"#,
            blockers.join(",")
        )
    }

    /// A plan that settles after two reads passes (the transient of IS-156: a process that was ending when the plan was read).
    #[test]
    fn a_plan_that_settles_after_two_reads_passes() {
        let mut reads = vec![
            plan(&["processes_uninspected"]),
            plan(&["foreign_process"]),
            plan(&[]),
        ]
        .into_iter();
        let mut n = 0;
        let (text, json) = settled_plan(
            || {
                n += 1;
                reads.next().unwrap()
            },
            Duration::from_secs(5),
            Duration::from_millis(5),
            "t",
        );
        assert_eq!(n, 3, "read until it settled, and no more");
        assert_eq!(text, plan(&[]));
        assert!(json["plan"]["blockers"].as_array().unwrap().is_empty());
    }

    /// A plan that never settles fails, and the last plan, whole, is in the message with its `processes_uninspected`.
    #[test]
    #[should_panic(
        expected = r#"the plan still has blockers after 200 ms (the last plan, whole): {"plan":{"blockers":[{"code":"processes_uninspected"}],"flagged":false}}"#
    )]
    fn a_plan_that_never_settles_fails_with_the_last_plan_printed_whole() {
        settled_plan(
            || plan(&["processes_uninspected"]),
            Duration::from_millis(200),
            Duration::from_millis(20),
            "t",
        );
    }

    /// A blocker that is not a process is not waited for: it is in the way for a reason, and fails at once with the plan.
    #[test]
    #[should_panic(expected = "the plan has a blocker that is not a process")]
    fn a_blocker_that_is_not_a_process_fails_at_once() {
        let mut n = 0;
        settled_plan(
            || {
                n += 1;
                assert!(n < 2, "read again after a blocker that is not a process");
                plan(&["lease_held"])
            },
            Duration::from_secs(5),
            Duration::from_millis(5),
            "t",
        );
    }
}

fn change_store(inst: &Instance) -> std::sync::Arc<dyn planeter_store::ChangeStore> {
    Stores::open(inst.dir.join("db.sqlite"))
        .unwrap()
        .changes
        .clone()
}

fn flagged(inst: &Instance) -> bool {
    change_store(inst)
        .repo_flags(&RepoId::new("r1"))
        .unwrap()
        .needs_recovery
}

/// A kill is *in the window* when the accept had written something and had not finished: bytes added, 0 < grown < the whole accept's growth,
/// and no claim written (nothing pending). Panics otherwise, naming which side was missed.
fn assert_kill_in_window(tag: &str, grown: u64, pending: usize, full_growth: u64) {
    assert!(
        grown > 0,
        "[{tag}] the kill landed before the accept wrote anything (0 of {full_growth} bytes): the window was missed"
    );
    assert!(
        pending == 0 && grown < full_growth,
        "[{tag}] the accept had already finished ({grown} of {full_growth} bytes, {pending} pending): the window was missed"
    );
}

/// What one kill showed.
struct Report {
    pending_at_kill: usize,
    recovery_steps: Vec<String>,
    resumed: Duration,
    /// The instance the stop and the recovery were made in (its server is stopped): a test may go on with it.
    inst: Instance,
}

/// The fixture of the kill tests: patches whose files are big enough that the **blob container ends larger than the patch container**, so that
/// a size limit between the two stops the accept among its blob appends. The shape is asserted, with what the accept did to the two files.
fn build_kill_fixture(name: &str, patches: u32) -> Fixture {
    let fx = build_fixture(name, patches, 100);
    let (p, b) = (fx.patch_file, fx.blob_file);
    eprintln!(
        "[{name}] the accept grew the patch container {} -> {} and the blob container {} -> {} bytes ({} bytes under .prikk in all)",
        p.start, p.end, b.start, b.end, fx.full_growth
    );
    assert!(
        p.end > p.start && b.end > p.end,
        "prikk's appends changed: the kill points need both containers grown by the accept and the blob container ending larger than the patch container (the sizes are printed above)"
    );
    assert!(
        fx.largest_start < fx.fsize_in_the_patches(10),
        "a file is larger than the first limit before the accept starts"
    );
    fx
}

/// The size at or below `fsize` where the container the limit stops ends **between two records**. A limit that falls inside a record cuts its
/// write short (the kernel writes up to the limit), and leaves a container with an incomplete final record: that is not what a SIGKILL leaves (a
/// record is one write that a kill does not cut), and `prikk doctor` reports it with no repair, so recovery waits for a person. The accept is run
/// once on a copy of the pristine forge under the limit, and `prikk doctor` says how many trailing bytes it left (`has N trailing byte(s)`): the
/// size without them is a record boundary of this artifact, the same in every copy.
fn between_records(fx: &Fixture, tag: &str, fsize: u64) -> u64 {
    let copy = fx.dir.join(format!("calibrate-{tag}"));
    let _ = std::fs::remove_dir_all(&copy);
    let st = Command::new("cp")
        .arg("-a")
        .arg(&fx.forge_pristine)
        .arg(&copy)
        .status()
        .unwrap();
    assert!(st.success());
    let st = Command::new(find_in_path("prlimit"))
        .arg(format!("--fsize={fsize}"))
        .arg("--core=0")
        .arg("--")
        .arg("prikk")
        .args(["sync", "accept"])
        .arg(fx.dir.join("big.art"))
        .current_dir(&copy)
        .env("HOME", &fx.forge_keys)
        .env("XDG_CONFIG_HOME", &fx.forge_keys)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert_eq!(
        st.signal(),
        Some(25),
        "[{tag}] the calibration accept was stopped by SIGXFSZ at {fsize} bytes ({st})"
    );
    let doctor = prikk(&copy, &fx.forge_keys, &["doctor"]);
    let trailing = doctor
        .split(" trailing byte")
        .next()
        .filter(|_| doctor.contains(" trailing byte"))
        .and_then(|before| before.rsplit(' ').next())
        .map_or(0, |n| n.parse::<u64>().expect("a number of trailing bytes"));
    let _ = std::fs::remove_dir_all(&copy);
    fsize - trailing
}

/// The program `tool` as the test's own `PATH` finds it (an absolute path).
fn find_in_path(tool: &str) -> PathBuf {
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .map(|d| d.join(tool))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("{tool} is not on the PATH"))
}

/// A directory with a stand-in `prlimit` in it, to put first on the server's `PATH`. The server runs every prikk call as `prlimit … bwrap … prikk
/// ARGS`. The stand-in passes every call on to the real `prlimit` untouched, except the accept's (`sync accept` among its arguments): that one gets
/// `--fsize=<fsize>` too (and `--core=0`: the default action of SIGXFSZ is a core dump, which a host may hand to a collector), so the kernel stops the
/// accept (SIGXFSZ) at the write that would take a file past `fsize` bytes. **When the accept ends
/// with a failure, the stand-in SIGKILLs its parent, the server, before it exits** (the server is blocked waiting for it and cannot have seen anything):
/// the server dies with the accept dead at that write and its locks left. What the accept's exit status was is written to `accept-status` beside it.
fn stand_in_prlimit(dir: &Path, fsize: u64) -> PathBuf {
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
         *\" sync accept \"*)\n\
         \x20 \"$real\" --fsize={fsize} --core=0 \"$@\"\n\
         \x20 rc=$?\n\
         \x20 echo \"$rc\" > \"$here/accept-status\"\n\
         \x20 if [ \"$rc\" -ne 0 ]; then kill -KILL \"$PPID\"; fi\n\
         \x20 exit \"$rc\"\n\
         \x20 ;;\n\
         esac\n\
         exec \"$real\" \"$@\"\n"
    );
    let path = bin.join("prlimit");
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

/// Wait for `child` to be gone (it is, once the stand-in has killed it); not a synchronisation of anything that could still change: only the
/// bound that turns "the accept was not stopped" into a failure and not a hang.
fn wait_for_exit(child: &mut Child, within: Duration) -> Option<ExitStatus> {
    let end = Instant::now() + within;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return Some(status);
        }
        if Instant::now() >= end {
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Send the fixture's artifact to a server whose accept is **stopped by a size limit**: the accept dies at the write that would take a file past
/// `fsize` bytes, and the stand-in `prlimit` SIGKILLs the server at once ([`stand_in_prlimit`]). Then walk the whole recovery: restart with automatic
/// recovery off (the state a person would find), then on (the server recovers by itself), then send the same artifact again.
///
/// `inside_record: false` moves `fsize` to the record boundary below it ([`between_records`]); `true` leaves it where it is, **inside a record**: the
/// container ends in an incomplete record (what a stop by a size limit, or a power loss, leaves). prikk's answer to that (PK-122, D-260): the record was
/// never named by anything, the next write appends behind it, readers step over it, and a repair is not needed. The recovery must then converge **unattended**
/// just the same (`doctor` names `PRIKK-DOCTOR-OBJECT-CONTAINER-TRAILING-PARTIAL`, a warning with no repair, which is a remnant and not a blocker).
fn kill_and_recover(fx: &Fixture, tag: &str, fsize: u64, inside_record: bool) -> Report {
    let inst = instance(fx, tag);
    let repo = RepoId::new("r1");
    let n = fx.patches as usize;
    let fsize = if inside_record {
        fsize
    } else {
        between_records(fx, tag, fsize)
    };

    // First start: send the artifact on a thread. The accept stops at `fsize` and the server is killed with it: there is nothing to watch.
    let bin = stand_in_prlimit(&inst.dir, fsize);
    let mut server = start_with(&inst.dir, true, Some(&bin));
    let port = server.port;
    let body = frame(r#"{"title":"killed","client":"propose-kill/1"}"#, &fx.art);
    let base_bytes = prikk_bytes(&inst.forge);
    let sender = std::thread::spawn(move || http(port, "POST", PROPOSE, &propose_headers(), &body));
    let status = wait_for_exit(&mut server.child, Duration::from_secs(300)).unwrap_or_else(|| {
        panic!("[{tag}] the accept was not stopped by the {fsize} byte limit: the server is still running")
    });
    let _ = server.child.wait();
    let _ = sender.join();
    assert_eq!(
        status.signal(),
        Some(9),
        "[{tag}] the server was killed by the stand-in ({status})"
    );
    let accept_status = std::fs::read_to_string(bin.join("accept-status")).unwrap_or_default();
    // The limit is what stopped the accept: a file under `.prikk` is exactly `fsize` bytes (a write that would pass it is cut there).
    let sizes = file_sizes(&inst.forge);
    let at_the_limit: Vec<&PathBuf> = sizes
        .iter()
        .filter(|(_, len)| **len == fsize)
        .map(|(p, _)| p)
        .collect();
    assert_eq!(
        at_the_limit.len(),
        1,
        "[{tag}] exactly one file is {fsize} bytes (the accept's exit status {}): {at_the_limit:?}",
        accept_status.trim()
    );
    let pending_at_kill = pending_count(&inst.forge, &fx.forge_keys);
    let grown_at_kill = prikk_bytes(&inst.forge).saturating_sub(base_bytes);
    // The guard: the kill must have landed *inside* the accept. It wrote something (bytes grew) and it had not finished (no claim written,
    // so nothing is pending: prikk 0.56.0 and later write the claims last). A kill before the accept wrote anything, or after it ended,
    // is a missed window, and a missed window fails the test; it never passes silently.
    assert_kill_in_window(tag, grown_at_kill, pending_at_kill, fx.full_growth);
    // The guard for the points inside a record: the container really ends in an incomplete record (prikk names it), and the other points really do not.
    {
        let doctor = prikk(&inst.forge, &fx.forge_keys, &["doctor"]);
        assert_eq!(
            doctor.contains("PRIKK-DOCTOR-OBJECT-CONTAINER-TRAILING-PARTIAL"),
            inside_record,
            "[{tag}] the stop at {fsize} bytes {} an incomplete record (the stop must be {} a record)",
            if inside_record { "left no" } else { "left" },
            if inside_record { "inside" } else { "between" }
        );
    }
    eprintln!(
        "[{tag}] stopped at {fsize} bytes of {} (the accept's exit status {}): {grown_at_kill} of {} bytes written ({} %), {pending_at_kill} of {n} patches pending",
        at_the_limit[0].display(),
        accept_status.trim(),
        fx.full_growth,
        grown_at_kill * 100 / fx.full_growth
    );

    // What the killed process left: an open intent with the first attempt's (empty) list, no revision, no flag.
    {
        let changes = change_store(&inst);
        let open = changes.open_intents(&repo).unwrap();
        assert_eq!(open.len(), 1, "[{tag}] one open intent");
        assert!(
            open[0].pending_before.is_empty(),
            "[{tag}] the first attempt's list"
        );
        assert_eq!(open[0].state, IntentState::Open);
        assert!(
            changes.list_changes(&repo, None).unwrap().is_empty(),
            "[{tag}] a killed accept records nothing"
        );
        assert!(
            !changes.repo_flags(&repo).unwrap().needs_recovery,
            "[{tag}] the killed process could not set the flag"
        );
    }

    // Second start, automatic recovery OFF: the flag is set from the durable lease record; reads work; a new proposal
    // is refused; the administrator's door shows a plan that may run unattended; verify and doctor are clean.
    let mut server = start(&inst.dir, false);
    {
        let f = change_store(&inst).repo_flags(&repo).unwrap();
        assert!(
            f.needs_recovery,
            "[{tag}] the next start flags the repository"
        );
        assert!(
            f.reason
                .unwrap_or_default()
                .contains("stopped during a write")
        );
    }
    let port = server.port;
    let (status, _) = http(
        port,
        "GET",
        "/api/v1/repos/alice/forge/transport/advertise",
        &[],
        b"",
    );
    assert_eq!(status, 200, "[{tag}] reads work");
    let (status, refused) = http(
        port,
        "POST",
        PROPOSE,
        &bearer(),
        &frame(r#"{"title":"x"}"#, &fx.art),
    );
    assert_eq!(status, 503);
    assert!(
        String::from_utf8_lossy(&refused).contains("needs_recovery"),
        "[{tag}]"
    );
    let plan = clean_plan(port);
    assert!(
        plan.contains("\"may_run_unattended\":true"),
        "[{tag}] {plan}"
    );
    assert!(
        plan.contains("\"cause\":{\"code\":\"server_stopped\""),
        "[{tag}] {plan}"
    );
    {
        // What a person would find (printed for the record of the re-baseline: the A2 table).
        let verify = prikk(&inst.forge, &fx.forge_keys, &["verify", "--format", "json"]);
        let doctor = prikk(&inst.forge, &fx.forge_keys, &["doctor"]);
        let unlock = prikk(&inst.forge, &fx.forge_keys, &["unlock"]);
        let summary = doctor
            .lines()
            .find(|l| l.starts_with("issue summary"))
            .unwrap_or("");
        eprintln!(
            "[{tag}] found: sync pending {}; verify ok={} unreached={}; doctor {summary}; locks {}",
            pending_count(&inst.forge, &fx.forge_keys),
            verify.contains("\"ok\": true"),
            verify.matches("object_type").count(),
            unlock.lines().filter(|l| l.ends_with(".lock")).count()
        );
    }
    prikk(&inst.forge, &fx.forge_keys, &["verify"]);
    prikk(&inst.forge, &fx.forge_keys, &["doctor"]);
    assert!(
        prikk(&inst.forge, &fx.forge_keys, &["unlock"]).contains(".lock"),
        "[{tag}] the killed accept left its locks"
    );
    let _ = server.child.kill();
    let _ = server.child.wait();

    // Third start, automatic recovery ON: the server clears the flag by itself.
    let mut server = start(&inst.dir, true);
    let end = Instant::now() + Duration::from_secs(120);
    while flagged(&inst) {
        assert!(
            Instant::now() < end,
            "[{tag}] automatic recovery did not clear the flag; the plan says: {}",
            String::from_utf8_lossy(&http(server.port, "GET", RECOVERY, &bearer(), b"").1)
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    // The flag is cleared by the run's last step; its record is closed an instant later.
    let recoveries = Stores::open(inst.dir.join("db.sqlite"))
        .unwrap()
        .recoveries
        .clone();
    let closed = Instant::now() + Duration::from_secs(20);
    let runs = loop {
        let runs = recoveries.recent(&repo, 5).unwrap();
        if runs.first().is_some_and(|r| r.outcome.is_some()) || Instant::now() > closed {
            break runs;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(runs.len(), 1, "[{tag}] one recovery record");
    assert_eq!(
        (runs[0].actor.as_str(), runs[0].outcome.as_deref()),
        ("automatic", Some("recovered"))
    );
    let recovery_steps: Vec<String> = runs[0].steps.iter().map(|s| s.name.clone()).collect();
    // An accept leaves `active.lock` at once and `objects.lock` after about a second and a half: one lock or two.
    let forced = runs[0]
        .steps
        .iter()
        .filter(|s| s.name == "unlock-force")
        .count();
    assert!(
        (1..=2).contains(&forced),
        "[{tag}] {forced} locks cleared: {recovery_steps:?}"
    );
    assert!(
        runs[0]
            .steps
            .iter()
            .all(|s| s.outcome.as_deref() == Some("ok")),
        "[{tag}] {recovery_steps:?}"
    );
    // prikk 0.57.0 reports what the killed accept left (patches and blobs nothing reaches) as ONE `info` finding of its own code. The
    // strict reader of `doctor` knows it: the run reads it, notes it in its record and goes on. A reader that did not know the code
    // would stop here with the output unreadable, and the flag would not have been cleared.
    let doctor_step = runs[0]
        .steps
        .iter()
        .find(|s| s.name == "doctor")
        .expect("a doctor step");
    assert!(
        doctor_step
            .detail
            .contains("PRIKK-DOCTOR-UNREACHED-CONTENT")
            && doctor_step.detail.contains("unreached content"),
        "[{tag}] the record shows the unreached content: {}",
        doctor_step.detail
    );
    assert!(
        prikk(&inst.forge, &fx.forge_keys, &["unlock"]).contains("no locks currently held"),
        "[{tag}]"
    );
    prikk(&inst.forge, &fx.forge_keys, &["verify"]);
    prikk(&inst.forge, &fx.forge_keys, &["doctor"]);
    assert!(
        change_store(&inst).open_intents(&repo).unwrap().len() == 1,
        "[{tag}] recovery never abandons an intent"
    );

    // The same artifact again: it resumes the intent and records exactly one revision, from the first attempt's list.
    let started = Instant::now();
    let (status, reply) = http(
        server.port,
        "POST",
        PROPOSE,
        &propose_headers(),
        &frame(r#"{"title":"killed","client":"propose-kill/1"}"#, &fx.art),
    );
    let resumed = started.elapsed();
    let reply = String::from_utf8_lossy(&reply).into_owned();
    assert_eq!(status, 201, "[{tag}] {reply}");
    assert_eq!(
        json_num(&reply, "added_count"),
        Some(u64::from(fx.patches)),
        "[{tag}] derived from the first attempt's list: all {n} patches, though {pending_at_kill} were pending when the retry began"
    );
    let change_id = json_str(&reply, "proposal_id").expect("proposal_id");
    let changes = change_store(&inst);
    assert_eq!(
        changes.revisions_of(&change_id).unwrap().len(),
        1,
        "[{tag}] exactly one revision"
    );
    assert_eq!(changes.list_changes(&repo, None).unwrap().len(), 1);
    assert!(changes.open_intents(&repo).unwrap().is_empty());
    assert_eq!(pending_count(&inst.forge, &fx.forge_keys), n);
    if inside_record {
        // The remnant stays in the repository (prikk appended the resend behind it): `verify` is ok, and the repository's page (both
        // languages) does not speak of an incomplete record.
        let v = prikk(&inst.forge, &fx.forge_keys, &["verify", "--format", "json"]);
        assert!(v.contains("\"ok\": true"), "[{tag}] {v}");
        let doctor = prikk(&inst.forge, &fx.forge_keys, &["doctor"]);
        // prikk's two names for the same bytes: before the next write the incomplete end is `…-TRAILING-PARTIAL`; once the resend has appended
        // behind it, `verify` counts it as an interrupted append (`…-OBJECT-INTERRUPTED-APPEND`, "no repair is required"): after the resend it is that.
        assert!(
            doctor.contains("PRIKK-DOCTOR-OBJECT-INTERRUPTED-APPEND"),
            "[{tag}] the remnant is still in the repository, named as an interrupted append"
        );
        for lang in ["en", "ja"] {
            // After the resend prikk names the same bytes `PRIKK-DOCTOR-OBJECT-INTERRUPTED-APPEND` (a warning, "no repair is required"): the second
            // code of a remnant. The plan has no blocker, in either language (read until it has none, for at most 10 s: IS-156).
            let (plan, parsed) = clean_plan_in(server.port, lang, &tag);
            assert_eq!(parsed["plan"]["flagged"], false, "[{tag}/{lang}] {plan}");
            let (status, page) = http(
                server.port,
                "GET",
                "/alice/forge",
                &[("Accept-Language", lang.to_owned())],
                b"",
            );
            let page = String::from_utf8_lossy(&page).into_owned();
            assert_eq!(status, 200, "[{tag}/{lang}] {page}");
            for (what, text) in [("page", &page)] {
                let lower = text.to_lowercase();
                for word in [
                    "trailing",
                    "incomplete record",
                    "remnant",
                    "doctor_problems",
                ] {
                    assert!(
                        !lower.contains(word),
                        "[{tag}/{lang}] the {what} says {word:?}"
                    );
                }
            }
            eprintln!(
                "[{tag}/{lang}] after the resend: plan {} bytes, not flagged, blockers {}, doctor view {}; page {} bytes, nothing about a record",
                plan.len(),
                parsed["plan"]["blockers"],
                parsed["plan"]["doctor"],
                page.len()
            );
        }
    }
    let _ = server.child.kill();
    let _ = server.child.wait();
    Report {
        pending_at_kill,
        recovery_steps,
        resumed,
        inst,
    }
}

fn needs_tools() -> bool {
    if !runs("prikk") || !sandbox_gate::sandbox_works() {
        eprintln!("skipping: needs prikk, prlimit and bubblewrap (with user namespaces)");
        return true;
    }
    false
}

#[test]
fn a_server_killed_in_the_middle_of_a_1000_patch_accept_recovers_by_itself_and_a_resend_records_exactly_one_revision()
 {
    if needs_tools() {
        return;
    }
    let fx = build_kill_fixture("sigkill-1000", 1000);
    // Half way through the appends of the patches (about a tenth of the accept's bytes, the point the test always had): a prefix of the patches
    // stored and no blob.
    let r = kill_and_recover(&fx, "1000", fx.fsize_in_the_patches(50), false);
    eprintln!(
        "1000 patches: killed with {} pending; recovery steps {:?}; the resumed accept took {:?}",
        r.pending_at_kill, r.recovery_steps, r.resumed
    );
}

#[test]
fn recovery_converges_wherever_a_300_patch_accept_is_killed() {
    if needs_tools() {
        return;
    }
    let fx = build_kill_fixture("sigkill-300", 300);
    let n = fx.patches as usize;
    // Four points, two among the appends of the patches and two among the appends of the blobs (the percentages are of the appends to that
    // container: the accept's other writes, one each for the index and the claims, come after both).
    let points = [
        ("patches-25pct", fx.fsize_in_the_patches(25)),
        ("patches-90pct", fx.fsize_in_the_patches(90)),
        ("blobs-25pct", fx.fsize_in_the_blobs(25)),
        ("blobs-90pct", fx.fsize_in_the_blobs(90)),
    ];
    for (tag, fsize) in points {
        let r = kill_and_recover(&fx, tag, fsize, false);
        eprintln!(
            "{tag}: killed with {} of {n} pending; recovery steps {:?}; the resumed accept took {:?}",
            r.pending_at_kill, r.recovery_steps, r.resumed
        );
    }
}

#[test]
fn recovery_converges_unattended_when_a_300_patch_accept_is_stopped_inside_a_record() {
    if needs_tools() {
        return;
    }
    let fx = build_kill_fixture("sigkill-300-inside", 300);
    let n = fx.patches as usize;
    // Two points that are **not** moved to a record boundary: one among the patch appends, one among the blob appends (the odd offsets make a
    // boundary hit improbable, and the guard in `kill_and_recover` fails the test if one was hit). The other four points of the test above stay
    // between records.
    let points = [
        ("patches-inside-a-record", fx.fsize_in_the_patches(60) + 7),
        ("blobs-inside-a-record", fx.fsize_in_the_blobs(60) + 7),
    ];
    for (tag, fsize) in points {
        let r = kill_and_recover(&fx, tag, fsize, true);
        eprintln!(
            "{tag}: killed with {} of {n} pending; recovery steps {:?}; the resumed accept took {:?}",
            r.pending_at_kill, r.recovery_steps, r.resumed
        );
    }
}

/// Twenty more patches on the client's history, built against what the instance's repository has now (its server stopped): the second artifact.
fn followup_artifact(fx: &Fixture, inst: &Instance, count: u32) -> Vec<u8> {
    let (client, client_keys) = (fx.dir.join("client"), fx.dir.join("client-keys"));
    for i in 0..count {
        std::fs::write(
            client.join(format!("g{i}.txt")),
            format!("second {i}\n").repeat(100),
        )
        .unwrap();
        prikk(
            &client,
            &client_keys,
            &["commit", "--from-worktree", "-m", &format!("g{i}")],
        );
    }
    prikk(&client, &client_keys, &["seal", "--allow-no-audit"]);
    let have = fx.dir.join("second.have");
    prikk(
        &inst.forge,
        &fx.forge_keys,
        &[
            "sync",
            "have",
            "heads/main",
            "--output",
            have.to_str().unwrap(),
        ],
    );
    let art_path = fx.dir.join("second.art");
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
    std::fs::read(&art_path).unwrap()
}

/// **A second stop** (F2 of the torn-containers package): the repository already carries the remnant of the first stop, named by prikk an
/// interrupted append now that the resend wrote behind it. A later stop of another accept (inside a record of the blob container, past the old end)
/// flags the repository again, and the recovery **converges unattended**: the old remnant must not stop it. `verify` ok, one more revision after
/// the second resend, and no blocker in the plan of either language afterwards.
#[test]
fn a_second_stop_after_a_stop_inside_a_record_and_its_resend_converges_unattended_as_well() {
    if needs_tools() {
        return;
    }
    let fx = build_kill_fixture("sigkill-300-twice", 300);
    let tag = "twice";
    let first = kill_and_recover(
        &fx,
        "first-stop-inside-a-record",
        fx.fsize_in_the_patches(60) + 7,
        true,
    );
    let inst = first.inst;
    let repo = RepoId::new("r1");
    assert!(
        prikk(&inst.forge, &fx.forge_keys, &["doctor"])
            .contains("PRIKK-DOCTOR-OBJECT-INTERRUPTED-APPEND"),
        "[{tag}] the repository carries the first stop's interrupted append"
    );
    let art2 = followup_artifact(&fx, &inst, 20);
    // A limit past everything the repository holds now: the first file the second accept pushes over it is the blob container (the largest).
    let largest = file_sizes(&inst.forge).values().copied().max().unwrap();
    let fsize = largest + 2_500;
    let _ = std::fs::remove_file(inst.dir.join("stand-in/accept-status"));
    let bin = stand_in_prlimit(&inst.dir, fsize);
    let mut server = start_with(&inst.dir, true, Some(&bin));
    let port = server.port;
    let body = frame(r#"{"title":"second","client":"propose-kill/2"}"#, &art2);
    let sender = std::thread::spawn(move || http(port, "POST", PROPOSE, &propose_headers(), &body));
    let status = wait_for_exit(&mut server.child, Duration::from_secs(300)).unwrap_or_else(|| {
        panic!("[{tag}] the second accept was not stopped by the {fsize} byte limit")
    });
    let _ = server.child.wait();
    let _ = sender.join();
    assert_eq!(status.signal(), Some(9), "[{tag}] {status}");
    let at_the_limit = file_sizes(&inst.forge)
        .values()
        .filter(|len| **len == fsize)
        .count();
    assert_eq!(at_the_limit, 1, "[{tag}] exactly one file is {fsize} bytes");
    let doctor = prikk(&inst.forge, &fx.forge_keys, &["doctor"]);
    eprintln!(
        "[{tag}] the second stop at {fsize} bytes; doctor after it: interrupted append {}, trailing partial {}",
        doctor.contains("PRIKK-DOCTOR-OBJECT-INTERRUPTED-APPEND"),
        doctor.contains("PRIKK-DOCTOR-OBJECT-CONTAINER-TRAILING-PARTIAL")
    );
    assert!(
        doctor.contains("PRIKK-DOCTOR-OBJECT-INTERRUPTED-APPEND"),
        "[{tag}] the old remnant is still there"
    );
    assert_eq!(
        change_store(&inst).list_changes(&repo, None).unwrap().len(),
        1,
        "[{tag}] the first proposal only"
    );

    // Next start, automatic recovery on: the flag is set from the durable lease record and the recovery clears it by itself.
    let server = start(&inst.dir, true);
    let end = Instant::now() + Duration::from_secs(120);
    while flagged(&inst) {
        assert!(
            Instant::now() < end,
            "[{tag}] automatic recovery did not clear the flag; the plan says: {}",
            String::from_utf8_lossy(&http(server.port, "GET", RECOVERY, &bearer(), b"").1)
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let recoveries = Stores::open(inst.dir.join("db.sqlite"))
        .unwrap()
        .recoveries
        .clone();
    let closed = Instant::now() + Duration::from_secs(20);
    let runs = loop {
        let runs = recoveries.recent(&repo, 5).unwrap();
        if runs.first().is_some_and(|r| r.outcome.is_some()) || Instant::now() > closed {
            break runs;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(
        runs.len(),
        2,
        "[{tag}] the first stop's recovery and this one"
    );
    assert_eq!(
        (runs[0].actor.as_str(), runs[0].outcome.as_deref()),
        ("automatic", Some("recovered"))
    );
    assert!(
        runs[0]
            .steps
            .iter()
            .all(|s| s.outcome.as_deref() == Some("ok")),
        "[{tag}] {:?}",
        runs[0].steps
    );
    let doctor_step = runs[0].steps.iter().find(|s| s.name == "doctor").unwrap();
    assert!(
        doctor_step
            .detail
            .contains("PRIKK-DOCTOR-OBJECT-INTERRUPTED-APPEND"),
        "[{tag}] the run's own doctor saw the old remnant and went on: {}",
        doctor_step.detail
    );

    // The second resend: one more revision; `verify` ok; no blocker in either language.
    let (status, reply) = http(
        server.port,
        "POST",
        PROPOSE,
        &propose_headers(),
        &frame(r#"{"title":"second","client":"propose-kill/2"}"#, &art2),
    );
    let reply = String::from_utf8_lossy(&reply).into_owned();
    assert_eq!(status, 201, "[{tag}] {reply}");
    let changes = change_store(&inst);
    assert_eq!(changes.list_changes(&repo, None).unwrap().len(), 2);
    let change_id = json_str(&reply, "proposal_id").expect("proposal_id");
    assert_eq!(
        changes.revisions_of(&change_id).unwrap().len(),
        1,
        "[{tag}] exactly one revision for the second proposal"
    );
    assert!(changes.open_intents(&repo).unwrap().is_empty());
    let v = prikk(&inst.forge, &fx.forge_keys, &["verify", "--format", "json"]);
    assert!(v.contains("\"ok\": true"), "[{tag}] {v}");
    for lang in ["en", "ja"] {
        // no blocker in either language (read until it has none, for at most 10 s: IS-156)
        let (plan, parsed) = clean_plan_in(server.port, lang, &tag);
        assert_eq!(parsed["plan"]["flagged"], false, "[{tag}/{lang}] {plan}");
    }
    let mut server = server;
    let _ = server.child.kill();
    let _ = server.child.wait();
}

// ================================================================================================ a failed accept: refused or incomplete? (D1)

fn running_as_root() -> bool {
    Command::new("id")
        .arg("-u")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "0")
        .unwrap_or(false)
}

/// The regular files under `dir` (the upload area keeps the artifact of an unfinished accept and nothing of a refused one).
fn files_under(dir: &Path) -> usize {
    let mut n = 0;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            n += if p.is_dir() {
                files_under(&p)
            } else {
                usize::from(!p.to_string_lossy().ends_with(".partial"))
            };
        }
    }
    n
}

fn propose_artifact(port: u16, art: &[u8]) -> (u16, String) {
    let (status, reply) = http(
        port,
        "POST",
        PROPOSE,
        &propose_headers(),
        &frame(r#"{"title":"failed","client":"failed-accept/1"}"#, art),
    );
    (status, String::from_utf8_lossy(&reply).into_owned())
}

fn set_mode(dir: &Path, mode: u32) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        std::fs::set_permissions(e.path(), std::fs::Permissions::from_mode(mode)).unwrap();
    }
}

/// An accept that fails **after** it has stored the patches and blobs and **before** it has written the claims (here: the claim
/// container cannot be written) exits 1, changes the store, and leaves `sync pending` as it was. The old rule (pending-only) called that
/// *refused*: "nothing was left". The answer must be *incomplete*: the flag is set, the intent is kept, the artifact is kept; recovery
/// converges; a resend records exactly one revision.
#[test]
fn a_write_error_after_the_patches_are_stored_is_incomplete_and_recovery_and_a_resend_finish_it() {
    if needs_tools() {
        return;
    }
    if running_as_root() {
        eprintln!("skipping: a read-only file is writable by root");
        return;
    }
    let fx = build_fixture("write-error", 3, 10);
    let n = fx.patches as usize;
    let inst = instance(&fx, "ro");
    let repo = RepoId::new("r1");
    let claims = inst.forge.join(".prikk/containers/recognition-claim");
    set_mode(&claims, 0o444);

    let mut server = start(&inst.dir, false);
    let bytes_before = prikk_bytes(&inst.forge);
    let (status, reply) = propose_artifact(server.port, &fx.art);
    assert_eq!(status, 503, "{reply}");
    assert!(reply.contains("incomplete"), "{reply}");
    // The point of the case: the store changed and `sync pending` did not.
    assert!(
        prikk_bytes(&inst.forge) > bytes_before,
        "the patches and blobs were stored"
    );
    assert_eq!(
        pending_count(&inst.forge, &fx.forge_keys),
        0,
        "no claim was written, so nothing is pending"
    );
    // Incomplete: the flag, the open intent, the kept artifact; no revision.
    let changes = change_store(&inst);
    let flags = changes.repo_flags(&repo).unwrap();
    assert!(flags.needs_recovery, "the repository is flagged");
    assert!(
        flags
            .reason
            .clone()
            .unwrap_or_default()
            .contains("did not finish"),
        "{flags:?}"
    );
    assert_eq!(
        changes.open_intents(&repo).unwrap().len(),
        1,
        "the intent is kept"
    );
    assert!(changes.list_changes(&repo, None).unwrap().is_empty());
    assert!(
        files_under(&inst.dir.join("artifacts")) > 0,
        "the artifact of an unfinished accept is kept"
    );
    // verify and doctor: no error (the orphans are information).
    prikk(&inst.forge, &fx.forge_keys, &["verify"]);
    prikk(&inst.forge, &fx.forge_keys, &["doctor"]);
    let _ = server.child.kill();
    let _ = server.child.wait();

    // The cause is repaired; the next start recovers by itself.
    set_mode(&claims, 0o644);
    let mut server = start(&inst.dir, true);
    let end = Instant::now() + Duration::from_secs(120);
    while flagged(&inst) {
        assert!(
            Instant::now() < end,
            "automatic recovery did not clear the flag"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let recoveries = Stores::open(inst.dir.join("db.sqlite"))
        .unwrap()
        .recoveries
        .clone();
    let closed = Instant::now() + Duration::from_secs(20);
    let runs = loop {
        let runs = recoveries.recent(&repo, 5).unwrap();
        if runs.first().is_some_and(|r| r.outcome.is_some()) || Instant::now() > closed {
            break runs;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(
        runs[0].outcome.as_deref(),
        Some("recovered"),
        "{:?}",
        runs[0]
            .steps
            .iter()
            .map(|s| (&s.name, &s.outcome))
            .collect::<Vec<_>>()
    );
    // A resend records exactly one revision, from the first attempt's (empty) list: all the patches are new.
    let (status, reply) = propose_artifact(server.port, &fx.art);
    assert_eq!(status, 201, "{reply}");
    assert_eq!(json_num(&reply, "added_count"), Some(u64::from(fx.patches)));
    let change_id = json_str(&reply, "proposal_id").expect("proposal_id");
    let changes = change_store(&inst);
    assert_eq!(changes.revisions_of(&change_id).unwrap().len(), 1);
    assert!(changes.open_intents(&repo).unwrap().is_empty());
    assert_eq!(pending_count(&inst.forge, &fx.forge_keys), n);
    let _ = server.child.kill();
    let _ = server.child.wait();
}

/// The artifact with one flipped byte whose refusal is "AUTHOR signature does not verify" (found by trying positions against prikk
/// itself on a copy of the forge: a refusal changes nothing).
fn artifact_with_a_bad_author_signature(fx: &Fixture) -> Vec<u8> {
    let probe = fx.dir.join("flip-probe");
    if !probe.exists() {
        let st = Command::new("cp")
            .arg("-a")
            .arg(&fx.forge_pristine)
            .arg(&probe)
            .status()
            .unwrap();
        assert!(st.success());
    }
    let candidate = fx.dir.join("flip-candidate.art");
    for at in (fx.art.len() / 8..fx.art.len()).step_by(3) {
        let mut flipped = fx.art.clone();
        flipped[at] ^= 0x5a;
        std::fs::write(&candidate, &flipped).unwrap();
        let out = Command::new("prikk")
            .args(["sync", "accept", candidate.to_str().unwrap()])
            .current_dir(&probe)
            .env("HOME", &fx.forge_keys)
            .env("XDG_CONFIG_HOME", &fx.forge_keys)
            .output()
            .unwrap();
        if !out.status.success()
            && String::from_utf8_lossy(&out.stderr).contains("AUTHOR signature does not verify")
        {
            return flipped;
        }
    }
    panic!("no flipped byte gave an AUTHOR signature refusal");
}

/// The refusals that leave the store as it was are still *refused*: `422 accept_refused`, no flag, the intent abandoned, nothing kept.
#[test]
fn refusals_that_change_nothing_are_still_refused_with_no_flag() {
    if needs_tools() {
        return;
    }
    let fx = build_fixture("refusals", 3, 10);
    let repo = RepoId::new("r1");
    let truncated = fx.art[..fx.art.len() / 2].to_vec();
    let bad_signature = artifact_with_a_bad_author_signature(&fx);
    for (case, art, over_limit) in [
        ("truncated", truncated, false),
        ("author-signature", bad_signature, false),
        ("over-limit-object", fx.art.clone(), true),
    ] {
        let inst = instance(&fx, case);
        if over_limit {
            // prikk's own bound on one incoming object, set on this copy of the forge.
            prikk(
                &inst.forge,
                &fx.forge_keys,
                &["config", "set", "incoming.max-object-bytes", "100"],
            );
        }
        let before = prikk_bytes(&inst.forge);
        let mut server = start(&inst.dir, false);
        let (status, reply) = propose_artifact(server.port, &art);
        assert_eq!(status, 422, "[{case}] {reply}");
        assert!(reply.contains("accept_refused"), "[{case}] {reply}");
        let changes = change_store(&inst);
        assert!(
            !changes.repo_flags(&repo).unwrap().needs_recovery,
            "[{case}] a refusal sets no flag"
        );
        assert!(
            changes.open_intents(&repo).unwrap().is_empty(),
            "[{case}] the intent is abandoned"
        );
        assert!(changes.list_changes(&repo, None).unwrap().is_empty());
        assert_eq!(
            files_under(&inst.dir.join("artifacts")),
            0,
            "[{case}] the uploaded bytes of a refusal are not kept"
        );
        assert_eq!(
            prikk_bytes(&inst.forge),
            before,
            "[{case}] the store is as it was"
        );
        let _ = server.child.kill();
        let _ = server.child.wait();
    }
}
