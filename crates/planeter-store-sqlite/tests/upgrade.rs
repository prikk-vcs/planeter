//! **The act of the upgrade, with no data change** (RFC 016 Amendment 3, package G1.1 and G1.4): the runner's third way (a pending *exclusive*
//! migration is refused, typed, before any write, by every way of opening), the preview that changes nothing, and the act that runs the migration, on
//! the **test-only exclusive migrations** of `planeter_store_sqlite::testing`. The production registry still holds migration 1 only, so nothing here
//! is a thing a person can meet.
//!
//! "Nothing was changed" is a comparison of bytes: the main file and the `-wal`, before and after ([`Snapshot`]).

mod support;

use std::path::Path;

use planeter_store_sqlite::testing::{
    Snapshot, TestRegistry, open_with, set_test_migration_failpoint, use_test_registry,
    version_one_file,
};
use planeter_store_sqlite::{
    OpenError, Part, Stores, Transport, Upgraded, preview_probing, upgrade_probing,
};
use rusqlite::Connection;
use support::*;

const NO_ROOM_QUESTION: &dyn Fn(&Path) -> Option<u64> = &|_| None;

/// The dumps the file is made from: the seventeen releases, the fresh 0.14.0, the two variants, and the stand-in for a fresh 0.15.0 file (already at
/// version 1: the helper brings every one of them to version 1).
fn dumps() -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = all_dumps()
        .into_iter()
        .map(|n| (n.to_owned(), dump_text(n)))
        .collect();
    let v2 = corpus_dir().join("../corpus-v2/fresh-0.15.0.sql");
    v.push((
        "fresh-0.15.0".to_owned(),
        std::fs::read_to_string(v2).unwrap(),
    ));
    v
}

/// A file at version 1, with two teams in it (so that the rebuild has rows to carry).
fn file_with_teams(tag: &str, dump: &str) -> planeter_store_sqlite::testing::VersionOne {
    let dir = scratch(&format!("upgrade-{tag}"));
    let one = version_one_file(dump, &dir);
    {
        let c = Connection::open(&one.path).unwrap();
        c.execute_batch("INSERT INTO teams (team, org) VALUES ('t1', 'Acme'), ('t2', 'Beta');")
            .unwrap();
        c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
            .unwrap();
    }
    planeter_store_sqlite::testing::VersionOne {
        snapshot: Snapshot::of(&one.path),
        path: one.path,
    }
}

fn teams(path: &Path) -> Vec<(String, String, Option<String>)> {
    let c = Connection::open(path).unwrap();
    let has_key: bool = c
        .prepare("PRAGMA table_info(teams)")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .any(|n| n.unwrap() == "org_key");
    let sql = if has_key {
        "SELECT team, org, org_key FROM teams ORDER BY team"
    } else {
        "SELECT team, org, NULL FROM teams ORDER BY team"
    };
    c.prepare(sql)
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn versions(path: &Path) -> Vec<(i64, String)> {
    let c = Connection::open(path).unwrap();
    c.prepare("SELECT version, name FROM schema_migrations ORDER BY version")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

/// The registry of this thread's opens, for the length of one test body.
fn with_registry<T>(r: TestRegistry, body: impl FnOnce() -> T) -> T {
    use_test_registry(Some(r));
    let out = body();
    use_test_registry(None);
    out
}

// ------------------------------------------------------------------------------------------------------------------ the production registry

/// **The shipped registry is migration 1 (additive) and migration 2 (exclusive, `handle_keys_and_account_log`), and nothing else.** On every file of the
/// corpus brought to version 1, the preview lists exactly migration 2 (writing nothing), the act runs it, a second preview and act find nothing and write
/// nothing (M-7), and the record holds the two rows. (The proofs of what migration 2 does to the rows and the schema are `version_2.rs`.)
#[test]
fn the_production_registry_has_migration_2_pending_on_every_file_of_version_1_and_the_act_runs_it_once()
 {
    for (name, dump) in dumps() {
        let dir = scratch(&format!("upgrade-prod-{}", name.replace('/', "-")));
        let one = version_one_file(&dump, &dir);
        let plan = preview_probing(&one.path, NO_ROOM_QUESTION).unwrap();
        assert_eq!(plan.from, 1, "{name}");
        assert_eq!(
            plan.pending
                .iter()
                .map(|p| (p.version, p.name, p.additive))
                .collect::<Vec<_>>(),
            vec![(2, "handle_keys_and_account_log", false)],
            "{name}: {plan:?}"
        );
        assert_eq!(
            Snapshot::of(&one.path),
            one.snapshot,
            "{name}: the preview wrote"
        );
        assert!(matches!(
            upgrade_probing(&one.path, 5000, NO_ROOM_QUESTION).unwrap(),
            Upgraded::Done(m) if m.to == 2
        ));
        let done = Snapshot::of(&one.path);
        assert_eq!(
            upgrade_probing(&one.path, 5000, NO_ROOM_QUESTION).unwrap(),
            Upgraded::NothingToDo { at: 2 },
            "{name}"
        );
        assert_eq!(
            Snapshot::of(&one.path),
            done,
            "{name}: a second act on a current file wrote (M-7)"
        );
        assert_eq!(
            versions(&one.path),
            vec![
                (1, "baseline".to_owned()),
                (2, "handle_keys_and_account_log".to_owned())
            ],
            "{name}"
        );
        assert!(
            preview_probing(&one.path, NO_ROOM_QUESTION)
                .unwrap()
                .pending
                .is_empty(),
            "{name}"
        );
    }
}

// ------------------------------------------------------------------------------------------------------------------ the refusal

/// **Every program's open refuses a pending exclusive migration, typed, before any write**: the server's open and every operator open, on every file of the
/// corpus. The numbers it carries are the pending ones; the file is the same bytes.
#[test]
fn every_way_of_opening_refuses_a_pending_exclusive_migration_before_any_write() {
    for (name, dump) in dumps() {
        let tag = name.replace('/', "-");
        let one = file_with_teams(&format!("refuse-{tag}"), &dump);
        with_registry(TestRegistry::PendingExclusive, || {
            let refused = |e: OpenError| {
                assert!(
                    matches!(&e, OpenError::NeedsUpgrade { pending } if pending == &[2]),
                    "{name}: {e:?}"
                );
            };
            refused(Stores::open_core(&one.path).err().expect("refused"));
            refused(
                Stores::open_parts(&one.path, &[Part::AccountOps, Part::AccountEvents])
                    .err()
                    .expect("refused"),
            );
            refused(
                Stores::open_server(&one.path, Transport::SpoolAndArtifacts)
                    .err()
                    .expect("refused"),
            );
            refused(Stores::open(&one.path).err().expect("refused"));
            for server in [false, true] {
                refused(
                    planeter_store_sqlite::SqliteDb::open_probing(
                        &one.path,
                        server,
                        5000,
                        NO_ROOM_QUESTION,
                    )
                    .err()
                    .expect("refused"),
                );
            }
        });
        assert_eq!(
            Snapshot::of(&one.path),
            one.snapshot,
            "{name}: a refusal wrote"
        );
        assert_eq!(versions(&one.path), vec![(1, "baseline".to_owned())]);
    }
}

/// The refusal is the same whether the file waits for one exclusive migration or for an additive one before it (the numbers are all the pending).
#[test]
fn a_file_below_the_baseline_with_an_exclusive_migration_behind_it_names_every_pending_number() {
    let dir = scratch("upgrade-below");
    let db = file_from_dump("0.14.0", &dir);
    let snapshot = Snapshot::of(&db);
    let e = with_registry(TestRegistry::PendingExclusive, || {
        Stores::open_core(&db).err().expect("refused")
    });
    assert!(
        matches!(&e, OpenError::NeedsUpgrade { pending } if pending == &[1, 2]),
        "{e:?}"
    );
    assert_eq!(
        Snapshot::of(&db),
        snapshot,
        "nothing was written, not even the baseline"
    );
}

// ------------------------------------------------------------------------------------------------------------------ the preview

/// The preview lists the migration (number, name, not additive), the sizes and the room, and **writes nothing**; a missing file is an error and no file
/// is made.
#[test]
fn the_preview_lists_what_is_pending_and_writes_nothing() {
    let one = file_with_teams("preview", &dump_text("0.14.0"));
    let plan = with_registry(TestRegistry::PendingExclusive, || {
        preview_probing(&one.path, &|_| Some(10_000_000_000)).unwrap()
    });
    assert_eq!(plan.from, 1);
    assert_eq!(plan.pending.len(), 1);
    assert_eq!(
        (
            plan.pending[0].version,
            plan.pending[0].name,
            plan.pending[0].additive
        ),
        (2, "test-exclusive", false)
    );
    assert_eq!(plan.db_bytes, one.snapshot.file.len() as u64);
    assert_eq!(plan.log_bytes, one.snapshot.log.len() as u64);
    assert!(plan.needed > 2 * plan.db_bytes, "{plan:?}");
    assert_eq!(plan.free, Some(10_000_000_000));
    assert_eq!(
        Snapshot::of(&one.path),
        one.snapshot,
        "the preview wrote to the file or its log"
    );
    // a path that is not there is an error, and no file is made
    let missing = scratch("upgrade-preview-missing").join("nothing.db");
    assert!(preview_probing(&missing, NO_ROOM_QUESTION).is_err());
    assert!(upgrade_probing(&missing, 5000, NO_ROOM_QUESTION).is_err());
    assert!(
        !missing.exists(),
        "an act on a path that is not a database made one"
    );
}

/// A file made by a newer program is refused by the preview and the act with the same typed error as the open's, and nothing is written.
#[test]
fn the_preview_and_the_act_refuse_a_file_that_is_too_new_or_damaged_as_the_open_does() {
    let one = file_with_teams("preview-too-new", &dump_text("0.14.0"));
    {
        let c = Connection::open(&one.path).unwrap();
        c.execute(
            "INSERT INTO schema_migrations (version, name, applied_at, applied_by) VALUES (2, 'handle_keys_and_account_log', 1800000000, '9.8.6'), (3, 'later', 1800000000, '9.8.7')",
            [],
        )
        .unwrap();
        c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
            .unwrap();
    }
    let snapshot = Snapshot::of(&one.path);
    assert!(matches!(
        preview_probing(&one.path, NO_ROOM_QUESTION),
        Err(OpenError::TooNew {
            found: 3,
            known: 2,
            ..
        })
    ));
    assert!(matches!(
        upgrade_probing(&one.path, 5000, NO_ROOM_QUESTION),
        Err(OpenError::TooNew { .. })
    ));
    assert_eq!(Snapshot::of(&one.path), snapshot);
}

// ------------------------------------------------------------------------------------------------------------------ the act

/// The act runs the migration: the rows are carried, the record has its row, a second act does nothing and writes nothing, and the open of the program
/// that knows the version succeeds without a word.
#[test]
fn the_act_runs_the_exclusive_migration_once_and_a_second_act_writes_nothing() {
    let one = file_with_teams("act", &dump_text("0.14.0"));
    let done = with_registry(TestRegistry::PendingExclusive, || {
        upgrade_probing(&one.path, 5000, &|_| Some(10_000_000_000)).unwrap()
    });
    match done {
        Upgraded::Done(m) => assert_eq!(m.to, 2),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        versions(&one.path),
        vec![(1, "baseline".to_owned()), (2, "test-exclusive".to_owned())]
    );
    assert_eq!(
        teams(&one.path),
        vec![
            ("t1".into(), "Acme".into(), Some("acme".into())),
            ("t2".into(), "Beta".into(), Some("beta".into())),
        ],
        "the rebuilt table carries every row"
    );
    // a second act: nothing to do, not a byte written (M-7); and the instrument sees a write when there is one
    let after = Snapshot::of(&one.path);
    assert_ne!(
        after, one.snapshot,
        "the snapshot did not see the act's own writes"
    );
    let again = with_registry(TestRegistry::PendingExclusive, || {
        upgrade_probing(&one.path, 5000, &|_| Some(10_000_000_000)).unwrap()
    });
    assert_eq!(again, Upgraded::NothingToDo { at: 2 });
    assert_eq!(
        Snapshot::of(&one.path),
        after,
        "a second act on a current file wrote"
    );
    // the program that knows version 2 opens it and says nothing
    with_registry(TestRegistry::PendingExclusive, || {
        let opened = open_with(
            &one.path,
            Some(TestRegistry::PendingExclusive),
            false,
            NO_ROOM_QUESTION,
        )
        .unwrap();
        assert!(
            opened.migrated().is_none(),
            "an open of a current file says nothing"
        );
    });
    assert_eq!(
        Snapshot::of(&one.path),
        after,
        "the open of a current file wrote (M-7)"
    );
}

/// **A failure at each of the four statements of the rebuild leaves the file as it was**, the preview still lists the migration, and the next act
/// completes.
#[test]
fn a_failure_at_every_statement_leaves_the_file_as_it_was_and_the_next_act_completes() {
    for point in [
        "test_exclusive_after_create",
        "test_exclusive_after_copy",
        "test_exclusive_after_drop",
        "test_exclusive_after_rename",
    ] {
        let one = file_with_teams(point, &dump_text("0.14.0"));
        with_registry(TestRegistry::PendingExclusive, || {
            set_test_migration_failpoint(Some(point));
            let e = upgrade_probing(&one.path, 5000, NO_ROOM_QUESTION).unwrap_err();
            set_test_migration_failpoint(None);
            assert!(
                matches!(&e, OpenError::MigrationFailed { version: 2, name: "test-exclusive", detail } if detail.contains(point)),
                "{point}: {e:?}"
            );
            assert_eq!(
                Snapshot::of(&one.path),
                one.snapshot,
                "{point}: the failed act changed the file or its log"
            );
            let plan = preview_probing(&one.path, NO_ROOM_QUESTION).unwrap();
            assert_eq!(plan.pending.len(), 1, "{point}: the preview still lists it");
            assert_eq!(
                teams(&one.path).len(),
                2,
                "{point}: the rows are where they were"
            );
            match upgrade_probing(&one.path, 5000, NO_ROOM_QUESTION).unwrap() {
                Upgraded::Done(m) => assert_eq!(m.to, 2, "{point}"),
                other => panic!("{point}: {other:?}"),
            }
        });
        assert_eq!(teams(&one.path).len(), 2, "{point}");
    }
}

/// **Two programs at once**: two acts on one file; one runs it and the other finds it done (or is told another program is at it): never the engine's
/// own "database is locked".
#[test]
fn two_acts_at_once_make_one_migration_and_never_say_the_database_is_locked() {
    for round in 0..8 {
        let one = file_with_teams(&format!("race-{round}"), &dump_text("0.14.0"));
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let results: Vec<_> = (0..2)
            .map(|_| {
                let (path, barrier) = (one.path.clone(), barrier.clone());
                std::thread::spawn(move || {
                    use_test_registry(Some(TestRegistry::PendingExclusive));
                    barrier.wait();
                    upgrade_probing(&path, 20_000, NO_ROOM_QUESTION)
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect();
        let mut did = 0;
        for r in &results {
            match r {
                Ok(Upgraded::Done(_)) => did += 1,
                Ok(Upgraded::NothingToDo { .. }) | Err(OpenError::Busy) => {}
                Err(e) => panic!("round {round}: {e:?} ({e})"),
            }
        }
        assert_eq!(did, 1, "round {round}: exactly one act ran it: {results:?}");
        assert_eq!(
            versions(&one.path),
            vec![(1, "baseline".to_owned()), (2, "test-exclusive".to_owned())],
            "round {round}: one row for the migration"
        );
        assert_eq!(teams(&one.path).len(), 2, "round {round}");
    }
}

/// **A short disk**: the boundary on both sides (`needed - 1` is `NoRoom`, `needed` runs), nothing written by the refusal.
#[test]
fn a_short_disk_is_no_room_with_nothing_changed_and_the_boundary_is_exact() {
    let one = file_with_teams("room", &dump_text("0.14.0"));
    with_registry(TestRegistry::PendingExclusive, || {
        let needed = preview_probing(&one.path, NO_ROOM_QUESTION).unwrap().needed;
        let e = upgrade_probing(&one.path, 5000, &|_| Some(needed - 1)).unwrap_err();
        match e {
            OpenError::NoRoom {
                needed: n, free, ..
            } => assert_eq!((n, free), (needed, needed - 1)),
            other => panic!("{other:?}"),
        }
        assert_eq!(
            Snapshot::of(&one.path),
            one.snapshot,
            "a refusal for room wrote"
        );
        let e = upgrade_probing(&one.path, 5000, &|_| Some(0)).unwrap_err();
        assert!(matches!(e, OpenError::NoRoom { free: 0, .. }), "{e:?}");
        assert_eq!(Snapshot::of(&one.path), one.snapshot);
        // exactly enough
        assert!(matches!(
            upgrade_probing(&one.path, 5000, &|_| Some(needed)).unwrap(),
            Upgraded::Done(_)
        ));
    });
}

/// **The foreign-key rule**: a migration that leaves a row that points at nothing is not committed; the file is as it was and the error names the
/// check. (That the runner never switches `foreign_keys` is held by the unit tests of `migrate.rs`, which read the pragma on the connection.)
#[test]
fn a_migration_that_leaves_a_dangling_row_fails_and_leaves_the_file_as_it_was() {
    let one = file_with_teams("fk", &dump_text("0.14.0"));
    with_registry(TestRegistry::ViolatingExclusive, || {
        let e = upgrade_probing(&one.path, 5000, NO_ROOM_QUESTION).unwrap_err();
        match &e {
            OpenError::MigrationFailed {
                version: 2,
                name: "test-violating",
                detail,
            } => assert!(detail.contains("foreign key"), "{detail}"),
            other => panic!("{other:?}"),
        }
    });
    assert_eq!(Snapshot::of(&one.path), one.snapshot);
    assert_eq!(versions(&one.path), vec![(1, "baseline".to_owned())]);
    let c = Connection::open(&one.path).unwrap();
    let tables: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE name IN ('fk_parent', 'fk_child')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(tables, 0, "the half-made tables are gone");
}
