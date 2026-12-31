//! **The migration machinery's contract** (RFC 016 Amendment 2, M-2 to M-5; package C): a file that is too new, a record that is damaged, a migration
//! that fails half way, two programs opening one old file, and a disk too short. (M-1 is also held by the unit tests of `migrate.rs`; M-6 by the hash
//! of `baseline.rs`; M-7 and the adoption of every release by `corpus.rs`; M-9 by the gate's unit test.) **Every test here holds a registry of the baseline
//! alone** (`OnlyTheBaseline`): they are about the machinery and the first migration; migration 2 is held by `version_2.rs`.)

mod support;

use planeter_store_sqlite::{OpenError, SqliteDb, Stores, set_migration_failpoint};
use rusqlite::Connection;
use support::*;

fn open_err(db: &std::path::Path) -> OpenError {
    match Stores::open_core(db) {
        Err(e) => e,
        Ok(_) => panic!("the file was opened"),
    }
}

/// Everything a refusal must not have changed, as the tests see it: the main file's bytes and the log's length (through `Observer`).
fn adopt(name: &str, dir: &std::path::Path) -> std::path::PathBuf {
    file_from_dump(name, dir)
}

// ------------------------------------------------------------------------------------------------------------------------ M-3: too new

#[test]
fn a_file_at_a_version_this_program_does_not_know_is_refused_before_a_byte_is_written() {
    let _registry = OnlyTheBaseline::on();
    let dir = scratch("too-new");
    let db = adopt("0.14.0", &dir);
    drop(Stores::open_core(&db).unwrap()); // version 1
    {
        let c = Connection::open(&db).unwrap();
        c.execute(
            "INSERT INTO schema_migrations (version, name, applied_at, applied_by) VALUES (2, 'something-later', 1800000000, '9.8.7-rc.1+build')",
            [],
        )
        .unwrap();
    }
    let obs = Observer::new(&db);
    let before = obs.measure();
    match open_err(&db) {
        OpenError::TooNew {
            found,
            known,
            applied_by,
        } => {
            assert_eq!((found, known), (2, 1));
            assert_eq!(
                applied_by, "9.8.7-rc.1+build",
                "it names the program that wrote the greatest version"
            );
        }
        other => panic!("{other:?}"),
    }
    // every way of opening refuses, and none writes
    for server in [false, true] {
        let e = SqliteDb::open_probing(&db, server, 5000, &|_| None)
            .err()
            .expect("refused");
        assert!(matches!(e, OpenError::TooNew { found: 2, .. }), "{e:?}");
    }
    assert!(Stores::open_parts(&db, &[planeter_store_sqlite::Part::AccountOps]).is_err());
    assert!(Stores::open_server(&db, planeter_store_sqlite::Transport::Off).is_err());
    assert_eq!(
        obs.measure(),
        before,
        "a refusal writes nothing, to the file or to the log"
    );
}

/// **M-1 and M-3:** a record that is not of the form this program writes is `Damaged`: never repaired, never printed (the words of the error are the
/// program's), and **no byte is written** by the refused open.
#[test]
fn a_damaged_record_is_refused_never_repaired_and_never_printed() {
    let _registry = OnlyTheBaseline::on();
    let hostile_long = "a".repeat(10_000);
    let cases: Vec<(&str, String)> = vec![
        ("an unknown name for a known version", "UPDATE schema_migrations SET name = 'not-the-baseline'".into()),
        ("a gap", "INSERT INTO schema_migrations VALUES (3, 'later', 1800000000, '1.0.0')".into()),
        ("a version that is not a positive number", "INSERT INTO schema_migrations VALUES (0, 'zero', 1800000000, '1.0.0')".into()),
        ("an applied_at that is not a positive integer", "UPDATE schema_migrations SET applied_at = 0".into()),
        ("an applied_at that is text", "UPDATE schema_migrations SET applied_at = 'yesterday'".into()),
        ("an applied_by with a control character", "UPDATE schema_migrations SET applied_by = char(27) || '[31m' || char(10) || 'x'".into()),
        ("an applied_by of ten thousand characters", format!("UPDATE schema_migrations SET applied_by = '{hostile_long}'")),
        ("an applied_by that is not a version", "UPDATE schema_migrations SET applied_by = '1.0 && rm -rf /'".into()),
        ("a name with a space", "UPDATE schema_migrations SET name = 'base line'".into()),
        ("an empty record's table of another shape", "DROP TABLE schema_migrations; CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, name TEXT)".into()),
        ("a record that is a view", "DROP TABLE schema_migrations; CREATE VIEW schema_migrations AS SELECT 1 AS version, 'baseline' AS name, 1 AS applied_at, '1' AS applied_by".into()),
        ("a missing column", "DROP TABLE schema_migrations; CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, name TEXT NOT NULL, applied_at INTEGER NOT NULL)".into()),
        ("a version beyond a gap above the known", "INSERT INTO schema_migrations VALUES (7, 'seven', 1800000000, '1.0.0')".into()),
    ];
    for (i, (what, sql)) in cases.iter().enumerate() {
        let dir = scratch(&format!("damaged-{i}"));
        let db = adopt("0.14.0", &dir);
        drop(Stores::open_core(&db).unwrap());
        Connection::open(&db).unwrap().execute_batch(sql).unwrap();
        let obs = Observer::new(&db);
        let before = obs.measure();
        let e = open_err(&db);
        assert!(matches!(e, OpenError::Damaged), "{what}: {e:?}");
        for text in [e.to_string(), format!("{e:?}")] {
            assert!(
                !text.contains(&hostile_long[..50])
                    && !text.contains('\u{1b}')
                    && !text.contains("rm -rf"),
                "{what}: printed raw: {text}"
            );
            assert!(text.len() < 1000, "{what}");
        }
        assert!(
            SqliteDb::open_probing(&db, true, 5000, &|_| None).is_err(),
            "{what}: the server"
        );
        assert_eq!(obs.measure(), before, "{what}: a refusal writes nothing");
    }
}

/// A **too-new** file is read as such even when its greatest row is hostile: the program says only what it could verify (nothing from a row it does not trust).
#[test]
fn a_too_new_file_with_a_hostile_applied_by_is_damaged_not_too_new() {
    let _registry = OnlyTheBaseline::on();
    let dir = scratch("too-new-hostile");
    let db = adopt("0.14.0", &dir);
    drop(Stores::open_core(&db).unwrap());
    Connection::open(&db)
        .unwrap()
        .execute(
            "INSERT INTO schema_migrations VALUES (2, 'later', 1800000000, ?1)",
            ["x\u{1b}[2J".repeat(2000)],
        )
        .unwrap();
    assert!(matches!(open_err(&db), OpenError::Damaged));
}

// ------------------------------------------------------------------------------------------------------------------ M-4: safe to run again

#[test]
fn a_failure_inside_the_baseline_leaves_the_file_as_it_was_and_the_next_open_completes_it() {
    let _registry = OnlyTheBaseline::on();
    for (name, point) in [
        ("0.1.0", "after_structure"),
        ("0.9.0", "after_keys"),
        ("0.13.0", "end"),
        (VARIANT_KEYLESS, "after_keys"),
        (VARIANT_KEYLESS, "after_structure"),
        ("0.14.0", "end"),
    ] {
        let tag = format!("{}-{point}", name.replace('/', "-"));
        let clean_dir = scratch(&format!("m4-clean-{tag}"));
        let clean = adopt(name, &clean_dir);
        drop(Stores::open_core(&clean).unwrap());
        let clean_fp = fingerprint(&Connection::open(&clean).unwrap());
        let clean_rows = rows_in(&Connection::open(&clean).unwrap());

        let dir = scratch(&format!("m4-{tag}"));
        let db = adopt(name, &dir);
        let obs = Observer::new(&db);
        let (fp, rows, before) = (fingerprint(&obs.conn), rows_in(&obs.conn), obs.measure());
        set_migration_failpoint(Some(point));
        let e = open_err(&db);
        set_migration_failpoint(None);
        match &e {
            OpenError::MigrationFailed {
                version,
                name: n,
                detail,
            } => {
                assert_eq!((*version, *n), (1, "baseline"), "{tag}");
                assert!(detail.contains(point), "{tag}: {detail}");
            }
            other => panic!("{tag}: {other:?}"),
        }
        let said = e.to_string();
        assert!(
            !said.contains("failpoint"),
            "{tag}: the engine's text is for a log, not for the person: {said}"
        );
        assert_eq!(
            fingerprint(&obs.conn),
            fp,
            "{tag}: the file's schema is as it was"
        );
        assert_eq!(
            rows_in(&obs.conn),
            rows,
            "{tag}: the file's rows are as they were"
        );
        assert_eq!(
            obs.measure().file,
            before.file,
            "{tag}: the file's bytes are as they were"
        );

        // the next open completes it, and the result is a clean run's
        drop(Stores::open_core(&db).unwrap());
        assert_eq!(
            fingerprint(&obs.conn),
            clean_fp,
            "{tag}: the same file as a clean run"
        );
        let (mine, theirs) = (rows_in(&obs.conn), &clean_rows);
        assert_eq!(
            rows_beyond_the_steps(&rows, &mine),
            Vec::<String>::new(),
            "{tag}"
        );
        for (table, (_, r)) in theirs {
            if table != "schema_migrations" && table != "tokens" {
                assert_eq!(&mine[table].1, r, "{tag}: {table}");
            }
        }
        assert_eq!(mine["schema_migrations"].1.len(), 1, "{tag}");
    }
}

// ------------------------------------------------------------------------------------------------------------------------- M-2: two writers

/// A held write lock past the wait is `Busy`, **never the engine's text**; nothing is written by the one that gave up.
#[test]
fn an_open_that_cannot_get_the_write_lock_is_busy_and_writes_nothing() {
    let _registry = OnlyTheBaseline::on();
    let dir = scratch("busy");
    let db = adopt("0.9.0", &dir);
    let holder = Connection::open(&db).unwrap();
    holder.execute_batch("BEGIN IMMEDIATE").unwrap();
    let obs_before = std::fs::read(&db).unwrap();
    for server in [false, true] {
        let started = std::time::Instant::now();
        let e = SqliteDb::open_probing(&db, server, 150, &|_| None)
            .err()
            .expect("refused");
        assert!(matches!(e, OpenError::Busy), "{e:?}");
        assert!(
            started.elapsed() >= std::time::Duration::from_millis(100),
            "it waited"
        );
        let said = format!("{e} {e:?}");
        assert!(!said.contains("locked"), "never the engine's words: {said}");
    }
    holder.execute_batch("ROLLBACK").unwrap();
    assert_eq!(
        std::fs::read(&db).unwrap(),
        obs_before,
        "nothing was written"
    );
    // and once the lock is let go, the open goes through
    drop(Stores::open_core(&db).unwrap());
}

/// Two programs open one old file at once: **both succeed, or the loser is `Busy`**; the file is what one migration makes; no raw "database is locked".
#[test]
fn two_opens_of_one_old_file_make_one_migration() {
    let _registry = OnlyTheBaseline::on();
    for round in 0..12 {
        let name = if round % 2 == 0 {
            "0.9.0"
        } else {
            VARIANT_KEYLESS
        };
        let dir = scratch(&format!("race-{round}"));
        let db = adopt(name, &dir);
        let clean_dir = scratch(&format!("race-clean-{round}"));
        let clean = adopt(name, &clean_dir);
        drop(Stores::open_core(&clean).unwrap());

        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let results: Vec<_> = (0..2)
            .map(|_| {
                let (db, barrier) = (db.clone(), barrier.clone());
                std::thread::spawn(move || {
                    let _registry = OnlyTheBaseline::on();
                    barrier.wait();
                    SqliteDb::open_probing(&db, false, 20_000, &|_| None)
                        .map(|d| d.migrated().is_some())
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect();
        let mut migrated_by = 0;
        for r in &results {
            match r {
                Ok(true) => migrated_by += 1,
                Ok(false) => {}
                Err(OpenError::Busy) => {}
                Err(e) => panic!("round {round}: {e:?} ({e})"),
            }
        }
        assert_eq!(
            migrated_by,
            1,
            "round {round}: exactly one open did the migration: {:?}",
            results.iter().map(|r| r.is_ok()).collect::<Vec<_>>()
        );
        let (a, b) = (
            Connection::open(&db).unwrap(),
            Connection::open(&clean).unwrap(),
        );
        assert_eq!(fingerprint(&a), fingerprint(&b), "round {round}");
        let (ra, rb) = (rows_in(&a), rows_in(&b));
        assert_eq!(
            ra["schema_migrations"].1.len(),
            1,
            "round {round}: one row in the record"
        );
        for table in ["accounts", "repositories"] {
            if let (Some(x), Some(y)) = (ra.get(table), rb.get(table)) {
                assert_eq!(x.1, y.1, "round {round}: {table}");
            }
        }
    }
}

// ------------------------------------------------------------------------------------------------------------------------------ M-5: room

/// The boundary, on both sides, with a faked free-space function: one byte short is `NoRoom` (and **nothing is written**); exactly enough opens.
#[test]
fn the_room_check_has_its_boundary_and_a_refusal_writes_nothing() {
    let _registry = OnlyTheBaseline::on();
    for name in ["0.1.0", "0.9.0", "0.12.0", VARIANT_KEYLESS] {
        for server in [false, true] {
            let tag = format!("{}-{server}", name.replace('/', "-"));
            let dir = scratch(&format!("room-{tag}"));
            let db = adopt(name, &dir);
            let obs = Observer::new(&db);
            let before = obs.measure();
            let e = SqliteDb::open_probing(&db, server, 5000, &|_| Some(0))
                .err()
                .expect("no room at all");
            let OpenError::NoRoom {
                needed,
                free,
                place,
            } = e
            else {
                panic!("{tag}: {e:?}")
            };
            assert_eq!(free, 0, "{tag}");
            assert!(
                needed >= 2 << 20,
                "{tag}: at least the margin of two MiB: {needed}"
            );
            assert!(!place.is_empty());
            assert_eq!(obs.measure(), before, "{tag}: a refusal writes nothing");
            // one byte short
            let e = SqliteDb::open_probing(&db, server, 5000, &move |_| Some(needed - 1))
                .err()
                .expect("one byte short");
            assert!(
                matches!(e, OpenError::NoRoom { needed: n, free, .. } if n == needed && free == needed - 1),
                "{tag}: {e:?}"
            );
            assert_eq!(obs.measure(), before, "{tag}");
            // exactly enough
            assert!(
                SqliteDb::open_probing(&db, server, 5000, &move |_| Some(needed)).is_ok(),
                "{tag}: exactly enough opens"
            );
        }
    }
}

/// A filesystem that cannot be asked has room; a fresh file needs none; a current file needs none (an open that has nothing to do asks nothing).
#[test]
fn no_answer_means_room_and_a_fresh_or_current_file_needs_none() {
    let _registry = OnlyTheBaseline::on();
    let dir = scratch("room-none");
    let db = adopt("0.9.0", &dir);
    assert!(
        SqliteDb::open_probing(&db, true, 5000, &|_| None).is_ok(),
        "no answer: room"
    );
    // now current: free space 0 is not asked about
    assert!(
        SqliteDb::open_probing(&db, true, 5000, &|_| Some(0)).is_ok(),
        "a current file needs nothing"
    );
    let fresh = dir.join("fresh.db");
    assert!(
        SqliteDb::open_probing(&fresh, true, 5000, &|_| Some(0)).is_ok(),
        "a fresh file is made, not migrated"
    );
}

/// **The formula's bound holds:** for every file of the corpus, the bytes the operator-style migration writes (the file's growth and the log's) are
/// no more than the room it asked for; the server's, which asks for more when the old `sessions` table is there, asks for at least as much.
#[test]
fn the_room_asked_for_covers_what_the_migration_writes_for_every_file_of_the_corpus() {
    let _registry = OnlyTheBaseline::on();
    for name in all_dumps() {
        let tag = name.replace('/', "-");
        let dir = scratch(&format!("bound-{tag}"));
        let db = adopt(name, &dir);
        let obs = Observer::new(&db);
        let before = obs.measure();
        let asked = |server: bool| match SqliteDb::open_probing(&db, server, 5000, &|_| Some(0)) {
            Err(OpenError::NoRoom { needed, .. }) => needed,
            Ok(_) => 0,
            Err(e) => panic!("{tag}: {e:?}"),
        };
        let (operator, server) = (asked(false), asked(true));
        assert!(
            server >= operator,
            "{tag}: the server asks for at least as much"
        );
        assert!(operator >= 2 << 20, "{tag}: the margin at least");
        assert_eq!(obs.measure(), before, "{tag}");
        drop(SqliteDb::open_probing(&db, false, 5000, &|_| None).unwrap());
        let wrote = obs.measure().written_since(&before);
        eprintln!(
            "room {tag}: file {} B, log {} B, wrote {wrote} B, operator asked {operator} B, server asked {server} B",
            before.file.len(),
            before.log
        );
        assert!(
            wrote <= operator,
            "{tag}: the migration wrote {wrote} bytes and asked for {operator}"
        );
    }
}

// ------------------------------------------------------ the room is derived from what the migration writes (D-244), at 100,000 rows

/// A 0.14.0 file with `n` accounts made by SQL (`keyed`: with the handle's key, as a 0.14.0 file has, or without it, as no release makes it), and
/// the room its migration asks for, and what the migration then writes.
fn big_file(tag: &str, n: u32, keyed: bool) -> (std::path::PathBuf, u64, u64, u64) {
    let dir = scratch(tag);
    let db = adopt("0.14.0", &dir);
    {
        let c = Connection::open(&db).unwrap();
        let key = if keyed { "'user' || i" } else { "NULL" };
        c.execute_batch(&format!(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {n}) \
             INSERT INTO accounts (user, display_name, email, password_hash, created_at, password_changed_at, handle_key, handle_collides) \
             SELECT 'user' || i, 'Name ' || i, NULL, NULL, 1798290290, 1798290290, {key}, 0 FROM n;"
        ))
        .unwrap();
        c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);").unwrap();
    }
    let obs = Observer::new(&db);
    let before = obs.measure();
    let asked = match SqliteDb::open_probing(&db, false, 5000, &|_| Some(0)) {
        Err(OpenError::NoRoom { needed, .. }) => needed,
        other => panic!("{tag}: {:?}", other.map(|_| ())),
    };
    assert_eq!(obs.measure(), before, "{tag}: the refusal wrote nothing");
    drop(SqliteDb::open_probing(&db, false, 5000, &|_| None).unwrap());
    let after = obs.measure();
    let wrote = after.written_since(&before);
    eprintln!(
        "room {tag}: file {} B, wrote {wrote} B (file grew {} B, log {} B), asked {asked} B",
        before.file.len(),
        after.file.len() - before.file.len(),
        after.log
    );
    (db, before.file.len() as u64, asked, wrote)
}

/// **The commonest upgrade asks for the margin, not for the file's size**: a 0.14.0 file with 100,000 accounts (about ten MB) has no row for the baseline
/// to write, and asks for about two MiB. And it asks for enough.
#[test]
fn a_0_14_0_file_with_a_hundred_thousand_accounts_asks_for_about_two_mib() {
    let _registry = OnlyTheBaseline::on();
    let (_, size, asked, wrote) = big_file("room-100k-keyed", 100_000, true);
    assert!(size > 8 << 20, "the file is big: {size}");
    assert!(
        asked < (2 << 20) + (64 << 10),
        "asked {asked} B for a file of {size} B: the margin and nothing of the file"
    );
    assert!(wrote <= asked, "wrote {wrote} B and asked {asked} B");
}

/// **A file of 100,000 keyless accounts asks for more, and what it asks for covers what the migration writes** (every account gets its key, its flag
/// and its place in the unique index).
#[test]
fn a_file_of_a_hundred_thousand_keyless_accounts_asks_for_more_and_it_covers_what_is_written() {
    let _registry = OnlyTheBaseline::on();
    let (_, size, asked, wrote) = big_file("room-100k-keyless", 100_000, false);
    assert!(asked > (2 << 20) + (4 << 20), "it asks for more: {asked}");
    assert!(
        asked <= 2 * size + (2 << 20) + (64 << 10),
        "never more than twice the file, and the margin: {asked} for {size}"
    );
    assert!(wrote <= asked, "wrote {wrote} B and asked {asked} B");
    // The margin is held, not only the cover (D-245): if a change to the baseline makes the ratio fall below 1.2, the test fails before the constant under-counts.
    let ratio = asked as f64 / wrote as f64;
    eprintln!("room ratio asked/written (100,000 keyless accounts): {ratio:.3}");
    assert!(
        ratio >= 1.2,
        "asked {asked} B for {wrote} B written: the ratio is {ratio:.3}, under 1.2"
    );
}
