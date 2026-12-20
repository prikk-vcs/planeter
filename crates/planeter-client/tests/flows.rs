//! The commands against a stub https server that answers like a planeter server (the advertisement, the have-list, the archive and
//! the propose route are built from a real repository made with real prikk; the propose answer is whatever the test chooses), and
//! the real prikk. Skipped, printing why, without prikk. Unix only: the stub server's repositories and prikk's key directories are
//! made with the shell-free `Command`, but the permissions the token test needs are Unix's.
#![cfg(unix)]

mod common;

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use common::{Reply, Req, Server, ca, full, scratch};
use planeter_client::catalog::Lang;
use planeter_client::{Ctx, http, run};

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

fn have_prikk() -> bool {
    Command::new("prikk")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// A maintainer's repository, and the keyless "server" repository that adopted its key.
struct World {
    dir: PathBuf,
    maintainer: PathBuf,
    keys: PathBuf,
    forge: PathBuf,
    forge_keys: PathBuf,
    key: String,
    key_id: String,
}

fn field(report: &str, name: &str) -> String {
    let v: serde_json::Value = serde_json::from_str(report).unwrap();
    v["maintainer_keys"][0][name].as_str().unwrap().to_owned()
}

fn world(name: &str) -> World {
    let dir = scratch(name);
    let (maintainer, keys, forge, forge_keys) = (
        dir.join("maintainer"),
        dir.join("maintainer-keys"),
        dir.join("forge"),
        dir.join("forge-keys"),
    );
    for d in [&maintainer, &keys, &forge, &forge_keys] {
        std::fs::create_dir_all(d).unwrap();
    }
    prikk(&maintainer, &keys, &["setup"]);
    std::fs::write(maintainer.join("README.md"), b"# stub\n").unwrap();
    prikk(
        &maintainer,
        &keys,
        &["commit", "--from-worktree", "-m", "init"],
    );
    prikk(&maintainer, &keys, &["seal", "--allow-no-audit"]);
    let archive = dir.join("m.archive");
    prikk(
        &maintainer,
        &keys,
        &["archive", "export", archive.to_str().unwrap()],
    );
    prikk(&forge, &forge_keys, &["init", "."]);
    let report = prikk(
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
    let (key, key_id) = (field(&report, "public_key"), field(&report, "key_id"));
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
            &key,
        ],
    );
    prikk(
        &forge,
        &forge_keys,
        &["archive", "import", archive.to_str().unwrap(), "--adopt"],
    );
    World {
        dir,
        maintainer,
        keys,
        forge,
        forge_keys,
        key,
        key_id,
    }
}

impl World {
    fn commit(&self, n: usize, tag: &str) {
        for i in 0..n {
            std::fs::write(
                self.maintainer.join(format!("{tag}-{i}.txt")),
                format!("{tag} {i}\n").repeat(5),
            )
            .unwrap();
            prikk(
                &self.maintainer,
                &self.keys,
                &["commit", "--from-worktree", "-m", &format!("{tag} {i}")],
            );
            prikk(&self.maintainer, &self.keys, &["seal", "--allow-no-audit"]);
        }
    }
    fn tip(&self, repo: &Path, keys: &Path) -> String {
        let v: serde_json::Value = serde_json::from_str(&prikk(
            repo,
            keys,
            &["log", "--format", "json", "--limit", "1"],
        ))
        .unwrap();
        v["blocks"][0]["block_id"].as_str().unwrap().to_owned()
    }
    fn export(&self, repo: &Path, keys: &Path, name: &str) -> Vec<u8> {
        let p = self.dir.join(name);
        let _ = std::fs::remove_file(&p);
        prikk(repo, keys, &["archive", "export", p.to_str().unwrap()]);
        std::fs::read(&p).unwrap()
    }
    fn have(&self) -> Vec<u8> {
        let p = self.dir.join("forge.have");
        let _ = std::fs::remove_file(&p);
        prikk(
            &self.forge,
            &self.forge_keys,
            &[
                "sync",
                "have",
                "heads/main",
                "--output",
                p.to_str().unwrap(),
            ],
        );
        std::fs::read(&p).unwrap()
    }
}

/// What the stub says on the propose route, and what it was sent.
type Propose = Arc<Mutex<Box<dyn FnMut(&Req) -> Reply + Send>>>;

/// What a test turns while the stub is running: the tip's sequence and RefState id, and the bounds the advertisement states.
struct Knobs {
    /// The block the advertised tag `tags/v1` names (`kind: "tag"`, no number: a tag never has one); `None`: the server advertises no tag.
    tag: Mutex<Option<String>>,
    seq: Mutex<Option<u64>>,
    ref_state: Mutex<String>,
    limits: Mutex<serde_json::Value>,
}

impl Knobs {
    fn new() -> Arc<Knobs> {
        Arc::new(Knobs {
            tag: Mutex::new(None),
            seq: Mutex::new(Some(1)),
            ref_state: Mutex::new("rs-1".to_owned()),
            limits: Mutex::new(serde_json::Value::Null),
        })
    }
}

fn stub(
    w: &World,
    archive: Arc<Mutex<Vec<u8>>>,
    etag: Arc<Mutex<String>>,
    tip: String,
    propose: Propose,
) -> Server {
    stub_knobs(
        w,
        archive,
        etag,
        Arc::new(Mutex::new(tip)),
        Knobs::new(),
        propose,
    )
}

fn stub_knobs(
    w: &World,
    archive: Arc<Mutex<Vec<u8>>>,
    etag: Arc<Mutex<String>>,
    tip: Arc<Mutex<String>>,
    knobs: Arc<Knobs>,
    propose: Propose,
) -> Server {
    let have = w.have();
    Server::start(
        "good",
        Arc::new(move |r: &Req| {
            let path = r.path.split('?').next().unwrap_or("");
            match path {
                p if p.ends_with("/transport/advertise") => {
                    let et = etag.lock().unwrap().clone();
                    let mut main = serde_json::json!({
                        "name": "heads/main", "state": "published", "kind": "branch", "closed": false,
                        "tip_block": tip.lock().unwrap().clone(), "ref_state_id": knobs.ref_state.lock().unwrap().clone(),
                        "fetch": [
                            {"kind": "bundle", "ref": "heads/main", "size": null, "etag": "\"b\""},
                            {"kind": "have", "ref": "heads/main", "size": have.len(), "etag": "\"h\""}
                        ]
                    });
                    // A server older than the field says no number at all.
                    if let Some(seq) = *knobs.seq.lock().unwrap() {
                        main["update_seq"] = serde_json::json!(seq);
                    }
                    let mut refs = vec![main];
                    if let Some(block) = knobs.tag.lock().unwrap().clone() {
                        refs.push(serde_json::json!({
                            "name": "tags/v1", "state": "published", "kind": "tag", "closed": null,
                            "tip_block": block, "ref_state_id": null, "update_seq": null,
                            "fetch": [{"kind": "bundle", "ref": "tags/v1", "size": null, "etag": "\"t\""}]
                        }));
                    }
                    let adv = serde_json::json!({
                        "fingerprint": "00112233445566778899aabbccddeeff",
                        "refs": refs,
                        "archive": {"kind": "archive", "ref": null, "size": null, "etag": et},
                        "limits": knobs.limits.lock().unwrap().clone(),
                    });
                    full(
                        200,
                        &[("Content-Type", "application/json")],
                        adv.to_string().as_bytes(),
                    )
                }
                p if p.ends_with("/transport/have") => full(200, &[("ETag", "\"h\"")], &have),
                p if p.ends_with("/transport/fetch") => {
                    let et = etag.lock().unwrap().clone();
                    if r.header("if-none-match") == Some(et.as_str()) {
                        full(304, &[("ETag", &et)], b"")
                    } else {
                        full(200, &[("ETag", &et)], &archive.lock().unwrap())
                    }
                }
                p if p.ends_with("/transport/propose") => (propose.lock().unwrap())(r),
                _ => full(404, &[], b"{}"),
            }
        }),
    )
}

struct Run {
    code: i32,
    out: String,
    err: String,
}

fn client(
    args: &[&str],
    cwd: &Path,
    home: &Path,
    state: &Path,
    stdin: &str,
    interactive: bool,
    extra: &[(&str, &str)],
) -> Run {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut input = Cursor::new(stdin.as_bytes().to_vec());
    let home_s = home.display().to_string();
    let state_s = state.display().to_string();
    // The client's scratch directories go under a directory of this test's own, not the shared /tmp.
    let tmp = state.with_file_name("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let tmp_s = tmp.display().to_string();
    let extra: Vec<(String, String)> = extra
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    let env = move |name: &str| -> Option<String> {
        match name {
            "HOME" | "XDG_CONFIG_HOME" => Some(home_s.clone()),
            "PLANETER_CLIENT_STATE_DIR" => Some(state_s.clone()),
            "TMPDIR" => Some(tmp_s.clone()),
            _ => extra
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.clone()),
        }
    };
    // The real prikk reads its keys from HOME: the client passes the context's HOME and XDG_CONFIG_HOME on to the prikk it starts, so
    // each call below is a different person without a wrapper program (and without writing an executable in a test process).
    let code = {
        let mut ctx = Ctx {
            lang: Lang::SOURCE,
            verbose: false,
            out: &mut out,
            err: &mut err,
            env: &env,
            stdin: &mut input,
            interactive,
            cwd: cwd.to_path_buf(),
            prikk_program: None,
            timeouts: http::Timeouts::default(),
        };
        let mut all: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        all.push("--cacert".into());
        all.push(ca().display().to_string());
        run(&all, &mut ctx)
    };
    Run {
        code,
        out: String::from_utf8_lossy(&out).into_owned(),
        err: String::from_utf8_lossy(&err).into_owned(),
    }
}

fn setup_propose(
    name: &str,
    reply: Box<dyn FnMut(&Req) -> Reply + Send>,
) -> (World, Server, Propose, Arc<Knobs>) {
    let w = world(name);
    let archive = Arc::new(Mutex::new(w.export(
        &w.forge,
        &w.forge_keys,
        "forge.archive",
    )));
    let tip = w.tip(&w.forge, &w.forge_keys);
    let propose: Propose = Arc::new(Mutex::new(reply));
    let knobs = Knobs::new();
    let server = stub_knobs(
        &w,
        archive,
        Arc::new(Mutex::new("\"a1\"".into())),
        Arc::new(Mutex::new(tip)),
        knobs.clone(),
        propose.clone(),
    );
    (w, server, propose, knobs)
}

fn url(s: &Server) -> String {
    format!("https://127.0.0.1:{}/alice/app", s.port)
}

fn token_file(dir: &Path) -> PathBuf {
    let p = dir.join("token");
    std::fs::write(&p, "tok-secret\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
    p
}

#[test]
fn a_key_typed_whole_is_trusted_a_wrong_one_is_told_so_an_empty_line_skips_and_there_is_no_default_yes()
 {
    if !have_prikk() {
        eprintln!("skipping: needs prikk on PATH");
        return;
    }
    let w = world("typed");
    let archive = Arc::new(Mutex::new(w.export(&w.maintainer, &w.keys, "all.archive")));
    let server = stub(
        &w,
        archive,
        Arc::new(Mutex::new("\"a1\"".into())),
        w.tip(&w.maintainer, &w.keys),
        Arc::new(Mutex::new(Box::new(|_: &Req| full(500, &[], b"{}")))),
    );
    let (home, state) = (w.dir.join("reader"), w.dir.join("state"));
    std::fs::create_dir_all(&home).unwrap();
    let grouped: String = w
        .key
        .as_bytes()
        .chunks(8)
        .map(|c| std::str::from_utf8(c).unwrap())
        .collect::<Vec<_>>()
        .join(" ");
    // A wrong key first, then the right one in groups: trusted.
    let dest = w.dir.join("clone-typed");
    let r = client(
        &["clone", &url(&server), dest.to_str().unwrap()],
        &w.dir,
        &home,
        &state,
        &format!("nonsense\n{grouped}\n"),
        true,
        &[],
    );
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(
        r.out.contains(&grouped),
        "the whole key is shown in groups: {}",
        r.out
    );
    assert!(
        r.out.contains("That is not key 1") && r.out.contains("Key 1 is trusted"),
        "{}",
        r.out
    );
    // one key reads in the singular (IS-64), at the call sites
    assert!(
        r.out.contains(
            "This repository carries 1 maintainer key. Only a key you type here is trusted;"
        ) && r.out.contains("Key 1 of 1:")
            && r.out.contains("1 of 1 key is trusted"),
        "{}",
        r.out
    );
    assert!(prikk(&dest, &home, &["trust", "maintainer", "list"]).contains(&w.key_id));
    // An empty line skips the key: nothing is trusted, the clone still lands (as received copies).
    let skipped = w.dir.join("clone-skipped");
    let r = client(
        &["clone", &url(&server), skipped.to_str().unwrap()],
        &w.dir,
        &home,
        &state,
        "\n",
        true,
        &[],
    );
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(
        r.out.contains("Key 1 is skipped") && r.out.contains("0 of 1 key is trusted"),
        "{}",
        r.out
    );
    assert!(!prikk(&skipped, &home, &["trust", "maintainer", "list"]).contains(&w.key_id));
    // Two wrong answers skip the key too; an end of input is an empty answer, never "yes".
    let twice = w.dir.join("clone-twice");
    let r = client(
        &["clone", &url(&server), twice.to_str().unwrap()],
        &w.dir,
        &home,
        &state,
        "x\ny\n",
        true,
        &[],
    );
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(r.out.contains("0 of 1 key is trusted"), "{}", r.out);
    // A key that is a prefix of the real one, or the short id, is not the key.
    let prefix = w.dir.join("clone-prefix");
    let r = client(
        &["clone", &url(&server), prefix.to_str().unwrap()],
        &w.dir,
        &home,
        &state,
        &format!("{}\n{}\n", &w.key[..32], w.key_id),
        true,
        &[],
    );
    assert!(r.out.contains("0 of 1 key is trusted"), "{}", r.out);
}

/// How many times the stub was asked for an archive (a `fetch`).
fn archive_requests(s: &Server) -> usize {
    s.seen()
        .iter()
        .filter(|r| r.path.contains("/transport/fetch"))
        .count()
}

/// A stub that follows shared knobs, and a clone of it made by the client under test.
struct Fetching {
    w: World,
    server: Server,
    archive: Arc<Mutex<Vec<u8>>>,
    etag: Arc<Mutex<String>>,
    tip: Arc<Mutex<String>>,
    knobs: Arc<Knobs>,
    home: PathBuf,
    state: PathBuf,
    dest: PathBuf,
}

fn fetching(name: &str, seq: Option<u64>) -> Fetching {
    fetching_with(name, seq, false)
}

/// As [`fetching`]; with `tag` the maintainer's repository holds `tags/v1` (made before the archive is exported) and the stub advertises it as a tag.
fn fetching_with(name: &str, seq: Option<u64>, tag: bool) -> Fetching {
    let w = world(name);
    if tag {
        prikk(
            &w.maintainer,
            &w.keys,
            &["tag", "create", "tags/v1", "--target", "heads/main"],
        );
    }
    let archive = Arc::new(Mutex::new(w.export(&w.maintainer, &w.keys, "v1.archive")));
    let etag = Arc::new(Mutex::new("\"a1\"".to_owned()));
    let tip = Arc::new(Mutex::new(w.tip(&w.maintainer, &w.keys)));
    let knobs = Knobs::new();
    *knobs.seq.lock().unwrap() = seq;
    if tag {
        *knobs.tag.lock().unwrap() = Some(w.tip(&w.maintainer, &w.keys));
    }
    let server = stub_knobs(
        &w,
        archive.clone(),
        etag.clone(),
        tip.clone(),
        knobs.clone(),
        Arc::new(Mutex::new(Box::new(|_: &Req| full(500, &[], b"{}")))),
    );
    let (home, state) = (w.dir.join("reader"), w.dir.join("state"));
    std::fs::create_dir_all(&home).unwrap();
    let dest = w.dir.join("clone");
    let r = client(
        &[
            "clone",
            &url(&server),
            dest.to_str().unwrap(),
            "--trust-key",
            &w.key,
        ],
        &w.dir,
        &home,
        &state,
        "",
        false,
        &[],
    );
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    Fetching {
        w,
        server,
        archive,
        etag,
        tip,
        knobs,
        home,
        state,
        dest,
    }
}

impl Fetching {
    fn fetch(&self) -> Run {
        client(
            &["fetch"],
            &self.dest,
            &self.home,
            &self.state,
            "",
            false,
            &[],
        )
    }
    /// The maintainer's history grows by `n` patches and the server shows it (a new archive, tip, ETag).
    fn move_on(&self, n: usize, etag: &str) {
        self.w.commit(n, &format!("next-{}", etag.replace('"', "")));
        *self.archive.lock().unwrap() =
            self.w
                .export(&self.w.maintainer, &self.w.keys, "next.archive");
        *self.etag.lock().unwrap() = etag.into();
        *self.tip.lock().unwrap() = self.w.tip(&self.w.maintainer, &self.w.keys);
    }
}

#[test]
fn fetch_lands_a_newer_state_as_received_copies_and_refuses_a_history_that_does_not_continue() {
    if !have_prikk() {
        eprintln!("skipping: needs prikk on PATH");
        return;
    }
    let f = fetching("fetch", Some(1));
    // Nothing changed: a 304.
    let r = f.fetch();
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(r.out.contains("Nothing changed on the server"), "{}", r.out);
    assert!(
        !r.out.contains("how many updates"),
        "the server states its numbers: no fallback sentence: {}",
        r.out
    );
    // The server moves on (a higher number, a history that continues): landed as received copies; the person's branches stay.
    f.move_on(2, "\"a2\"");
    *f.knobs.seq.lock().unwrap() = Some(3);
    *f.knobs.ref_state.lock().unwrap() = "rs-3".into();
    let before = prikk(
        &f.dest,
        &f.home,
        &["log", "--format", "json", "--limit", "1"],
    );
    let r = f.fetch();
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(
        r.out.contains("Fetched the server's state")
            && r.out
                .contains("Next: review what came, then merge it yourself"),
        "{}",
        r.out
    );
    assert_eq!(
        prikk(
            &f.dest,
            &f.home,
            &["log", "--format", "json", "--limit", "1"]
        ),
        before,
        "the person's own branch did not move"
    );
    // A higher number whose history does NOT continue the recorded tip: refused after the download (a trial import), nothing lands.
    let other = world("fetch-other");
    other.commit(1, "elsewhere");
    *f.archive.lock().unwrap() = other.export(&other.maintainer, &other.keys, "other.archive");
    *f.etag.lock().unwrap() = "\"a3\"".into();
    *f.tip.lock().unwrap() = other.tip(&other.maintainer, &other.keys);
    *f.knobs.seq.lock().unwrap() = Some(4);
    *f.knobs.ref_state.lock().unwrap() = "rs-4".into();
    let remotes_before = prikk(
        &f.dest,
        &f.home,
        &["branch", "list", "--all", "--format", "json"],
    );
    let asked = archive_requests(&f.server);
    let r = f.fetch();
    assert_eq!(r.code, 1, "{}{}", r.out, r.err);
    assert!(
        r.err
            .contains("does not continue from the one it showed you before")
            && r.err.contains("nothing was landed"),
        "{}",
        r.err
    );
    assert_eq!(
        archive_requests(&f.server),
        asked + 1,
        "this one is only found by the download"
    );
    assert_eq!(
        prikk(
            &f.dest,
            &f.home,
            &["branch", "list", "--all", "--format", "json"]
        ),
        remotes_before,
        "nothing of a split view reached the repository"
    );
}

#[test]
fn a_lower_number_or_the_same_number_with_another_state_is_refused_before_anything_is_downloaded() {
    if !have_prikk() {
        eprintln!("skipping: needs prikk on PATH");
        return;
    }
    let f = fetching("fetch-numbers", Some(5));
    let asked = archive_requests(&f.server);
    // A lower number: refused, and the stub saw no request for an archive.
    *f.knobs.seq.lock().unwrap() = Some(4);
    *f.etag.lock().unwrap() = "\"a2\"".into();
    let r = f.fetch();
    assert_eq!(r.code, 1, "{}{}", r.out, r.err);
    assert!(
        r.err.contains("at update 4, but it showed update 5 before")
            && r.err.contains("Nothing was downloaded"),
        "{}",
        r.err
    );
    assert_eq!(archive_requests(&f.server), asked, "nothing was fetched");
    // The same number with another RefState id: refused the same way.
    *f.knobs.seq.lock().unwrap() = Some(5);
    *f.knobs.ref_state.lock().unwrap() = "rs-other".into();
    let r = f.fetch();
    assert_eq!(r.code, 1, "{}{}", r.out, r.err);
    assert!(
        r.err
            .contains("at update 5, as it did before, but as a different state"),
        "{}",
        r.err
    );
    assert_eq!(archive_requests(&f.server), asked, "nothing was fetched");
    // The same number and the same state while something else changed (a new archive validator): it is downloaded and landed.
    *f.knobs.ref_state.lock().unwrap() = "rs-1".into();
    let r = f.fetch();
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert_eq!(archive_requests(&f.server), asked + 1);
    // The record never goes down: a lower number is still refused after that.
    *f.knobs.seq.lock().unwrap() = Some(3);
    assert_eq!(f.fetch().code, 1);
}

#[test]
fn an_advertisement_without_numbers_falls_back_to_continuation_and_says_so() {
    if !have_prikk() {
        eprintln!("skipping: needs prikk on PATH");
        return;
    }
    // An older server: no `update_seq`. Nothing was recorded from a number, and the fetch works as it did, with the sentence.
    let f = fetching("fetch-fallback", None);
    f.move_on(1, "\"a2\"");
    let r = f.fetch();
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(
        r.out
            .contains("did not say how many updates a branch has had"),
        "{}",
        r.out
    );
    // And a history that does not continue is still refused in that fallback.
    let other = world("fetch-fallback-other");
    other.commit(1, "elsewhere");
    *f.archive.lock().unwrap() = other.export(&other.maintainer, &other.keys, "o.archive");
    *f.etag.lock().unwrap() = "\"a3\"".into();
    *f.tip.lock().unwrap() = other.tip(&other.maintainer, &other.keys);
    let r = f.fetch();
    assert_eq!(r.code, 1, "{}{}", r.out, r.err);
    assert!(r.err.contains("does not continue"), "{}", r.err);
}

#[test]
fn a_tag_has_no_number_and_that_is_not_said_about_the_server_but_a_branch_without_one_still_is() {
    if !have_prikk() {
        eprintln!("skipping: needs prikk on PATH");
        return;
    }
    // The server numbers its branch and advertises a tag (no number, by nature): nothing about numbers is said, nothing changed or the server moved on.
    let f = fetching_with("fetch-tag", Some(1), true);
    let r = f.fetch();
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(r.out.contains("Nothing changed on the server"), "{}", r.out);
    assert!(!r.out.contains("how many updates"), "{}", r.out);
    f.move_on(1, "\"a2\"");
    *f.knobs.seq.lock().unwrap() = Some(2);
    *f.knobs.ref_state.lock().unwrap() = "rs-2".into();
    let r = f.fetch();
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(r.out.contains("came as received copies"), "{}", r.out);
    assert!(!r.out.contains("how many updates"), "{}", r.out);
    // The tag is still judged by its block: a record whose tag tip the landed history does not hold is the split view the check exists for.
    let file = std::fs::read_dir(&f.state)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            std::fs::read_to_string(p)
                .map(|t| t.contains("\"tags/v1\""))
                .unwrap_or(false)
        })
        .expect("the clone's record names the tag");
    let mut rec: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert!(rec["refs"]["tags/v1"]["tip_block"].is_string());
    rec["refs"]["tags/v1"]["tip_block"] = serde_json::json!("0".repeat(64));
    std::fs::write(&file, rec.to_string()).unwrap();
    f.move_on(1, "\"a3\"");
    *f.knobs.seq.lock().unwrap() = Some(3);
    *f.knobs.ref_state.lock().unwrap() = "rs-3".into();
    let r = f.fetch();
    assert_eq!(r.code, 1, "{}{}", r.out, r.err);
    assert!(
        r.err.contains("tags/v1") && r.err.contains("does not continue"),
        "{}",
        r.err
    );
    // A server that omits the number of its branch is still said to: a tag beside it changes nothing.
    let g = fetching_with("fetch-tag-no-number", None, true);
    g.move_on(1, "\"a2\"");
    let r = g.fetch();
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(
        r.out
            .contains("did not say how many updates a branch has had"),
        "{}",
        r.out
    );
}

#[test]
fn work_over_the_servers_stated_bounds_is_refused_before_any_upload_with_the_servers_number() {
    if !have_prikk() {
        eprintln!("skipping: needs prikk on PATH");
        return;
    }
    let (w, server, _, knobs) = setup_propose("bounds", Box::new(|_| full(500, &[], b"{}")));
    w.commit(2, "work");
    let (state, tok) = (w.dir.join("state"), token_file(&w.dir));
    let go = || {
        client(
            &[
                "propose",
                &url(&server),
                "--title",
                "T",
                "--token-file",
                tok.to_str().unwrap(),
            ],
            &w.maintainer,
            &w.keys,
            &state,
            "",
            false,
            &[],
        )
    };
    let posts = || {
        server
            .seen()
            .iter()
            .filter(|r| r.path.ends_with("/transport/propose"))
            .count()
    };
    // A size bound smaller than the artifact.
    *knobs.limits.lock().unwrap() =
        serde_json::json!({"max_artifact_bytes": 100, "max_objects": 5000});
    let r = go();
    assert_eq!(r.code, 1, "{}{}", r.out, r.err);
    assert!(
        r.err.contains("this server takes at most 100 B at once"),
        "{}",
        r.err
    );
    assert_eq!(posts(), 0, "nothing was uploaded");
    // An object bound smaller than the number of patches: refused before the build.
    *knobs.limits.lock().unwrap() =
        serde_json::json!({"max_artifact_bytes": 104857600, "max_objects": 1});
    let r = go();
    assert_eq!(r.code, 1, "{}{}", r.out, r.err);
    assert!(
        r.err.contains("2 new patches") && r.err.contains("at most 1 at once"),
        "{}",
        r.err
    );
    assert_eq!(posts(), 0);
    // Within the bounds (or with none stated) the send happens.
    *knobs.limits.lock().unwrap() =
        serde_json::json!({"max_artifact_bytes": 104857600, "max_objects": 5000});
    let r = go();
    assert_eq!(posts(), 1, "{}{}", r.out, r.err);
}

fn json_error(
    status: u16,
    code: &str,
    message: &str,
    hint: &str,
    extra: serde_json::Value,
) -> Reply {
    let mut body = serde_json::json!({"code": code, "message": message, "hint": hint});
    for (k, v) in extra.as_object().cloned().unwrap_or_default() {
        body[&k] = v;
    }
    full(
        status,
        &[("Content-Type", "application/json")],
        body.to_string().as_bytes(),
    )
}

#[test]
fn every_refusal_of_the_propose_route_is_one_reason_and_one_remedy_and_the_servers_words_only_under_verbose()
 {
    if !have_prikk() {
        eprintln!("skipping: needs prikk on PATH");
        return;
    }
    let replies: Vec<(&str, u16, &str, serde_json::Value, &[&str])> = vec![
        (
            "incomplete",
            503,
            "incomplete",
            serde_json::json!({"intent": "i-1", "cause": "accept_failed"}),
            &["did not finish taking your work in", "--retry"],
        ),
        // IS-86: one sentence for what each known quota counts and one for what to do, and no word of the wire (`open_proposals`, `count`)
        (
            "quota-open",
            422,
            "quota_exceeded",
            serde_json::json!({"quota": "open_proposals", "limit": 5, "used": 5, "unit": "count"}),
            &[
                "You have 5 open proposals in this repository, and this server allows 5.",
                "Close one of your open proposals, then send this one again.",
            ],
        ),
        (
            "quota-revisions",
            422,
            "quota_exceeded",
            serde_json::json!({"quota": "revisions_per_proposal", "limit": 20, "used": 20, "unit": "count"}),
            &[
                "This proposal has 20 revisions, and one proposal can hold 20.",
                "Open a new proposal for the rest of the work.",
            ],
        ),
        (
            "quota-sent",
            422,
            "quota_exceeded",
            serde_json::json!({"quota": "accepted_bytes", "limit": 104857600u64, "used": 104857600u64, "unit": "bytes"}),
            &[
                "This proposal would take you over your limit for this repository. You have already sent 100.0 MiB, and this server allows 100.0 MiB.",
                "Ask the person who runs the server to raise it.",
            ],
        ),
        (
            "quota-capacity",
            422,
            "quota_exceeded",
            serde_json::json!({"quota": "repository_capacity", "limit": 1073741824u64, "used": 1073741824u64, "unit": "bytes"}),
            &[
                "This proposal would take this repository over its limit for proposals. They take 1.0 GiB now, and this server allows 1.0 GiB.",
                "Ask the person who runs the server to raise it.",
            ],
        ),
        (
            "quota-unknown",
            422,
            "quota_exceeded",
            serde_json::json!({"quota": "something_new", "limit": 3, "used": 3, "unit": "count"}),
            &[
                "You have reached a limit on this server: 3 count for something_new, and 3 are used.",
                "this program does not know what would lift it",
            ],
        ),
        (
            "recovery",
            503,
            "needs_recovery",
            serde_json::json!({}),
            &["repairing this repository"],
        ),
        (
            "declared",
            422,
            "declaration_misses_added",
            serde_json::json!({}),
            &["does not match what the artifact holds"],
        ),
        (
            "base",
            422,
            "base_unknown",
            serde_json::json!({}),
            &["does not know the point your work was built on"],
        ),
        (
            "big",
            413,
            "payload_too_large",
            serde_json::json!({}),
            &["will not take this much at once"],
        ),
        (
            "memory",
            422,
            "too_large",
            serde_json::json!({}),
            &["cannot take work of this size right now"],
        ),
        (
            "closed",
            422,
            "proposal_not_open",
            serde_json::json!({}),
            &["no longer open"],
        ),
        (
            "rate",
            429,
            "rate_limited",
            serde_json::json!({}),
            &["asked too often", "Wait 17 seconds"],
        ),
        (
            "notoken",
            401,
            "unauthorized",
            serde_json::json!({}),
            &["did not accept the token"],
        ),
        (
            "forbidden",
            403,
            "forbidden",
            serde_json::json!({}),
            &["You may not do this on this repository"],
        ),
        (
            "missing",
            404,
            "not_found",
            serde_json::json!({}),
            &["no such repository, or you may not read it"],
        ),
    ];
    for (name, status, code, extra, want) in replies {
        let body = json_error(
            status,
            code,
            "SERVER-WORDS-MESSAGE.",
            "SERVER-WORDS-HINT.",
            extra,
        );
        let Reply::Full {
            status: st,
            headers,
            body,
        } = body
        else {
            unreachable!()
        };
        let mut headers = headers;
        if status == 429 {
            headers.push(("Retry-After".into(), "17".into()));
        }
        let (w, server, _, _) = setup_propose(
            &format!("refusal-{name}"),
            Box::new(move |_| Reply::Full {
                status: st,
                headers: headers.clone(),
                body: body.clone(),
            }),
        );
        w.commit(1, "work");
        let (state, tok) = (w.dir.join("state"), token_file(&w.dir));
        let r = client(
            &[
                "propose",
                &url(&server),
                "--title",
                "T",
                "--token-file",
                tok.to_str().unwrap(),
            ],
            &w.maintainer,
            &w.keys,
            &state,
            "",
            false,
            &[],
        );
        assert_eq!(r.code, 1, "{name}: {}{}", r.out, r.err);
        for phrase in want {
            assert!(
                r.err.contains(phrase),
                "{name}: {phrase:?} not in {}",
                r.err
            );
        }
        if name.starts_with("quota-") && name != "quota-unknown" {
            for wire in [
                "open_proposals",
                "revisions_per_proposal",
                "accepted_bytes",
                "repository_capacity",
                " count",
                " bytes",
            ] {
                assert!(
                    !r.err.contains(wire),
                    "{name}: the wire word {wire:?} is not for a person: {}",
                    r.err
                );
            }
        }
        assert!(
            !r.err.contains("SERVER-WORDS"),
            "{name}: the server's own text is only for --verbose: {}",
            r.err
        );
        assert!(!r.err.contains("tok-secret") && !r.out.contains("tok-secret"));
        let v = client(
            &[
                "propose",
                &url(&server),
                "--title",
                "T",
                "--token-file",
                tok.to_str().unwrap(),
                "--verbose",
            ],
            &w.maintainer,
            &w.keys,
            &state,
            "",
            false,
            &[],
        );
        if !["rate", "notoken", "forbidden", "missing"].contains(&name) || name == "rate" {
            assert!(
                v.err.contains("(detail)") || name == "incomplete",
                "{name}: {}",
                v.err
            );
        }
    }
}

#[test]
fn an_unfinished_send_is_only_repeated_when_asked_and_a_success_is_said_in_plain_words() {
    if !have_prikk() {
        eprintln!("skipping: needs prikk on PATH");
        return;
    }
    let calls = Arc::new(Mutex::new(0u32));
    let c2 = calls.clone();
    let (w, server, _, _) = setup_propose(
        "retry",
        Box::new(move |_| {
            let mut n = c2.lock().unwrap();
            *n += 1;
            if *n == 1 {
                json_error(
                    503,
                    "incomplete",
                    "The server did not finish.",
                    "Send it again.",
                    serde_json::json!({"intent": "i-1"}),
                )
            } else {
                full(
                    201,
                    &[("Content-Type", "application/json")],
                    br#"{"proposal_id":"c-42","revision":{"id":"r-1","seq":1},"created_proposal":true,"already_recorded":false,"added_count":1,"message":"held."}"#,
                )
            }
        }),
    );
    w.commit(1, "work");
    let (state, tok) = (w.dir.join("state"), token_file(&w.dir));
    let args = |extra: &[&'static str]| -> Vec<String> {
        let mut a = vec![
            "propose".to_owned(),
            url(&server),
            "--title".into(),
            "T".into(),
            "--token-file".into(),
            tok.display().to_string(),
        ];
        a.extend(extra.iter().map(|s| (*s).to_owned()));
        a
    };
    let go = |extra: &[&'static str]| {
        let a = args(extra);
        let a: Vec<&str> = a.iter().map(String::as_str).collect();
        client(&a, &w.maintainer, &w.keys, &state, "", false, &[])
    };
    let first = go(&[]);
    assert_eq!(first.code, 1, "{}{}", first.out, first.err);
    assert_eq!(*calls.lock().unwrap(), 1);
    // The same work again, without --retry: refused here, nothing is sent.
    let second = go(&[]);
    assert_eq!(second.code, 1, "{}{}", second.out, second.err);
    assert!(second.err.contains("--retry"), "{}", second.err);
    assert_eq!(*calls.lock().unwrap(), 1, "no silent re-send");
    // With --retry it is sent once more, and the success is plain: the next step is named, nothing says sealed or merged.
    let third = go(&["--retry"]);
    assert_eq!(third.code, 0, "{}{}", third.out, third.err);
    assert_eq!(*calls.lock().unwrap(), 2);
    assert!(third.out.contains("Proposed as proposal #c-42 (revision 1). Your work is held for review on this server; no branch has changed. Reviewers can see it at https://127.0.0.1:"), "{}", third.out);
    assert!(
        third.out.contains("/alice/app/proposals/c-42"),
        "{}",
        third.out
    );
    // The record is cleared by the success: the same work is simply sent again next time (the server decides it is a repeat).
    let fourth = go(&[]);
    assert_eq!(fourth.code, 0, "{}{}", fourth.out, fourth.err);
    assert_eq!(*calls.lock().unwrap(), 3);
}

#[test]
fn a_redirect_from_the_propose_route_is_reported_and_not_followed_and_the_sent_body_is_exactly_the_framing()
 {
    if !have_prikk() {
        eprintln!("skipping: needs prikk on PATH");
        return;
    }
    let seen: Arc<Mutex<Vec<Req>>> = Arc::new(Mutex::new(Vec::new()));
    let s2 = seen.clone();
    let (w, server, _, _) = setup_propose(
        "redirect",
        Box::new(move |r| {
            s2.lock().unwrap().push(r.clone());
            full(
                307,
                &[("Location", "https://elsewhere.example/propose")],
                b"",
            )
        }),
    );
    w.commit(2, "work");
    let (state, tok) = (w.dir.join("state"), token_file(&w.dir));
    let r = client(
        &[
            "propose",
            &url(&server),
            "--title",
            "T",
            "--description-file",
            w.maintainer.join("work-0.txt").to_str().unwrap(),
            "--token-file",
            tok.to_str().unwrap(),
        ],
        &w.maintainer,
        &w.keys,
        &state,
        "",
        false,
        &[],
    );
    assert_eq!(r.code, 3, "{}{}", r.out, r.err);
    assert!(r.err.contains("never follows"), "{}", r.err);
    let sent = seen.lock().unwrap().clone();
    assert_eq!(
        sent.len(),
        1,
        "one request, no second one to the redirect target"
    );
    let body = &sent[0].body;
    assert!(body.starts_with(b"PLANETER-PROPOSE-1\n"));
    let m = u64::from_be_bytes(body[19..27].try_into().unwrap()) as usize;
    let meta: serde_json::Value = serde_json::from_slice(&body[27..27 + m]).unwrap();
    assert_eq!(meta["title"], "T");
    assert_eq!(meta["target_ref"], "heads/main");
    assert_eq!(meta["declared_patches"].as_array().unwrap().len(), 2);
    assert_eq!(
        meta["base"].as_str().unwrap(),
        w.tip(&w.forge, &w.forge_keys)
    );
    assert!(meta["description"].as_str().unwrap().starts_with("work 0"));
    assert!(
        meta["client"]
            .as_str()
            .unwrap()
            .starts_with("planeter-client/")
    );
    assert!(meta.get("proposal").is_none());
    assert_eq!(
        sent[0]
            .header("content-length")
            .unwrap()
            .parse::<usize>()
            .unwrap(),
        body.len()
    );
    assert_eq!(sent[0].header("authorization"), Some("Bearer tok-secret"));
}

#[test]
fn a_token_file_other_users_can_read_is_not_used_and_without_a_token_a_send_is_not_attempted() {
    if !have_prikk() {
        eprintln!("skipping: needs prikk on PATH");
        return;
    }
    let (w, server, _, _) = setup_propose("tokenfile", Box::new(|_| full(500, &[], b"{}")));
    w.commit(1, "work");
    let state = w.dir.join("state");
    let open = w.dir.join("open-token");
    std::fs::write(&open, "tok-secret\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o644)).unwrap();
    let r = client(
        &[
            "propose",
            &url(&server),
            "--title",
            "T",
            "--token-file",
            open.to_str().unwrap(),
        ],
        &w.maintainer,
        &w.keys,
        &state,
        "",
        false,
        &[],
    );
    assert_eq!(r.code, 5, "{}{}", r.out, r.err);
    assert!(
        r.err.contains("can be read by other users") && r.err.contains("chmod 600"),
        "{}",
        r.err
    );
    assert!(!r.err.contains("tok-secret"));
    let r = client(
        &["propose", &url(&server), "--title", "T"],
        &w.maintainer,
        &w.keys,
        &state,
        "",
        false,
        &[],
    );
    assert_eq!(r.code, 2, "{}{}", r.out, r.err);
    assert!(r.err.contains("Proposing needs a token"), "{}", r.err);
    // The token from the environment is used.
    let r = client(
        &["propose", &url(&server), "--title", "T"],
        &w.maintainer,
        &w.keys,
        &state,
        "",
        false,
        &[("PLANETER_TOKEN", "tok-secret")],
    );
    assert_eq!(r.code, 1, "{}{}", r.out, r.err);
    // A dry run needs no token and sends nothing.
    let r = client(
        &["propose", &url(&server), "--dry-run"],
        &w.maintainer,
        &w.keys,
        &state,
        "",
        false,
        &[],
    );
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(r.out.contains("Dry run: nothing was sent"), "{}", r.out);
    // one new patch reads in the singular (IS-64), at the call sites: the step line and the dry run's line
    assert!(
        r.out.contains("1 patch is new, on top of")
            && r.out.contains("This would propose 1 patch ("),
        "{}",
        r.out
    );
}

/// The metadata of the one propose request a stub saw (the JSON between the framing's length and the artifact).
fn sent_meta(seen: &Arc<Mutex<Vec<Req>>>) -> serde_json::Value {
    let sent = seen.lock().unwrap().clone();
    let sent: Vec<&Req> = sent
        .iter()
        .filter(|r| r.path.ends_with("/transport/propose"))
        .collect();
    assert_eq!(sent.len(), 1, "one propose request");
    let body = &sent[0].body;
    assert!(body.starts_with(b"PLANETER-PROPOSE-1\n"));
    let m = u64::from_be_bytes(body[19..27].try_into().unwrap()) as usize;
    serde_json::from_slice(&body[27..27 + m]).unwrap()
}

#[test]
fn a_revision_of_an_existing_proposal_sends_the_proposal_and_never_a_target_a_title_or_a_description()
 {
    if !have_prikk() {
        eprintln!("skipping: needs prikk on PATH");
        return;
    }
    let seen: Arc<Mutex<Vec<Req>>> = Arc::new(Mutex::new(Vec::new()));
    let s2 = seen.clone();
    let (w, server, _, _) = setup_propose(
        "revision-meta",
        Box::new(move |r| {
            s2.lock().unwrap().push(r.clone());
            full(
                200,
                &[("Content-Type", "application/json")],
                br#"{"proposal_id":"c-42","revision":{"id":"r-2","seq":2},"created_proposal":false,"already_recorded":false,"added_count":1,"message":"held."}"#,
            )
        }),
    );
    w.commit(1, "more work");
    let (state, tok) = (w.dir.join("state"), token_file(&w.dir));
    let r = client(
        &[
            "propose",
            &url(&server),
            "--proposal",
            "c-42",
            "--token-file",
            tok.to_str().unwrap(),
        ],
        &w.maintainer,
        &w.keys,
        &state,
        "",
        false,
        &[],
    );
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(
        r.out.contains("Added as revision 2 of proposal #c-42"),
        "{}",
        r.out
    );
    let meta = sent_meta(&seen);
    assert_eq!(meta["proposal"], "c-42");
    for field in ["target_ref", "title", "description"] {
        assert!(
            meta.get(field).is_none(),
            "{field} is the proposal's own and is not sent with a proposal id: {meta}"
        );
    }
    assert!(meta["base"].is_string() && meta["declared_patches"].is_array());
    assert!(
        meta["client"]
            .as_str()
            .unwrap()
            .starts_with("planeter-client/")
    );
}

#[test]
fn a_title_or_a_description_with_a_proposal_id_is_refused_here_before_any_request_in_both_languages()
 {
    if !have_prikk() {
        eprintln!("skipping: needs prikk on PATH");
        return;
    }
    let (w, server, _, _) = setup_propose("revision-keeps", Box::new(|_| full(500, &[], b"{}")));
    w.commit(1, "more work");
    let (state, tok) = (w.dir.join("state"), token_file(&w.dir));
    let description = w.dir.join("description.txt");
    std::fs::write(&description, "a description\n").unwrap();
    let missing = w.dir.join("no-such-description.txt");
    let address = url(&server);
    for (extra, lang, phrase) in [
        (
            vec!["--title", "A new title"],
            "en",
            "A revision keeps the title and the description of the proposal it is added to",
        ),
        (
            vec!["--description-file", description.to_str().unwrap()],
            "en",
            "cannot be used with --proposal",
        ),
        // the description file is not even read: its being missing is not what is said
        (
            vec!["--description-file", missing.to_str().unwrap()],
            "en",
            "cannot be used with --proposal",
        ),
        (
            vec!["--title", "新しいタイトル"],
            "ja",
            "追加先の提案のタイトルと説明がそのまま使われます",
        ),
    ] {
        let mut args = vec![
            "propose",
            &address,
            "--proposal",
            "c-42",
            "--token-file",
            tok.to_str().unwrap(),
            "--lang",
            lang,
        ];
        args.extend(extra);
        let r = client(&args, &w.maintainer, &w.keys, &state, "", false, &[]);
        assert_eq!(r.code, 2, "a usage refusal: {}{}", r.out, r.err);
        assert!(r.err.contains(phrase), "{phrase:?} not in {}", r.err);
        assert!(!r.err.contains("tok-secret"));
    }
    assert!(
        server.seen().is_empty(),
        "refused before any request: the server saw {:?}",
        server.seen().iter().map(|r| &r.path).collect::<Vec<_>>()
    );
}

#[test]
fn the_reason_of_a_refused_request_reaches_the_verbose_detail_and_only_there() {
    if !have_prikk() {
        eprintln!("skipping: needs prikk on PATH");
        return;
    }
    let (w, server, _, _) = setup_propose(
        "reason-detail",
        Box::new(|_| {
            json_error(
                400,
                "invalid_request",
                "The request is malformed.",
                "Fix the field named in the reason and send the proposal again.",
                serde_json::json!({"reason": "fields_for_existing_proposal"}),
            )
        }),
    );
    w.commit(1, "work");
    let (state, tok) = (w.dir.join("state"), token_file(&w.dir));
    let run = |verbose: bool| {
        let mut a = vec![
            "propose",
            "X",
            "--title",
            "T",
            "--token-file",
            tok.to_str().unwrap(),
        ];
        let u = url(&server);
        a[1] = &u;
        if verbose {
            a.push("--verbose");
        }
        client(&a, &w.maintainer, &w.keys, &state, "", false, &[])
    };
    let quiet = run(false);
    assert_eq!(quiet.code, 1, "{}{}", quiet.out, quiet.err);
    assert!(
        !quiet.err.contains("fields_for_existing_proposal"),
        "the reason is for --verbose: {}",
        quiet.err
    );
    let loud = run(true);
    assert!(
        loud.err.contains("(detail)")
            && loud.err.contains("[reason: fields_for_existing_proposal]"),
        "{}",
        loud.err
    );
}

// ------------------------------------------------------------------------------------------------ IS-62 and RFC 008 D-10 (0.8.0)

/// A second clone of the same repository on the same machine (the same home, the same state directory).
fn second_clone(f: &Fetching, name: &str) -> PathBuf {
    let dest = f.w.dir.join(name);
    let r = client(
        &[
            "clone",
            &url(&f.server),
            dest.to_str().unwrap(),
            "--trust-key",
            &f.w.key,
        ],
        &f.w.dir,
        &f.home,
        &f.state,
        "",
        false,
        &[],
    );
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    dest
}

fn fetch_in(f: &Fetching, dir: &Path, extra: &[&str]) -> Run {
    let mut args = vec!["fetch"];
    args.extend_from_slice(extra);
    client(&args, dir, &f.home, &f.state, "", false, &[])
}

/// IS-62, the measurement's `r5c` case: two clones of one repository. The first fetches the new state; the second's first fetch must
/// fetch it too — before 0.8.0 the record of the address was shared, so it said "Nothing changed" about a state it had never seen.
#[test]
fn a_second_clone_of_one_repository_fetches_its_own_state_and_is_not_told_nothing_changed() {
    if !have_prikk() {
        eprintln!("skipping: needs prikk on PATH");
        return;
    }
    let f = fetching("is62-two", Some(1));
    let b = second_clone(&f, "clone-b");
    f.move_on(2, "\"a2\"");
    *f.knobs.seq.lock().unwrap() = Some(3);
    *f.knobs.ref_state.lock().unwrap() = "rs-3".into();
    // clone A fetches: it lands
    let asked = archive_requests(&f.server);
    let a = f.fetch();
    assert_eq!(a.code, 0, "{}{}", a.out, a.err);
    assert_eq!(archive_requests(&f.server), asked + 1);
    // clone B's first fetch: it fetches too (the archive is asked for, and it lands)
    let r = fetch_in(&f, &b, &[]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(
        !r.out.contains("Nothing changed on the server"),
        "B was told nothing changed about a state it never saw: {}",
        r.out
    );
    assert_eq!(
        archive_requests(&f.server),
        asked + 2,
        "B asked for the archive"
    );
    let received = prikk(
        &b,
        &f.home,
        &[
            "log",
            "--format",
            "json",
            "--ref",
            "remotes/heads/main",
            "--limit",
            "1",
        ],
    );
    let want = f.w.tip(&f.w.maintainer, &f.w.keys);
    assert!(
        received.contains(&want),
        "B has the new state as a received copy"
    );
    // and now both are up to date: the next fetch of each is a 304
    assert!(
        fetch_in(&f, &b, &[])
            .out
            .contains("Nothing changed on the server")
    );
    assert!(f.fetch().out.contains("Nothing changed on the server"));
}

/// The state directory after a clone: the freshness records are per clone (one file each), `clones.json` is the map.
fn record_files(state: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(state)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|n| n != "clones.json"))
        .collect();
    v.sort();
    v
}

#[test]
fn each_clone_has_its_own_record_and_the_old_record_of_the_address_is_used_only_by_the_one_clone_that_can_have_written_it()
 {
    if !have_prikk() {
        eprintln!("skipping: needs prikk on PATH");
        return;
    }
    let f = fetching("is62-legacy", Some(1));
    // after one clone: one record, named for the clone as well as the address
    let files = record_files(&f.state);
    assert_eq!(files.len(), 1, "{files:?}");
    let new_name = files[0].file_name().unwrap().to_string_lossy().into_owned();
    // the old form: `<address>.json`, keyed by the address alone (what 0.7.0 and before wrote)
    let url_text = url(&f.server);
    let legacy_name = format!(
        "{}.json",
        url_text
            .trim_start_matches("https://")
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-') {
                c
            } else {
                '_'
            })
            .collect::<String>()
    );
    assert_ne!(
        new_name, legacy_name,
        "the clone's record is not the address's"
    );
    let record = std::fs::read_to_string(&files[0]).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&record).unwrap();
    v["key"] = serde_json::json!(url_text);
    let legacy = serde_json::to_string_pretty(&v).unwrap();

    // 1. Exactly one clone made from the address, and it is this one: the old record is read, as it always was (a 304).
    std::fs::remove_file(&files[0]).unwrap();
    std::fs::write(f.state.join(&legacy_name), &legacy).unwrap();
    let r = f.fetch();
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(r.out.contains("Nothing changed on the server"), "{}", r.out);
    // and from here it has a record of its own again
    assert_eq!(
        record_files(&f.state).len(),
        2,
        "{:?}",
        record_files(&f.state)
    );

    // 2. Two clones made from the address: the old record is the last writer's, which one is not known, so neither uses it: each does a
    // full fetch, which is always safe (and says what a fetch says).
    let b = second_clone(&f, "clone-b");
    for p in record_files(&f.state) {
        if p.file_name().unwrap() != legacy_name.as_str() {
            std::fs::remove_file(p).unwrap();
        }
    }
    let asked = archive_requests(&f.server);
    let r = f.fetch();
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(
        !r.out.contains("Nothing changed on the server"),
        "{}",
        r.out
    );
    let r = fetch_in(&f, &b, &[]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(
        !r.out.contains("Nothing changed on the server"),
        "{}",
        r.out
    );
    assert_eq!(archive_requests(&f.server), asked + 2, "a full fetch each");
    // the old file is never rewritten and never deleted by a fetch
    assert_eq!(
        std::fs::read_to_string(f.state.join(&legacy_name)).unwrap(),
        legacy
    );
}

#[test]
fn a_directory_that_was_moved_is_not_a_clone_this_program_knows_and_nothing_is_skipped() {
    if !have_prikk() {
        eprintln!("skipping: needs prikk on PATH");
        return;
    }
    let f = fetching("is62-moved", Some(1));
    let moved = f.w.dir.join("clone-moved");
    std::fs::rename(&f.dest, &moved).unwrap();
    let r = fetch_in(&f, &moved, &[]);
    // the program remembers clones by their directory: a moved one is refused with the usual sentence, never "nothing changed"
    assert_eq!(r.code, 2, "{}{}", r.out, r.err);
    assert!(!r.out.contains("Nothing changed"), "{}", r.out);
    // a new clone made at the new place has its own record and fetches
    let again = second_clone(&f, "clone-again");
    f.move_on(1, "\"a2\"");
    *f.knobs.seq.lock().unwrap() = Some(2);
    let r = fetch_in(&f, &again, &[]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(!r.out.contains("Nothing changed"), "{}", r.out);
}

const MOVED_EN: &str = "The project's branch moved on the server. A fresh clone has it exactly; to follow it in this clone, merge it yourself with prikk (this makes your own commit, not the server's).";

/// RFC 008 D-10: after a fetch that landed a project branch that moved, one sentence says what a person does.
#[test]
fn after_a_fetch_that_landed_a_moved_branch_the_sentence_is_said_in_both_languages_and_never_when_nothing_moved()
 {
    if !have_prikk() {
        eprintln!("skipping: needs prikk on PATH");
        return;
    }
    let f = fetching("d10", Some(1));
    // nothing moved: a 304, no sentence
    let r = f.fetch();
    assert!(r.out.contains("Nothing changed on the server"), "{}", r.out);
    assert!(!r.out.contains("moved on the server"), "{}", r.out);
    // the person has work of their own on heads/main, so their tip is not the project's: still, when the project's branch did not move,
    // the sentence is not said (the same tip, another validator: something else changed, and it is landed)
    std::fs::write(f.dest.join("mine.txt"), "my own work\n").unwrap();
    prikk(
        &f.dest,
        &f.w.keys,
        &["commit", "--from-worktree", "-m", "mine"],
    );
    prikk(&f.dest, &f.w.keys, &["seal", "--allow-no-audit"]);
    *f.etag.lock().unwrap() = "\"a1b\"".into();
    *f.knobs.seq.lock().unwrap() = Some(2);
    let r = f.fetch();
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(
        !r.out.contains("moved on the server"),
        "the branch did not move: {}",
        r.out
    );
    // a delivery replaced the branch: a new state with a new tip. English first
    let b = second_clone(&f, "clone-b");
    f.move_on(2, "\"a2\"");
    *f.knobs.seq.lock().unwrap() = Some(4);
    *f.knobs.ref_state.lock().unwrap() = "rs-4".into();
    let r = f.fetch();
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(r.out.contains(MOVED_EN), "{}", r.out);
    // the sentence stands before "Next: …" and after what was landed
    let at = |needle: &str| {
        r.out
            .find(needle)
            .unwrap_or_else(|| panic!("{needle}: {}", r.out))
    };
    assert!(
        at("Fetched the server's state") < at(MOVED_EN)
            && at(MOVED_EN) < at("Next: review what came")
    );
    // the other clone, in Japanese
    let r = client(
        &["fetch", "--lang", "ja"],
        &b,
        &f.home,
        &f.state,
        "",
        false,
        &[],
    );
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(
        r.out
            .contains("サーバーのプロジェクトのブランチが進みました。"),
        "{}",
        r.out
    );
    assert!(
        !r.out.contains("moved on the server"),
        "one language at a time: {}",
        r.out
    );
    // and the next fetch: nothing moved, no sentence
    let r = f.fetch();
    assert!(
        r.out.contains("Nothing changed on the server") && !r.out.contains("moved on the server"),
        "{}",
        r.out
    );
}

// ------------------------------------------------------------------------------------------------ IS-61: the reason of a refused proposal

/// One refusal `400 invalid_request` with `reason`, through the real client against the stand-in server: without `--verbose` the person reads
/// one sentence of what is wrong and one of what to do (never the server's own hint, and no `(detail)`); with `--verbose` the raw reason is
/// still there.
fn a_reason_is_a_sentence(reason: &'static str, sentence: &str, says_the_word: bool) {
    if !have_prikk() {
        eprintln!("skipping: needs prikk on PATH");
        return;
    }
    let (w, server, _, _) = setup_propose(
        &format!("reason-{reason}"),
        Box::new(move |_| {
            json_error(
                400,
                "invalid_request",
                "The request is malformed.",
                "Fix the field named in the reason and send the proposal again.",
                serde_json::json!({ "reason": reason }),
            )
        }),
    );
    w.commit(1, "work");
    let (state, tok) = (w.dir.join("state"), token_file(&w.dir));
    let run = |verbose: bool| {
        let u = url(&server);
        let mut a = vec![
            "propose",
            u.as_str(),
            "--title",
            "T",
            "--token-file",
            tok.to_str().unwrap(),
        ];
        if verbose {
            a.push("--verbose");
        }
        client(&a, &w.maintainer, &w.keys, &state, "", false, &[])
    };
    let quiet = run(false);
    assert_eq!(quiet.code, 1, "{}{}", quiet.out, quiet.err);
    assert!(
        quiet.err.contains(sentence),
        "{reason}: {sentence:?} not in {}",
        quiet.err
    );
    assert!(
        !quiet.err.contains("Fix the field named") && !quiet.err.contains("(detail)"),
        "{reason}: the server's own words are for --verbose: {}",
        quiet.err
    );
    assert_eq!(
        quiet.err.contains(reason),
        says_the_word,
        "{reason}: the word itself is said only where it helps: {}",
        quiet.err
    );
    let loud = run(true);
    assert!(
        loud.err.contains(sentence) && loud.err.contains(&format!("[reason: {reason}]")),
        "{reason}: {}",
        loud.err
    );
}

macro_rules! reason_tests {
    ($($name:ident: $reason:literal, $word:literal => $sentence:literal;)*) => {
        $(
            #[test]
            fn $name() {
                a_reason_is_a_sentence($reason, $sentence, $word == "word");
            }
        )*
    };
}

reason_tests! {
    reason_title_required: "title_required", "no" => "A new proposal needs a title, and the title you gave is empty";
    reason_title_too_long: "title_too_long", "no" => "The title is longer than this server takes. Give a shorter title with --title.";
    reason_description_too_long: "description_too_long", "no" => "The description is longer than this server takes.";
    reason_target_ref_invalid: "target_ref_invalid", "no" => "as the name of a branch to propose to. Give a plain branch name with --ref.";
    reason_proposal_id_invalid: "proposal_id_invalid", "no" => "is not written like the id of a proposal of this server.";
    reason_fields_for_existing_proposal: "fields_for_existing_proposal", "no" => "A new revision keeps the title, the description and the branch of its proposal";
    reason_too_many_patch_ids: "too_many_patch_ids", "no" => "more new patches than one proposal can carry, and no setting of the server raises this limit.";
    reason_base_invalid: "base_invalid", "word" => "did not take the proposal as planeter-client wrote it (the reason it gave: base_invalid)";
    reason_patch_id_invalid: "patch_id_invalid", "word" => "did not take the proposal as planeter-client wrote it (the reason it gave: patch_id_invalid)";
    reason_client_invalid: "client_invalid", "word" => "did not take the proposal as planeter-client wrote it (the reason it gave: client_invalid)";
    reason_unknown_field: "unknown_field", "word" => "did not take the proposal as planeter-client wrote it (the reason it gave: unknown_field)";
    reason_not_json: "not_json", "word" => "did not take the proposal as planeter-client wrote it (the reason it gave: not_json)";
    reason_content_type: "content_type", "word" => "did not take the proposal as planeter-client wrote it (the reason it gave: content_type)";
    reason_too_short: "too_short", "word" => "did not take the proposal as planeter-client wrote it (the reason it gave: too_short)";
    reason_magic: "magic", "word" => "did not take the proposal as planeter-client wrote it (the reason it gave: magic)";
    reason_no_artifact: "no_artifact", "word" => "did not take the proposal as planeter-client wrote it (the reason it gave: no_artifact)";
    reason_truncated: "truncated", "word" => "reached the server cut short or changed (the reason it gave: truncated)";
    reason_length: "length", "word" => "reached the server cut short or changed (the reason it gave: length)";
    reason_a_newer_servers_word: "brand_new_reason", "word" => "gave the reason “brand_new_reason”, which this planeter-client does not know.";
}

#[test]
fn a_reason_the_client_maps_to_a_sentence_is_never_the_unknown_one_and_a_stranger_is() {
    use planeter_client::catalog::Key;
    use planeter_client::commands::propose::reason_key;
    for reason in [
        "title_required",
        "title_too_long",
        "description_too_long",
        "target_ref_invalid",
        "proposal_id_invalid",
        "fields_for_existing_proposal",
        "too_many_patch_ids",
        "base_invalid",
        "patch_id_invalid",
        "client_invalid",
        "unknown_field",
        "not_json",
        "content_type",
        "too_short",
        "magic",
        "no_artifact",
        "truncated",
        "length",
    ] {
        assert_ne!(reason_key(reason), Key::ProposeReasonUnknown, "{reason}");
    }
    for stranger in ["", "title", "TITLE_REQUIRED", "something_new"] {
        assert_eq!(
            reason_key(stranger),
            Key::ProposeReasonUnknown,
            "{stranger:?}"
        );
    }
}

// ------------------------------------------------------------------------------------------------ a server's text and the terminal (IS-83)

/// One propose run against a server that answers with `reply`, quietly and under `--verbose`.
fn hostile_propose(name: &str, status: u16, reply: serde_json::Value) -> Option<(Run, Run)> {
    if !have_prikk() {
        eprintln!("skipping: needs prikk on PATH");
        return None;
    }
    let (w, server, _, _) = setup_propose(
        name,
        Box::new(move |_| {
            full(
                status,
                &[("Content-Type", "application/json")],
                reply.to_string().as_bytes(),
            )
        }),
    );
    w.commit(1, "work");
    let (state, tok) = (w.dir.join("state"), token_file(&w.dir));
    let run = |verbose: bool| {
        let u = url(&server);
        let mut a = vec![
            "propose",
            u.as_str(),
            "--title",
            "T",
            "--token-file",
            tok.to_str().unwrap(),
        ];
        if verbose {
            a.push("--verbose");
        }
        client(&a, &w.maintainer, &w.keys, &state, "", false, &[])
    };
    Some((run(false), run(true)))
}

#[test]
fn a_hostile_reason_message_and_hint_of_a_refused_request_reach_no_terminal() {
    let reply = serde_json::json!({"code": "invalid_request", "message": common::HOSTILE, "hint": common::HOSTILE, "reason": common::HOSTILE});
    let Some((quiet, loud)) = hostile_propose("hostile-reason", 400, reply) else {
        return;
    };
    for (r, what) in [(&quiet, "quiet"), (&loud, "verbose")] {
        assert_eq!(r.code, 1, "{}{}", r.out, r.err);
        common::assert_tame(&r.out, &r.err, what);
        // the word is still said, made visible
        assert!(
            r.err.contains("A\\u{1b}[31mB\\u{a}INJECTED"),
            "{what}: {}",
            r.err
        );
    }
}

#[test]
fn a_reason_word_is_shown_at_most_sixty_four_characters() {
    let long = "x".repeat(200);
    let reply =
        serde_json::json!({"code": "invalid_request", "message": "m", "hint": "h", "reason": long});
    let Some((quiet, loud)) = hostile_propose("long-reason", 400, reply) else {
        return;
    };
    for (r, what) in [(&quiet, "quiet"), (&loud, "verbose")] {
        assert!(r.err.contains(&"x".repeat(64)), "{what}: {}", r.err);
        assert!(!r.err.contains(&"x".repeat(65)), "{what}: {}", r.err);
    }
}

#[test]
fn a_hostile_code_message_and_hint_of_a_refusal_the_client_does_not_word_reach_no_terminal() {
    let reply = serde_json::json!({"code": common::HOSTILE, "message": common::HOSTILE, "hint": common::HOSTILE});
    let Some((quiet, loud)) = hostile_propose("hostile-code", 409, reply) else {
        return;
    };
    for (r, what) in [(&quiet, "quiet"), (&loud, "verbose")] {
        assert_eq!(r.code, 1, "{}{}", r.out, r.err);
        common::assert_tame(&r.out, &r.err, what);
        assert!(
            r.err.contains("INJECTED line"),
            "{what}: still said: {}",
            r.err
        );
    }
}

#[test]
fn a_refusal_of_prikk_on_the_server_still_reads_as_lines_and_carries_no_control_character() {
    let reply = serde_json::json!({
        "code": "accept_refused", "message": common::HOSTILE, "hint": common::HOSTILE,
        "detail": "error: the artifact does not apply\n  patch 1 of 2\u{1b}[2J\n  stopped here\u{7}"
    });
    let Some((quiet, loud)) = hostile_propose("hostile-detail", 422, reply) else {
        return;
    };
    for (r, what) in [(&quiet, "quiet"), (&loud, "verbose")] {
        assert_eq!(r.code, 1, "{}{}", r.out, r.err);
        common::assert_tame(&r.out, &r.err, what);
        assert!(
            r.err.contains(
                "error: the artifact does not apply\n    patch 1 of 2\\u{1b}[2J\n    stopped here\\u{7}"
            ),
            "{what}: prikk's refusal reads as lines: {}",
            r.err
        );
    }
}

#[test]
fn a_servers_detail_cannot_pose_as_a_line_of_the_programs_own() {
    // the program's own sentence for "nothing to propose", sent by the server as the second line of its account of a refusal
    let forged = "Nothing on heads/main is new to the server. There is nothing to propose.";
    let reply = serde_json::json!({
        "code": "accept_refused", "message": "m", "hint": "h",
        "detail": format!("error: no\n{forged}\r\n\n{forged}\n")
    });
    let Some((quiet, loud)) = hostile_propose("forged-line", 422, reply) else {
        return;
    };
    for (r, what) in [(&quiet, "quiet"), (&loud, "verbose")] {
        assert_eq!(r.code, 1, "{}{}", r.out, r.err);
        assert!(
            r.err
                .contains(&format!("error: no\n  {forged}\n  \n  {forged}")),
            "{what}: the detail arrives indented: {}",
            r.err
        );
        for line in r.out.lines().chain(r.err.lines()) {
            assert!(
                !line.starts_with("Nothing on"),
                "{what}: a server's line passes for the program's: {line:?}"
            );
        }
    }
    assert!(loud.err.contains("(detail)"), "{}", loud.err);
}

#[test]
fn a_hostile_success_answer_reaches_no_terminal() {
    let reply = serde_json::json!({
        "proposal_id": common::HOSTILE, "revision": {"seq": 1}, "created_proposal": true, "message": common::HOSTILE
    });
    let Some((quiet, loud)) = hostile_propose("hostile-success", 201, reply) else {
        return;
    };
    for (r, what) in [(&quiet, "quiet"), (&loud, "verbose")] {
        assert_eq!(r.code, 0, "{}{}", r.out, r.err);
        common::assert_tame(&r.out, &r.err, what);
    }
    assert!(loud.out.contains("(server) A\\u{1b}"), "{}", loud.out);
}
