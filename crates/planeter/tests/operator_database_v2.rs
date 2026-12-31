//! RFC 016 Amendment 3, package G2: **migration 2 on the real binary and the shipped registry** (no test registry is named, except `baseline-only` for "a program
//! that knows version 1 only"): the refusal of every program on a file at version 1 with tables, the preview's line, the act, and **a `SIGKILL` after each
//! statement of migration 2** (one point after each, named in `planeter_store_sqlite::testing::MIGRATION_2_POINTS`). "Nothing was changed" is the bytes of the file
//! and of its log, before and after; "the golden" is `fingerprint.py --diff` against `corpus-v2/fingerprints/schema-version-2.json`, the measure of the corpus
//! itself.

#[path = "../../planeter-transport/tests/support/archives.rs"]
mod archives;
#[path = "common/reaped.rs"]
#[allow(dead_code)]
mod reaped;
#[path = "../../planeter-prikk/tests/common/sandbox_gate.rs"]
mod sandbox_gate;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use planeter_store_sqlite::Stores;
use planeter_store_sqlite::testing::{MIGRATION_2_POINTS, Snapshot};
use reaped::Reaped;

const BIN: &str = env!("CARGO_BIN_EXE_planeter");
const REFUSAL_EN: &str = "This database needs an upgrade that an older planeter cannot undo. Take a copy of it first, then run: planeter operator database upgrade --yes. Nothing was changed.";
const LAST_LINE_EN: &str = "Nothing was changed. Take a copy of the database first, then run: planeter operator database upgrade --yes.";
const LINE_2_EN: &str = "2. stores the lower-case form of every organization and owner handle, and makes the account log append-only";

macro_rules! need_server {
    () => {
        if !archives::prikk_available() || !sandbox_gate::sandbox_works() {
            eprintln!("skipping: needs prikk, bubblewrap and prlimit");
            return;
        }
    };
}

struct World {
    dir: PathBuf,
}

fn corpus_v2() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../planeter-store-sqlite/tests/fixtures/corpus-v2")
}

/// A database at **version 1** (a fresh 0.15.0's, brought up by a program that knows version 1 only) with rows in the three tables migration 2 rebuilds:
/// three roles, two teams, three repositories (spellings that differ in case, on purpose), closed and checkpointed.
fn world(name: &str) -> World {
    world_from(
        name,
        &std::fs::read_to_string(corpus_v2().join("fresh-0.15.0.sql")).unwrap(),
    )
}

fn world_from(name: &str, dump: &str) -> World {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("opdb2-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("root")).unwrap();
    planeter_store_sqlite::testing::version_one_file(dump, &dir);
    planeter_store_sqlite::testing::use_test_registry(Some(
        planeter_store_sqlite::testing::TestRegistry::BaselineOnly,
    ));
    let stores = Stores::open_core(dir.join("state.db")).unwrap();
    planeter_store_sqlite::testing::use_test_registry(None);
    {
        let conn = stores.connection();
        conn.execute_batch(
            "INSERT INTO org_roles (user, org, role) VALUES ('alice', 'Acme', 'admin'), ('bob', 'Acme', 'member'), ('carol', 'Beta-Corp', 'member');
             INSERT INTO teams (team, org) VALUES ('t1', 'Acme'), ('t2', 'Beta-Corp');
             INSERT INTO repositories (repo_id, owner_kind, owner, name, visibility, created_at, path) VALUES
                 ('r1', 'org', 'Acme', 'one', 'public', 1, '/r/1'),
                 ('r2', 'user', 'Dave', 'two', 'private', 2, '/r/2'),
                 ('r3', 'org', 'Beta-Corp', 'three', 'private', 3, '/r/3');",
        )
        .unwrap();
        conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
            .unwrap();
    }
    drop(stores);
    World { dir }
}

impl World {
    fn db(&self) -> PathBuf {
        self.dir.join("state.db")
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot::of(&self.db())
    }

    fn command(&self, registry: Option<&str>, extra: &[(&str, &str)]) -> Command {
        let mut cmd = Command::new(BIN);
        cmd.env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("PLANETER_DB", self.db())
            .env("PLANETER_REPOS_ROOT", self.dir.join("root"))
            .env("HOME", self.dir.join("home"))
            .current_dir(&self.dir)
            .stdin(Stdio::null());
        if let Some(r) = registry {
            cmd.env("PLANETER_TEST_REGISTRY", r);
        }
        for (k, v) in extra {
            cmd.env(k, v);
        }
        cmd
    }

    fn op(&self, args: &[&str]) -> Output {
        self.op_with(None, &[], args)
    }

    fn op_with(&self, registry: Option<&str>, extra: &[(&str, &str)], args: &[&str]) -> Output {
        let mut cmd = self.command(registry, extra);
        cmd.arg("operator").args(args);
        cmd.output().expect("run planeter operator")
    }

    /// `(table, handle, key)` of every row of the three tables, as the file holds them.
    fn keys(&self) -> Vec<String> {
        let stores = Stores::open_core(self.db()).unwrap();
        let conn = stores.connection();
        let mut out = Vec::new();
        for sql in [
            "SELECT 'org_roles:' || user || ':' || org || ':' || org_key FROM org_roles ORDER BY user",
            "SELECT 'teams:' || team || ':' || org || ':' || org_key FROM teams ORDER BY team",
            "SELECT 'repositories:' || repo_id || ':' || owner || ':' || owner_key FROM repositories ORDER BY repo_id",
        ] {
            let mut stmt = conn.prepare(sql).unwrap();
            out.extend(
                stmt.query_map([], |r| r.get::<_, String>(0))
                    .unwrap()
                    .map(Result::unwrap),
            );
        }
        out
    }

    /// `fingerprint.py --diff FILE GOLDEN`: `0 difference(s)` when the file's schema is the golden of version 2, else the paths that differ.
    fn diff_from_golden(&self) -> String {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let o = Command::new("python3")
            .arg("-I")
            .arg(root.join("tools/schema-corpus/fingerprint.py"))
            .arg("--diff")
            .arg(self.db())
            .arg(corpus_v2().join("fingerprints/schema-version-2.json"))
            .output()
            .expect("python3 runs the corpus' fingerprint tool");
        assert!(
            o.status.success(),
            "fingerprint.py: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8_lossy(&o.stdout).trim().to_owned()
    }
}

fn code(o: &Output) -> i32 {
    o.status.code().unwrap_or(-1)
}
fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}
fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

const EXPECTED_KEYS: [&str; 8] = [
    "org_roles:alice:Acme:acme",
    "org_roles:bob:Acme:acme",
    "org_roles:carol:Beta-Corp:beta-corp",
    "teams:t1:Acme:acme",
    "teams:t2:Beta-Corp:beta-corp",
    "repositories:r1:Acme:acme",
    "repositories:r2:Dave:dave",
    "repositories:r3:Beta-Corp:beta-corp",
];

// ------------------------------------------------------------------------------------------------------------------------ the refusal, the preview

/// **Every program refuses a file at version 1 with tables** (migration 2 is pending and exclusive): the server's start exits 1, `account list`, `token list`
/// and `key add` exit 5, with the one sentence, nothing on the output stream, the file's and the log's bytes unchanged. The preview shows migration 2's line,
/// the sentence that says it cannot be undone, the room and the last line; the preview, too, writes nothing.
#[test]
fn every_program_refuses_a_file_at_version_1_the_preview_shows_migration_2_and_nothing_is_written()
{
    let w = world("refuse");
    let before = w.snapshot();
    let key = "22".repeat(32);
    let key_id = format!("ed25519-{}", &key[..16]);
    for args in [
        vec!["account", "list"],
        vec!["token", "list", "alice"],
        vec![
            "key",
            "add",
            "alice/forge",
            "--key-id",
            &key_id,
            "--public-key",
            &key,
            "--reason",
            "test",
        ],
    ] {
        let o = w.op(&args);
        assert_eq!(code(&o), 5, "{args:?}: {}", err(&o));
        assert_eq!(
            err(&o).trim_end(),
            format!("planeter operator: {REFUSAL_EN}")
        );
        assert_eq!(out(&o), "");
        assert_eq!(
            w.snapshot(),
            before,
            "{args:?}: the file or its log was written"
        );
    }
    // the preview
    let o = w.op(&["database", "upgrade"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let text = out(&o);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "These upgrades are waiting for this database:");
    assert_eq!(lines[1], LINE_2_EN);
    assert_eq!(lines[2], "An older planeter cannot undo this.");
    assert!(
        lines[3].contains("of free room in") && lines[3].ends_with(" is free."),
        "{}",
        lines[3]
    );
    assert_eq!(*lines.last().unwrap(), LAST_LINE_EN);
    assert_eq!(lines.len(), 5, "{text}");
    assert_eq!(w.snapshot(), before, "the preview wrote");
    eprintln!("--- the preview of migration 2, English, as printed by the binary ---\n{text}");
    let o = w.op_with(None, &[], &["--lang", "ja", "database", "upgrade"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    eprintln!(
        "--- the preview of migration 2, Japanese, as printed by the binary ---\n{}",
        out(&o)
    );
    assert!(
        out(&o).contains("組織とリポジトリの所有者の名前"),
        "{}",
        out(&o)
    );
    assert_eq!(w.snapshot(), before);
}

/// The server's start refuses it too: exit 1, the same sentence, the lock let go, nothing written.
#[test]
fn the_servers_start_refuses_a_file_at_version_1_with_the_same_sentence() {
    need_server!();
    let w = world("refuse-server");
    let before = w.snapshot();
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut cmd = w.command(
        None,
        &[
            ("PLANETER_ADDR", &format!("127.0.0.1:{port}")),
            ("PLANETER_CONTENT_ORIGIN", "https://raw.invalid"),
        ],
    );
    let o = cmd.output().expect("run planeter");
    assert_eq!(code(&o), 1, "{}", err(&o));
    assert!(
        err(&o)
            .lines()
            .any(|l| l == format!("planeter: {REFUSAL_EN}")),
        "{}",
        err(&o)
    );
    assert!(!w.dir.join("state.db.lock").exists());
    assert_eq!(w.snapshot(), before, "the refused start wrote");
}

// ------------------------------------------------------------------------------------------------------------------------ the act and the kill matrix

/// The act on the shipped registry: every row carried with its key, the golden, a second `--yes` writes nothing, and **a program that knows version 1 only
/// refuses the version-2 file naming the program that made it**.
#[test]
fn the_act_runs_migration_2_on_the_shipped_registry_and_the_program_of_version_1_refuses_the_result()
 {
    let w = world("act");
    let o = w.op(&["database", "upgrade", "--yes"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert_eq!(err(&o), "");
    assert!(
        out(&o).starts_with("The database was brought up to date, to schema version 2, in "),
        "{}",
        out(&o)
    );
    assert_eq!(w.keys(), EXPECTED_KEYS);
    assert_eq!(
        w.diff_from_golden(),
        "0 difference(s)",
        "the golden of version 2"
    );
    let after = w.snapshot();
    let o = w.op(&["database", "upgrade", "--yes"]);
    assert_eq!(code(&o), 0);
    assert_eq!(
        out(&o),
        "The database is already up to date (schema version 2). There is nothing to do.\n"
    );
    assert_eq!(w.snapshot(), after, "a second --yes wrote");
    let o = w.op(&["account", "list"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert_eq!(err(&o), "");
    assert_eq!(w.snapshot(), after, "the open wrote (M-7)");
    // the program that knows version 1 only
    let o = w.op_with(Some("baseline-only"), &[], &["account", "list"]);
    assert_eq!(code(&o), 5);
    assert!(
        err(&o).contains(&format!(
            "This database was made by planeter {} (schema version 2); this planeter knows schema version 1.",
            env!("CARGO_PKG_VERSION")
        )),
        "{}",
        err(&o)
    );
    assert_eq!(
        w.snapshot(),
        after,
        "the refusal of the older program wrote"
    );
}

/// **A `SIGKILL` after each statement of migration 2** (every one of `MIGRATION_2_POINTS`, on the real binary and the shipped registry): after each, the file
/// and its log are the bytes they were; the preview still lists migration 2; a second `--yes` completes it with the golden fingerprint and every key.
#[test]
fn a_kill_after_every_statement_of_migration_2_leaves_the_file_as_it_was_and_a_second_yes_completes()
 {
    assert_eq!(MIGRATION_2_POINTS.len(), 18, "{MIGRATION_2_POINTS:?}");
    for point in MIGRATION_2_POINTS {
        let w = world(point);
        let before = w.snapshot();
        let reached = w.dir.join("reached");
        let mut cmd = w.command(
            None,
            &[(
                "PLANETER_FAILPOINT",
                &format!("{point}={}", reached.display()),
            )],
        );
        cmd.args(["operator", "database", "upgrade", "--yes"])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = Reaped::spawn(&mut cmd);
        let started = Instant::now();
        while !reached.exists() {
            assert!(
                started.elapsed() < Duration::from_secs(60),
                "{point}: the command never reached the point"
            );
            assert!(
                child.try_wait().unwrap().is_none(),
                "{point}: the command ended before the point"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        child.kill().expect("SIGKILL");
        child.wait().unwrap();
        let killed = w.snapshot();
        assert_eq!(
            killed, before,
            "{point}: a killed act changed the file or its log"
        );
        eprintln!("kill after {point}: {killed:?} == {before:?}");
        // the preview still lists migration 2 (the stale lock of the dead process is replaced)
        let o = w.op(&["database", "upgrade"]);
        assert_eq!(code(&o), 0, "{point}: {}", err(&o));
        assert!(out(&o).contains(LINE_2_EN), "{point}: {}", out(&o));
        assert_eq!(w.snapshot(), before, "{point}: the preview wrote");
        // a second run completes it, and the file is the golden, with every key
        let o = w.op(&["database", "upgrade", "--yes"]);
        assert_eq!(code(&o), 0, "{point}: {}", err(&o));
        assert!(
            out(&o).contains("brought up to date, to schema version 2"),
            "{point}: {}",
            out(&o)
        );
        assert_eq!(w.keys(), EXPECTED_KEYS, "{point}");
        assert_eq!(
            w.diff_from_golden(),
            "0 difference(s)",
            "{point}: the golden of version 2"
        );
    }
}
