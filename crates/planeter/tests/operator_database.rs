//! RFC 016 Amendment 3, package G1: **`planeter operator database upgrade [--yes]`**, the built binary, on the **test-only exclusive migration** (a debug
//! build with the `test-support` feature reads `PLANETER_TEST_REGISTRY=pending-exclusive`; since G2 the production registry holds migration 2 as well,
//! and the files here are made at version 1 by a program that knows version 1 only: `baseline-only`). The proofs of migration 2 on the shipped registry
//! are `operator_database_v2.rs`. The refusals of every program (the server's start, `account`, `token`, `key add`), the preview that changes nothing and
//! ends with what to do, `--yes`, a second `--yes`, the running server, two commands at once, and **a `SIGKILL` at each of the four statements of the
//! rebuild**. "Nothing was changed" is the bytes of the file and of its log, before and after.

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

use planeter_core::ProcessLock;
use planeter_store_sqlite::Stores;
use planeter_store_sqlite::testing::Snapshot;
use reaped::Reaped;

const BIN: &str = env!("CARGO_BIN_EXE_planeter");
const REFUSAL_EN: &str = "This database needs an upgrade that an older planeter cannot undo. Take a copy of it first, then run: planeter operator database upgrade --yes. Nothing was changed.";
const LAST_LINE_EN: &str = "Nothing was changed. Take a copy of the database first, then run: planeter operator database upgrade --yes.";
const LINE_2_EN: &str = "2. stores the lower-case form of every organization and owner handle, and makes the account log append-only";
const RUNNING_EN: &str = "The server is running. Stop it, run this command again, then start it.";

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

/// A database at **version 1** (a fresh 0.15.0's, brought up by a program that knows version 1 only), with two teams in it (so that the rebuild has rows
/// to carry), closed and checkpointed.
fn world(name: &str) -> World {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("opdb-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("root")).unwrap();
    let dump = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../planeter-store-sqlite/tests/fixtures/corpus-v2/fresh-0.15.0.sql"),
    )
    .unwrap();
    planeter_store_sqlite::testing::version_one_file(&dump, &dir);
    {
        // (opened by the program that knows version 1 only, as the file was made)
        planeter_store_sqlite::testing::use_test_registry(Some(
            planeter_store_sqlite::testing::TestRegistry::BaselineOnly,
        ));
        let stores = Stores::open_core(dir.join("state.db")).unwrap();
        planeter_store_sqlite::testing::use_test_registry(None);
        let conn = stores.connection();
        conn.execute_batch("INSERT INTO teams (team, org) VALUES ('t1', 'Acme'), ('t2', 'Beta');")
            .unwrap();
        conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
            .unwrap();
    }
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

    /// `planeter operator …` with the test registry `pending-exclusive` named.
    fn op(&self, args: &[&str]) -> Output {
        self.op_with(Some("pending-exclusive"), &[], args)
    }

    fn op_with(&self, registry: Option<&str>, extra: &[(&str, &str)], args: &[&str]) -> Output {
        let mut cmd = self.command(registry, extra);
        cmd.arg("operator").args(args);
        cmd.output().expect("run planeter operator")
    }

    fn teams(&self) -> Vec<String> {
        // read through a store open that knows version 2 (the thread's choice), as the program that has the migration would
        planeter_store_sqlite::testing::use_test_registry(Some(
            planeter_store_sqlite::testing::TestRegistry::PendingExclusive,
        ));
        let stores = Stores::open_core(self.db()).unwrap();
        planeter_store_sqlite::testing::use_test_registry(None);
        let conn = stores.connection();
        let mut stmt = conn
            .prepare("SELECT team || ':' || org || ':' || org_key FROM teams ORDER BY team")
            .unwrap();
        stmt.query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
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

// ------------------------------------------------------------------------------------------------------------------------ help and the command line

#[test]
fn the_help_lists_the_command_in_both_languages_and_a_wrong_command_line_is_refused() {
    let w = world("help");
    for (args, lang, needle) in [
        (&["--help"][..], "en", "database upgrade [--yes]"),
        (
            &["database", "--help"][..],
            "en",
            "database upgrade [--yes]",
        ),
        (&["--help"][..], "ja", "database upgrade [--yes]"),
    ] {
        let o = w.op_with(None, &[], &[&["--lang", lang][..], args].concat());
        assert_eq!(code(&o), 0, "{args:?} {lang}: {}", err(&o));
        let text = out(&o);
        assert!(text.contains(needle), "{args:?} {lang}: {text}");
        if lang == "ja" {
            assert!(
                text.contains("古い planeter では元に戻せないアップグレード"),
                "{text}"
            );
        } else {
            assert!(
                text.contains("bring the database up to date when it needs an upgrade that an older planeter cannot undo"),
                "{text}"
            );
        }
        assert!(
            text.contains("exit codes:") || text.contains("終了コード"),
            "{text}"
        );
    }
    let before = w.snapshot();
    for bad in [
        &["database"][..],
        &["database", "upgrade", "now"],
        &["database", "upgrade", "--force"],
        &["database", "upgrade", "--yes=1"],
        &["database", "downgrade"],
    ] {
        let o = w.op_with(None, &[], bad);
        assert_eq!(code(&o), 2, "{bad:?}: {}", err(&o));
        assert!(
            err(&o).starts_with("planeter operator: This command line is not understood."),
            "{bad:?}: {}",
            err(&o)
        );
        assert_eq!(out(&o), "");
    }
    assert_eq!(w.snapshot(), before);
}

#[test]
fn without_a_database_it_says_so_and_makes_none() {
    let w = world("no-db");
    std::fs::remove_file(w.db()).unwrap();
    for args in [
        &["database", "upgrade"][..],
        &["database", "upgrade", "--yes"],
    ] {
        let o = w.op_with(None, &[], args);
        assert_eq!(code(&o), 5, "{}", err(&o));
        assert!(
            err(&o).contains("There is no database at ")
                && err(&o).contains("Set PLANETER_DB to the server's database"),
            "{}",
            err(&o)
        );
        assert!(!w.db().exists(), "a database was made");
    }
}

// ------------------------------------------------------------------------------------------------------------------------ a current file

/// On a current file (version 2) both forms say so, exit 0, and **not a byte** of the file or of its log is written.
#[test]
fn on_a_current_file_both_forms_say_there_is_nothing_to_do_and_write_nothing() {
    let w = world("current");
    planeter_store_sqlite::testing::bring_to_current(&w.db());
    let before = w.snapshot();
    for args in [
        &["database", "upgrade"][..],
        &["database", "upgrade", "--yes"],
    ] {
        let o = w.op_with(None, &[], args);
        assert_eq!(code(&o), 0, "{args:?}: {}", err(&o));
        assert_eq!(
            out(&o),
            "The database is already up to date (schema version 2). There is nothing to do.\n"
        );
        assert_eq!(err(&o), "");
        assert_eq!(w.snapshot(), before, "{args:?} wrote");
        assert!(!w.dir.join("state.db.lock").exists(), "the lock is let go");
    }
    eprintln!("current file, hash before and after: {:?}", before);
}

// ------------------------------------------------------------------------------------------------------------------------ the preview

#[test]
fn the_preview_prints_what_is_waiting_ends_with_what_to_do_and_changes_nothing() {
    let w = world("preview");
    let before = w.snapshot();
    let o = w.op(&["database", "upgrade"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert_eq!(err(&o), "");
    let text = out(&o);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "These upgrades are waiting for this database:");
    // (the line is the catalog's, by the migration's number: the test migration is number 2, so it is shown under migration 2's line)
    assert_eq!(lines[1], LINE_2_EN);
    assert_eq!(lines[2], "An older planeter cannot undo this.");
    assert!(
        lines[3].contains(&w.db().display().to_string()) && lines[3].contains("of free room in"),
        "{}",
        lines[3]
    );
    assert_eq!(*lines.last().unwrap(), LAST_LINE_EN, "the last line");
    assert_eq!(w.snapshot(), before, "the preview wrote");
    eprintln!("--- the preview, English, as printed by the binary ---\n{text}");
    // Japanese: the same, and the same last line's meaning
    let o = w.op_with(
        Some("pending-exclusive"),
        &[],
        &["--lang", "ja", "database", "upgrade"],
    );
    assert_eq!(code(&o), 0);
    let ja = out(&o);
    assert!(
        ja.trim_end()
            .ends_with("次を実行してください: planeter operator database upgrade --yes。"),
        "{ja}"
    );
    assert_eq!(w.snapshot(), before);
    eprintln!("--- the preview, Japanese, as printed by the binary ---\n{ja}");
}

// ------------------------------------------------------------------------------------------------------------------------ the refusals

/// **Every operator command refuses a pending exclusive migration** with the one sentence, exit 5, nothing on the output stream, the file unchanged.
#[test]
fn every_operator_command_refuses_with_the_one_sentence_and_changes_nothing() {
    let w = world("refuse-commands");
    let before = w.snapshot();
    let key = "11".repeat(32);
    let key_id = format!("ed25519-{}", &key[..16]);
    for args in [
        vec!["account", "list"],
        vec!["account", "show", "alice"],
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
            format!("planeter operator: {REFUSAL_EN}"),
            "{args:?}"
        );
        assert_eq!(out(&o), "", "{args:?}");
        assert_eq!(
            w.snapshot(),
            before,
            "{args:?}: the file or its log was written"
        );
    }
    // in Japanese too
    let o = w.op_with(
        Some("pending-exclusive"),
        &[("LANG", "ja_JP.UTF-8")],
        &["account", "list"],
    );
    assert_eq!(code(&o), 5);
    assert!(
        err(&o).contains("元に戻せないアップグレード") && err(&o).contains("何も変えていません。"),
        "{}",
        err(&o)
    );
    assert_eq!(w.snapshot(), before);
    eprintln!("exit table (a command refused): 5; hash {:?}", before);
}

/// **The server's start refuses it too**: exit 1, the sentence on the error stream, the lock let go, the file unchanged.
#[test]
fn the_servers_start_refuses_with_the_same_sentence_exit_1_and_changes_nothing() {
    need_server!();
    let w = world("refuse-server");
    let before = w.snapshot();
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut cmd = w.command(
        Some("pending-exclusive"),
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
    assert!(!w.dir.join("state.db.lock").exists(), "the lock was let go");
    assert_eq!(w.snapshot(), before, "the refused start wrote");
    eprintln!("exit table (the server refused): 1; hash {:?}", before);
}

// ------------------------------------------------------------------------------------------------------------------------ the act

#[test]
fn yes_runs_the_migration_a_second_yes_does_nothing_and_a_program_that_does_not_know_it_refuses_the_file()
 {
    let w = world("yes");
    let o = w.op(&["database", "upgrade", "--yes"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert_eq!(err(&o), "");
    assert!(
        out(&o).starts_with("The database was brought up to date, to schema version 2, in ")
            && out(&o).trim_end().ends_with(" s."),
        "{}",
        out(&o)
    );
    assert_eq!(
        w.teams(),
        vec!["t1:Acme:acme".to_owned(), "t2:Beta:beta".to_owned()],
        "every row carried"
    );
    let after = w.snapshot();
    let o = w.op(&["database", "upgrade", "--yes"]);
    assert_eq!(code(&o), 0);
    assert_eq!(
        out(&o),
        "The database is already up to date (schema version 2). There is nothing to do.\n"
    );
    assert_eq!(w.snapshot(), after, "a second --yes wrote");
    // an operator command of the program that knows the version opens it and says nothing
    let o = w.op(&["account", "list"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert_eq!(err(&o), "", "an open of a current file says nothing");
    assert_eq!(w.snapshot(), after, "the open wrote (M-7)");
    // a program that does not know version 2 (the registry of the baseline alone: what 0.15.0 and 0.16.0 knew) refuses the file, naming the program that
    // made it: the way back is the copy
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
    assert_eq!(w.snapshot(), after);
}

/// **A running server**: the lock is held by a live process (the test's own pid), for the preview too: exit 3, the sentence `key add` says, nothing changed.
#[test]
fn a_running_server_is_exit_3_for_the_preview_and_for_yes_and_nothing_changes() {
    let w = world("running");
    let before = w.snapshot();
    let lock = ProcessLock::acquire(w.dir.join("state.db.lock")).expect("the lock is free");
    for args in [
        &["database", "upgrade"][..],
        &["database", "upgrade", "--yes"],
    ] {
        let o = w.op(args);
        assert_eq!(code(&o), 3, "{args:?}: {}", err(&o));
        assert_eq!(
            err(&o).trim_end(),
            format!("planeter operator: {RUNNING_EN}")
        );
        assert_eq!(out(&o), "");
        assert_eq!(w.snapshot(), before, "{args:?}");
    }
    drop(lock);
    eprintln!("exit table (a running server): 3; hash {:?}", before);
}

/// **Two commands at once** (two processes): the process lock lets one run; the other says the server is running (exit 3) or finds it done; the
/// migration is made once, and the file is never "locked".
#[test]
fn two_yes_at_once_make_one_migration() {
    for round in 0..4 {
        let w = world(&format!("two-{round}"));
        let children: Vec<_> = (0..2)
            .map(|_| {
                let mut cmd = w.command(Some("pending-exclusive"), &[]);
                cmd.args(["operator", "database", "upgrade", "--yes"])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped());
                Reaped::spawn(&mut cmd)
            })
            .collect();
        let outs: Vec<Output> = children
            .into_iter()
            .map(|mut c| {
                let child = std::mem::replace(
                    &mut *c,
                    Command::new("true").spawn().expect("a stand-in child"),
                );
                child.wait_with_output().unwrap()
            })
            .collect();
        let mut done = 0;
        for o in &outs {
            match code(o) {
                0 if out(o).contains("brought up to date, to schema version 2") => done += 1,
                0 => assert!(out(o).contains("There is nothing to do."), "{}", out(o)),
                // The loser of the lock: "the server is running", or, in the instant between the winner making the lock file and writing its
                // process id into it, the lock's own "cannot be taken" sentence (`ProcessLock`, as `key add` has it today): both exit 3.
                3 => assert!(
                    err(o).contains(RUNNING_EN)
                        || err(o).contains("The server's lock on its database cannot be taken"),
                    "{}",
                    err(o)
                ),
                other => panic!("round {round}: exit {other}: {} {}", out(o), err(o)),
            }
            assert!(
                !err(o).to_lowercase().contains("locked"),
                "the engine's own words: {}",
                err(o)
            );
        }
        assert_eq!(done, 1, "round {round}: exactly one ran it");
        assert_eq!(w.teams().len(), 2, "round {round}");
    }
}

/// A migration that leaves a row that points at nothing is not committed: the command says it failed and was undone (exit 5), the file is as it was.
#[test]
fn a_migration_that_leaves_a_dangling_row_is_undone_and_the_command_says_so() {
    let w = world("fk");
    let before = w.snapshot();
    let o = w.op_with(
        Some("violating-exclusive"),
        &[],
        &["database", "upgrade", "--yes"],
    );
    assert_eq!(code(&o), 5, "{}", out(&o));
    assert!(
        err(&o).contains("failed at migration 2 (test-violating), and all of that migration was undone. Nothing was changed."),
        "{}",
        err(&o)
    );
    assert_eq!(w.snapshot(), before);
    // and the file is still upgradable by a program that has a sound migration 2
    let o = w.op(&["database", "upgrade", "--yes"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
}

// ------------------------------------------------------------------------------------------------------------------------ the kill matrix

/// **A SIGKILL at each of the four statements of the rebuild**: after each, the file and its log are the bytes they were; the preview still lists the
/// migration; a second `--yes` completes it and carries every row.
#[test]
fn a_kill_at_every_statement_leaves_the_file_as_it_was_and_a_second_yes_completes() {
    for point in [
        "test_exclusive_after_create",
        "test_exclusive_after_copy",
        "test_exclusive_after_drop",
        "test_exclusive_after_rename",
    ] {
        let w = world(point);
        let before = w.snapshot();
        let reached = w.dir.join("reached");
        let mut cmd = w.command(
            Some("pending-exclusive"),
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
        eprintln!("kill at {point}: {:?} == {:?}", killed, before);
        // the preview still lists it (the stale lock of the dead process is replaced)
        let o = w.op(&["database", "upgrade"]);
        assert_eq!(code(&o), 0, "{point}: {}", err(&o));
        assert!(out(&o).contains(LINE_2_EN), "{point}: {}", out(&o));
        assert_eq!(w.snapshot(), before, "{point}: the preview wrote");
        // a second run completes it
        let o = w.op(&["database", "upgrade", "--yes"]);
        assert_eq!(code(&o), 0, "{point}: {}", err(&o));
        assert!(
            out(&o).contains("brought up to date, to schema version 2"),
            "{point}: {}",
            out(&o)
        );
        assert_eq!(
            w.teams(),
            vec!["t1:Acme:acme".to_owned(), "t2:Beta:beta".to_owned()],
            "{point}"
        );
    }
}

#[allow(dead_code)]
fn unused(_: &Path) {}
