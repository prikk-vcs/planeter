//! `planeter operator database upgrade [--yes]` (RFC 016 Amendment 3, S-4 to S-6; package G1): **the act that opens the one-way door**, and today the
//! command that says there is nothing to do (the production registry holds migration 1 only; G2 adds the migration that has something to say).
//!
//! * **The process lock first, for the preview too** (one rule: the command needs the server stopped, as `key add` does): a running server is **exit 3**
//!   with the sentence `key add` says. The lock is `<db>.lock`, held for the whole command and let go at its end.
//! * **Without `--yes` it changes nothing** (the bytes of the file and of its log are the same) and prints, in one message: what is waiting (each
//!   pending migration by number, with its own line of what it changes), that an older planeter cannot undo it, the database's path and size and the room
//!   it needs and what is free, and, last, that nothing was changed, that a copy comes first, and the command to run. Exit **0**. *The last line is
//!   the point: a script that ran this and goes on to start the server finds it refused with the same words.*
//! * **With `--yes`** it runs every pending migration, in order, each in one transaction (the engine's act), and says the existing migrated sentence;
//!   a second `--yes` on a current file says there is nothing to do and writes nothing.
//! * **No question is ever asked** (a script and a screen reader must both be able to use it): `--yes` is the confirmation, in the operator's hand.
//!
//! **Exit codes** (the operator's own table, `operator.help.exit_codes`): 0 done, or nothing to do, or the preview; 2 the command line; 3 the server is
//! running, or its lock cannot be taken; 5 local files or the database (no database, too new, no room, another program at it, a migration that failed and
//! was undone). 1 and 4 are not used.
//!
//! Reads only `PLANETER_DB` (and the language variables): never `PLANETER_REPOS_ROOT`, never a secret of the server.

use std::io::Write;
use std::path::Path;

use planeter_core::{ProcessLock, ProcessLockError};
use planeter_store_sqlite::{OpenError, Plan, Upgraded};
use planeter_web::catalog::{Key, Msg, T};

use crate::config;
use crate::operator::{Line, exit};
use crate::provider_env::{room, schema_migrated_line};

/// What the engine does for the command (the real one, or a test's with a faked room).
pub(crate) struct Engine<'a> {
    pub preview: &'a dyn Fn(&Path) -> Result<Plan, OpenError>,
    pub upgrade: &'a dyn Fn(&Path) -> Result<Upgraded, OpenError>,
}

/// `planeter operator database …`: the exit code.
pub(crate) fn run(t: &T, line: &Line) -> i32 {
    let Some(yes) = parse(line) else {
        // The same refusal and the same help as every other malformed command line (the caller printed nothing yet).
        return crate::operator::usage_refusal(t);
    };
    if line.help {
        print!("{}", crate::operator::help(t));
        return exit::DONE;
    }
    let paths = config::paths_from_env();
    let engine = Engine {
        preview: &planeter_store_sqlite::preview,
        upgrade: &planeter_store_sqlite::upgrade,
    };
    act(
        t,
        &engine,
        &paths.db_path,
        &paths.lock_file(),
        yes,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    )
}

/// The command line: `database upgrade` with at most `--yes`. `Some(yes)`, or `None` when it is not understood (`--help` is understood).
fn parse(line: &Line) -> Option<bool> {
    if line.help {
        return Some(false);
    }
    if line.malformed
        || line.words.len() != 2
        || line.words[0] != "database"
        || line.words[1] != "upgrade"
    {
        return None;
    }
    let mut yes = false;
    for (name, _) in &line.options {
        match name.as_str() {
            "yes" => yes = true,
            _ => return None,
        }
    }
    Some(yes)
}

/// The command, over `engine`, writing its result to `out` and everything else to `err`. The exit code.
pub(crate) fn act(
    t: &T,
    engine: &Engine<'_>,
    db_path: &str,
    lock_file: &str,
    yes: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let said = |err: &mut dyn Write, msg: Msg, code: i32| {
        let _ = writeln!(err, "planeter operator: {}", msg.text());
        code
    };
    // The database must be there: it is never made here.
    if !Path::new(db_path).is_file() {
        return said(
            err,
            t.msg(Key::OperatorErrorNoDatabase).with("path", db_path),
            exit::LOCAL,
        );
    }
    // The process lock, for the preview too: a server holds it for its whole life.
    let lock = match ProcessLock::acquire(lock_file) {
        Ok(l) => l,
        Err(ProcessLockError::AlreadyRunning { .. }) => {
            return said(err, t.msg(Key::OperatorErrorRunning), exit::LOCKED);
        }
        Err(other) => {
            return said(
                err,
                t.msg(Key::OperatorErrorLock).with("why", other),
                exit::LOCKED,
            );
        }
    };
    let path = Path::new(db_path);
    let code = if yes {
        match (engine.upgrade)(path) {
            Ok(Upgraded::Done(m)) => {
                let _ = writeln!(out, "{}", schema_migrated_line(&m, t));
                exit::DONE
            }
            Ok(Upgraded::NothingToDo { at }) => {
                let _ = writeln!(
                    out,
                    "{}",
                    t.msg(Key::OperatorDatabaseNothingToDo)
                        .with("version", at)
                        .text()
                );
                exit::DONE
            }
            Err(e) => refused(t, &e, err),
        }
    } else {
        match (engine.preview)(path) {
            Ok(plan) if plan.pending.is_empty() => {
                let _ = writeln!(
                    out,
                    "{}",
                    t.msg(Key::OperatorDatabaseNothingToDo)
                        .with("version", plan.from)
                        .text()
                );
                exit::DONE
            }
            Ok(plan) => {
                let _ = writeln!(out, "{}", preview_text(t, db_path, &plan, &migration_line));
                exit::DONE
            }
            Err(e) => refused(t, &e, err),
        }
    };
    drop(lock);
    code
}

/// What an open that did not open says: the catalog's sentence for the schema version's own refusals, else the database's own words. Exit 5.
fn refused(t: &T, e: &OpenError, err: &mut dyn Write) -> i32 {
    let sentence = match crate::provider_env::schema_refusal(e, t) {
        Some(sentence) => sentence,
        None => match e {
            OpenError::Database(e) => t.msg(Key::OperatorErrorDatabase).with("why", e).text(),
            e => t.msg(Key::OperatorErrorFiles).with("why", e).text(),
        },
    };
    let _ = writeln!(err, "planeter operator: {sentence}");
    exit::LOCAL
}

/// The line that says what migration `version` changes: **the catalog's, by the migration's number** (migration 1 is the baseline, which an open runs by
/// itself and which has no line; migration 2's is `operator.database.migration_2`). `None`: the preview prints the number and the migration's own name
/// as data. **A test holds that every migration of the production registry that is not additive has a line** (`every_exclusive_migration_has_its_line`),
/// so that a later one cannot be shown to an operator as "3. some_internal_name".
pub(crate) fn migration_line(t: &T, version: u64) -> Option<String> {
    match version {
        2 => Some(t.get(Key::OperatorDatabaseMigration2).to_owned()),
        _ => None,
    }
}

/// The preview, in the language of `t`: **one message**, with the migrations' lines, the path, the size and the room as values.
pub(crate) fn preview_text(
    t: &T,
    db_path: &str,
    plan: &Plan,
    line_for: &dyn Fn(&T, u64) -> Option<String>,
) -> String {
    let migrations = plan
        .pending
        .iter()
        .map(|p| match line_for(t, p.version) {
            Some(line) => format!("{}. {line}", p.version),
            None => format!("{}. {}", p.version, p.name),
        })
        .collect::<Vec<_>>()
        .join("\n");
    t.msg(Key::OperatorDatabasePreview)
        .with("migrations", migrations)
        .with("path", db_path)
        .with("size", room(plan.db_bytes, true))
        .with("needed", room(plan.needed, true))
        .with("place", &plan.place)
        // A filesystem that cannot be asked is taken to have room (the engine's rule): the amount is then not known, and a question mark says so.
        .with(
            "found",
            plan.free.map_or_else(|| "?".to_owned(), |f| room(f, false)),
        )
        .text()
}

// ---------------------------------------------------------------------------------------------------------------------------- the tests

#[cfg(test)]
mod tests {
    use super::*;
    use planeter_store_sqlite::testing::{
        Snapshot, TestRegistry, use_test_registry, version_one_file,
    };
    use planeter_store_sqlite::{preview_probing, upgrade_probing};
    use planeter_web::catalog::{EN, Lang};

    fn en() -> T {
        T::new(EN)
    }

    fn ja() -> T {
        T::new(Lang::from_tag("ja").expect("ja is offered"))
    }

    /// A version-1 file of a scratch directory of this test (removed when the guard drops).
    struct Scratch(std::path::PathBuf);
    impl Scratch {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("planeter-opdb-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn db(&self) -> String {
            self.0.join("state.db").display().to_string()
        }
        fn lock(&self) -> String {
            self.0.join("state.db.lock").display().to_string()
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A file at schema version 2 (the current): version 1, then the act.
    fn file_at_version_two(s: &Scratch) -> Snapshot {
        let one = file_at_version_one(s);
        drop(one);
        planeter_store_sqlite::testing::bring_to_current(Path::new(&s.db()));
        Snapshot::of(Path::new(&s.db()))
    }

    fn file_at_version_one(s: &Scratch) -> Snapshot {
        let dump = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../planeter-store-sqlite/tests/fixtures/corpus/0.14.0.sql"),
        )
        .unwrap();
        version_one_file(&dump, &s.0).snapshot
    }

    /// The command over the engine with the room answered by `free` and the registry this thread has chosen.
    fn run_act(
        t: &T,
        s: &Scratch,
        yes: bool,
        free: &'static (dyn Fn(&Path) -> Option<u64> + Sync),
    ) -> (i32, String, String) {
        let preview = move |p: &Path| preview_probing(p, free);
        let upgrade = move |p: &Path| upgrade_probing(p, 5000, free);
        let engine = Engine {
            preview: &preview,
            upgrade: &upgrade,
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = act(t, &engine, &s.db(), &s.lock(), yes, &mut out, &mut err);
        (
            code,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }

    const PLENTY: &(dyn Fn(&Path) -> Option<u64> + Sync) = &|_| Some(50_000_000_000);

    #[test]
    fn the_preview_has_its_lines_in_order_and_ends_with_the_sentence_that_says_what_to_do() {
        let s = Scratch::new("preview-order");
        let before = file_at_version_one(&s);
        let (code, out, err) = run_act(&en(), &s, false, PLENTY);
        assert_eq!((code, err.as_str()), (0, ""), "{out}");
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], "These upgrades are waiting for this database:");
        assert_eq!(
            lines[1],
            "2. stores the lower-case form of every organization and owner handle, and makes the account log append-only",
            "the migration's number and its line (the production registry's migration 2)"
        );
        assert_eq!(lines[2], "An older planeter cannot undo this.");
        assert!(
            lines[3].starts_with(&format!("The database {} is ", s.db()))
                && lines[3].contains("of free room in")
                && lines[3].ends_with(" is free."),
            "{}",
            lines[3]
        );
        assert_eq!(
            lines[4],
            "Nothing was changed. Take a copy of the database first, then run: planeter operator database upgrade --yes.",
            "the last line"
        );
        assert_eq!(lines.len(), 5, "{out}");
        assert_eq!(
            Snapshot::of(Path::new(&s.db())),
            before,
            "the preview wrote"
        );
        // the same, in Japanese, last line included
        let (code, out, _) = run_act(&ja(), &s, false, PLENTY);
        assert_eq!(code, 0);
        assert!(
            out.trim_end()
                .ends_with("次を実行してください: planeter operator database upgrade --yes。"),
            "{out}"
        );
        assert_eq!(Snapshot::of(Path::new(&s.db())), before);
        eprintln!(
            "--- the preview, English ---\n{}--- the preview, Japanese ---\n{out}",
            {
                let (_, o, _) = run_act(&en(), &s, false, PLENTY);
                o
            }
        );
    }

    #[test]
    fn a_line_the_catalog_has_for_a_migration_is_printed_after_its_number() {
        let plan = Plan {
            from: 1,
            pending: vec![planeter_store_sqlite::Pending {
                version: 2,
                name: "keys",
                additive: false,
            }],
            db_bytes: 3 << 20,
            log_bytes: 0,
            needed: 7 << 20,
            free: None,
            place: "/data".to_owned(),
        };
        let text = preview_text(&en(), "/data/state.db", &plan, &|_, v| {
            (v == 2).then(|| "stores the keys".to_owned())
        });
        assert!(text.contains("\n2. stores the keys\n"), "{text}");
        assert!(
            text.contains("is 3 MiB; the upgrade needs 7 MiB of free room in /data; ? is free."),
            "{text}"
        );
    }

    /// **Every migration of the production registry that is not additive has a line in both languages** (and a number the catalog is asked by): so that a
    /// later one is never shown to an operator as "3. some_internal_name".
    #[test]
    fn every_exclusive_migration_of_the_production_registry_has_its_line() {
        let all = planeter_store_sqlite::testing::production_migrations();
        assert!(all.iter().any(|(v, _, additive)| *v == 2 && !additive));
        for (version, name, additive) in all {
            if additive {
                continue;
            }
            for (lang, t) in [("en", en()), ("ja", ja())] {
                let line = migration_line(&t, version);
                assert!(
                    line.as_deref()
                        .is_some_and(|l| !l.is_empty() && !l.contains('{')),
                    "migration {version} ({name}) has no {lang} line in the preview"
                );
            }
        }
    }

    #[test]
    fn a_current_file_says_there_is_nothing_to_do_to_the_preview_and_to_yes_and_writes_nothing() {
        let s = Scratch::new("current");
        let before = file_at_version_two(&s);
        for yes in [false, true] {
            let (code, out, err) = run_act(&en(), &s, yes, PLENTY);
            assert_eq!(
                (code, out.as_str(), err.as_str()),
                (
                    0,
                    "The database is already up to date (schema version 2). There is nothing to do.\n",
                    ""
                ),
                "yes={yes}"
            );
            assert_eq!(
                Snapshot::of(Path::new(&s.db())),
                before,
                "yes={yes}: a current file was written"
            );
        }
        assert!(!Path::new(&s.lock()).exists(), "the lock is let go");
    }

    #[test]
    fn without_a_database_it_says_what_every_operator_command_says_and_makes_none() {
        let s = Scratch::new("none");
        let (code, out, err) = run_act(&en(), &s, false, PLENTY);
        assert_eq!(code, 5);
        assert_eq!(out, "");
        assert_eq!(
            err,
            format!(
                "planeter operator: There is no database at {}. Set PLANETER_DB to the server's database and run the command again.\n",
                s.db()
            )
        );
        assert!(!Path::new(&s.db()).exists());
    }

    #[test]
    fn a_running_server_is_exit_3_with_key_adds_sentence_for_the_preview_too_and_nothing_changes() {
        let s = Scratch::new("running");
        let before = file_at_version_one(&s);
        // The lock of another live process: the parent of this test process stands for the server.
        let holder = ProcessLock::acquire_as(s.lock(), std::os::unix::process::parent_id())
            .expect("the lock is free");
        use_test_registry(Some(TestRegistry::PendingExclusive));
        for yes in [false, true] {
            let (code, out, err) = run_act(&en(), &s, yes, PLENTY);
            assert_eq!(code, 3, "yes={yes}: {err}");
            assert_eq!(out, "");
            assert_eq!(
                err,
                "planeter operator: The server is running. Stop it, run this command again, then start it.\n"
            );
            assert_eq!(Snapshot::of(Path::new(&s.db())), before, "yes={yes}");
        }
        use_test_registry(None);
        drop(holder);
    }

    #[test]
    fn a_short_disk_says_no_room_for_yes_and_names_the_room_in_the_preview_and_changes_nothing() {
        let s = Scratch::new("room");
        let before = file_at_version_one(&s);
        use_test_registry(Some(TestRegistry::PendingExclusive));
        let (code, out, err) = run_act(&en(), &s, true, &|_| Some(0));
        assert_eq!(code, 5, "{out}{err}");
        assert_eq!(out, "");
        assert!(
            err.starts_with("planeter operator: Bringing the database up to date needs ")
                && err.contains("of free room in")
                && err
                    .trim_end()
                    .ends_with("Free some room and try again. Nothing was changed."),
            "{err}"
        );
        assert_eq!(Snapshot::of(Path::new(&s.db())), before);
        // the preview still previews: it says what is free (0 MiB), and the same last line
        let (code, out, _) = run_act(&en(), &s, false, &|_| Some(0));
        use_test_registry(None);
        assert_eq!(code, 0);
        assert!(out.contains("; 0 MiB is free."), "{out}");
        assert_eq!(Snapshot::of(Path::new(&s.db())), before);
    }

    #[test]
    fn yes_runs_the_migration_says_the_existing_sentence_and_a_second_yes_says_nothing_to_do() {
        let s = Scratch::new("yes");
        let before = file_at_version_one(&s);
        use_test_registry(Some(TestRegistry::PendingExclusive));
        let (code, out, err) = run_act(&en(), &s, true, PLENTY);
        assert_eq!((code, err.as_str()), (0, ""), "{out}");
        assert!(
            out.starts_with("The database was brought up to date, to schema version 2, in ")
                && out.trim_end().ends_with(" s."),
            "{out}"
        );
        let after = Snapshot::of(Path::new(&s.db()));
        assert_ne!(after, before);
        let (code, out, _) = run_act(&en(), &s, true, PLENTY);
        use_test_registry(None);
        assert_eq!(code, 0);
        assert_eq!(
            out,
            "The database is already up to date (schema version 2). There is nothing to do.\n"
        );
        assert_eq!(
            Snapshot::of(Path::new(&s.db())),
            after,
            "a second --yes wrote"
        );
    }

    #[test]
    fn a_command_line_that_is_not_understood_is_refused() {
        use std::ffi::OsString;
        // A command line is written as the text a person types (split at the spaces): the words of our own command are not argv for prikk, and
        // the workspace's scans of `"upgrade"` and `"--yes"` (planeter-prikk's tests) see none here but the one in `parse`.
        let line = |typed: &str| {
            let v: Vec<OsString> = typed.split(' ').map(OsString::from).collect();
            crate::operator::split(&v)
        };
        assert_eq!(parse(&line("database upgrade")), Some(false));
        assert_eq!(parse(&line("database upgrade --yes")), Some(true));
        assert_eq!(parse(&line("database upgrade --help")), Some(false));
        for bad in [
            "database",
            "database upgrade now",
            "database upgrade --yes=1",
            "database upgrade --force",
            "database upgrade --yes --yes",
            "database downgrade",
        ] {
            assert_eq!(parse(&line(bad)), None, "{bad:?}");
        }
    }
}
