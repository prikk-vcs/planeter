//! **Migration 2, `handle_keys_and_account_log`, held** (RFC 016 Amendment 3, package G2): a fresh file takes it at the open; the corpus runs through the
//! act and lands on the golden of version 2; the room has its exact boundary; the triggers of a migrated file are the triggers of a fresh one (M-10); the
//! four writers store the key; the collisions already in a file are counted and never refused; the engine has no SQL `lower(` left.
//!
//! The kill matrix (a SIGKILL after every statement, on the real binary) is `crates/planeter/tests/operator_database.rs`; the older programs on the
//! real released binaries are `tools/upgrade-look/`.

mod support;

use std::path::{Path, PathBuf};

use planeter_core::creation::handle_key;
use planeter_store_sqlite::testing::{Snapshot, version_one_file};
use planeter_store_sqlite::{
    OpenError, SqliteAccountOps, SqliteDb, SqliteMembershipStore, SqliteRepositoryStore, Stores,
    Transport, Upgraded, preview_probing, upgrade_probing,
};
use rusqlite::Connection;
use support::*;

const NO_ROOM_QUESTION: &dyn Fn(&Path) -> Option<u64> = &|_| None;

/// The dumps the files are made from: the seventeen releases, the fresh 0.14.0, the two variants of version 1, the stand-in for a fresh 0.15.0, and
/// the three collision variants of the corpus of version 2.
fn dumps() -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = all_dumps()
        .into_iter()
        .map(|n| (n.to_owned(), dump_text(n)))
        .collect();
    let v2 = corpus_dir().join("../corpus-v2");
    v.push((
        "fresh-0.15.0".to_owned(),
        std::fs::read_to_string(v2.join("fresh-0.15.0.sql")).unwrap(),
    ));
    for name in COLLISION_VARIANTS {
        v.push((
            format!("v2-variants/{name}"),
            std::fs::read_to_string(v2.join(format!("variants/{name}.sql"))).unwrap(),
        ));
    }
    v
}

const COLLISION_VARIANTS: [&str; 3] = [
    "org-role-equals-an-account",
    "repository-owner-equals-an-account",
    "two-orgs-differ-by-case",
];

fn versions(path: &Path) -> Vec<(i64, String, String)> {
    let c = Connection::open(path).unwrap();
    c.prepare("SELECT version, name, applied_by FROM schema_migrations ORDER BY version")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

/// `(type, name, table, sql)` of every trigger of the file, sorted.
fn triggers(c: &Connection) -> Vec<(String, String, String)> {
    c.prepare("SELECT name, tbl_name, sql FROM sqlite_master WHERE type = 'trigger' ORDER BY name")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn pragma_one(c: &Connection, pragma: &str) -> String {
    c.query_row(&format!("PRAGMA {pragma}"), [], |r| r.get::<_, String>(0))
        .unwrap()
}

// -------------------------------------------------------------------------------------------------------------------------- G2.1: a fresh file

/// (a) An empty path opened by the program ends at version 2, on the golden, and says nothing: it is made, not brought up to date.
#[test]
fn an_empty_path_opened_by_the_program_ends_at_version_2_on_the_golden_and_says_nothing() {
    let dir = scratch("v2-fresh");
    let path = dir.join("fresh.db");
    let stores = Stores::open(&path).unwrap();
    assert!(stores.migrated.is_none(), "made, not brought up to date");
    assert_eq!(
        stores.accounts_migration,
        planeter_store_sqlite::AccountsMigration::default(),
        "nothing counted, nothing said"
    );
    drop(stores);
    let c = Connection::open(&path).unwrap();
    assert_fresh(&fingerprint(&c), "a fresh file");
    assert_eq!(
        versions(&path)
            .into_iter()
            .map(|(v, n, _)| (v, n))
            .collect::<Vec<_>>(),
        vec![
            (1, "baseline".to_owned()),
            (2, "handle_keys_and_account_log".to_owned())
        ]
    );
    assert!(
        versions(&path)
            .iter()
            .all(|(_, _, by)| by == env!("CARGO_PKG_VERSION"))
    );
    // the same by every way of opening, and in memory
    for name in ["core", "server", "ops"] {
        let p = dir.join(format!("{name}.db"));
        match name {
            "core" => drop(Stores::open_core(&p).unwrap()),
            "server" => drop(Stores::open_server(&p, Transport::SpoolAndArtifacts).unwrap()),
            _ => drop(Stores::open_parts(&p, &[planeter_store_sqlite::Part::AccountOps]).unwrap()),
        }
        assert_fresh(&fingerprint(&Connection::open(&p).unwrap()), name);
    }
    let mem = Stores::open_in_memory().unwrap();
    assert_fresh(&fingerprint(&mem.connection()), "in memory");
}

/// (b) Two programs open one empty path at once: both end at version 2; one makes it, the other finds it made; the record has each row once.
#[test]
fn two_programs_opening_one_empty_path_at_once_both_end_at_version_2() {
    for round in 0..16 {
        let dir = scratch(&format!("v2-fresh-race-{round}"));
        let path: PathBuf = dir.join("fresh.db");
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let results: Vec<_> = (0..2)
            .map(|_| {
                let (path, barrier) = (path.clone(), barrier.clone());
                std::thread::spawn(move || {
                    barrier.wait();
                    SqliteDb::open_probing(&path, false, 20_000, &|_| None)
                        .map(|d| d.migrated().is_some())
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect();
        for r in &results {
            match r {
                Ok(migrated) => assert!(
                    !migrated,
                    "round {round}: a fresh file is made, not migrated"
                ),
                Err(e) => panic!("round {round}: {e:?} ({e})"),
            }
        }
        let c = Connection::open(&path).unwrap();
        assert_fresh(&fingerprint(&c), &format!("round {round}"));
        assert_eq!(versions(&path).len(), 2, "round {round}: each row once");
    }
}

/// (c) The gate still refuses a file **with tables** and a pending exclusive migration: every way of opening, typed, with the pending number, and not a
/// byte written (on every file of the corpus: `upgrade.rs` holds it on the test registry, this on the shipped one).
#[test]
fn the_gate_refuses_a_file_with_tables_and_migration_2_pending_by_every_way_of_opening() {
    for (name, dump) in dumps() {
        let dir = scratch(&format!("v2-gate-{}", name.replace('/', "-")));
        let one = version_one_file(&dump, &dir);
        for server in [false, true] {
            let e = SqliteDb::open_probing(&one.path, server, 5000, &|_| None)
                .err()
                .expect("refused");
            assert!(
                matches!(&e, OpenError::NeedsUpgrade { pending } if pending == &[2]),
                "{name}: {e:?}"
            );
        }
        assert!(Stores::open_core(&one.path).is_err());
        assert!(Stores::open_parts(&one.path, &[planeter_store_sqlite::Part::AccountOps]).is_err());
        assert!(Stores::open_server(&one.path, Transport::Off).is_err());
        assert_eq!(
            Snapshot::of(&one.path),
            one.snapshot,
            "{name}: a refusal wrote"
        );
    }
}

// ------------------------------------------------------------------------------------------------------------------ G2.5 (1): the corpus, through the act

/// **Every file of the corpus through the act** (the shipped registry): the golden of version 2, every old row unchanged, the new column the fold of the old,
/// the record's rows, `integrity_check` ok, `foreign_key_check` empty, a second act writes 0 bytes, and the server's start on it writes nothing.
#[test]
fn every_file_of_the_corpus_lands_on_the_golden_of_version_2_through_the_act() {
    let mut table = Vec::new();
    for (name, dump) in dumps() {
        let tag = name.replace('/', "-");
        let dir = scratch(&format!("v2-corpus-{tag}"));
        let one = version_one_file(&dump, &dir);
        let before_conn = Connection::open(&one.path).unwrap();
        let mut before = rows_in(&before_conn);
        let before_counts: Vec<(String, i64)> = ["org_roles", "teams", "repositories"]
            .iter()
            .map(|t| {
                (
                    (*t).to_owned(),
                    before_conn
                        .query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))
                        .unwrap(),
                )
            })
            .collect();
        drop(before_conn);

        // the preview lists migration 2 and writes nothing
        let plan = preview_probing(&one.path, NO_ROOM_QUESTION).unwrap();
        assert_eq!(
            plan.pending.iter().map(|p| p.version).collect::<Vec<_>>(),
            vec![2],
            "{name}"
        );
        assert_eq!(
            Snapshot::of(&one.path),
            one.snapshot,
            "{name}: the preview wrote"
        );

        // the act
        let done = upgrade_probing(&one.path, 5000, NO_ROOM_QUESTION).unwrap();
        assert!(
            matches!(done, Upgraded::Done(m) if m.to == 2),
            "{name}: {done:?}"
        );
        let after_snapshot = Snapshot::of(&one.path);
        let c = Connection::open(&one.path).unwrap();

        // the golden of version 2 (a file that had the old `sessions` table also holds the rewrite's marker until the server's first start)
        let fp = fingerprint(&c);
        assert_fresh(&fp, &format!("{name}: after the act"));

        // every old row is unchanged, and the new column is the fold of the old
        let mut after = rows_in(&c);
        before.remove("schema_migrations");
        after.remove("schema_migrations");
        assert_eq!(
            rows_beyond_the_steps(&before, &after),
            Vec::<String>::new(),
            "{name}: every old row is as it was"
        );
        for (table, col, key) in [
            ("org_roles", "org", "org_key"),
            ("teams", "org", "org_key"),
            ("repositories", "owner", "owner_key"),
        ] {
            let pairs: Vec<(String, String)> = c
                .prepare(&format!("SELECT {col}, {key} FROM {table}"))
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            for (handle, k) in &pairs {
                assert_eq!(
                    k,
                    &handle_key(handle),
                    "{name}: {table}.{key} of {handle:?}"
                );
            }
        }
        // the row counts are equal before and after
        for (t, n) in &before_counts {
            let now: i64 = c
                .query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))
                .unwrap();
            assert_eq!(now, *n, "{name}: {t}");
        }
        // the record
        let v = versions(&one.path);
        assert_eq!(
            v.iter()
                .map(|(n, m, _)| (*n, m.as_str()))
                .collect::<Vec<_>>(),
            vec![(1, "baseline"), (2, "handle_keys_and_account_log")],
            "{name}"
        );
        assert_eq!(v[1].2, env!("CARGO_PKG_VERSION"), "{name}: applied_by");
        // the file is sound
        assert_eq!(pragma_one(&c, "integrity_check"), "ok", "{name}");
        let fk: i64 = c
            .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(fk, 0, "{name}: foreign_key_check");
        drop(c);

        // a second act writes nothing
        assert_eq!(
            upgrade_probing(&one.path, 5000, NO_ROOM_QUESTION).unwrap(),
            Upgraded::NothingToDo { at: 2 },
            "{name}"
        );
        assert_eq!(
            Snapshot::of(&one.path),
            after_snapshot,
            "{name}: a second act wrote"
        );
        // the server's start, as the server makes it (the stores, then the accounts): the first may finish the rewrite a file with the old `sessions`
        // table is due; **the next writes nothing**, and neither is refused
        let start = |path: &Path| {
            let mut stores = Stores::open_server(path, Transport::SpoolAndArtifacts).unwrap();
            stores.open_accounts_observing(&mut |_| {}).unwrap();
            stores.account_ops.key_collisions().unwrap();
        };
        start(&one.path);
        let started = Snapshot::of(&one.path);
        start(&one.path);
        assert_eq!(
            Snapshot::of(&one.path),
            started,
            "{name}: the server's start on a current file wrote"
        );
        table.push(format!(
            "corpus {name}: fingerprint equal (golden of version 2); rows equal ({}); integrity ok; second act 0 B; start on it 0 B",
            before_counts
                .iter()
                .map(|(t, n)| format!("{t} {n}"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    for line in &table {
        eprintln!("{line}");
    }
    assert_eq!(table.len(), 17 + 1 + 2 + 1 + 3);
}

// --------------------------------------------------------------------------------------------------------------------------- M-10: the triggers

/// **M-10:** the triggers of a migrated file are the triggers of a fresh one, every one of them: a rebuild that dropped a trigger and did not make it
/// again fails here, on every file of the corpus.
#[test]
fn the_triggers_of_every_migrated_file_are_the_triggers_of_a_fresh_one() {
    let dir = scratch("v2-triggers");
    let fresh_path = dir.join("fresh.db");
    drop(Stores::open(&fresh_path).unwrap());
    let fresh = triggers(&Connection::open(&fresh_path).unwrap());
    let names: Vec<&str> = fresh.iter().map(|(n, _, _)| n.as_str()).collect();
    assert!(names.contains(&"account_events_no_update"), "{names:?}");
    assert!(names.contains(&"account_events_no_delete"), "{names:?}");
    assert!(
        names.len() >= 4,
        "the review tables' triggers too: {names:?}"
    );
    for (name, dump) in dumps() {
        let dir = scratch(&format!("v2-triggers-{}", name.replace('/', "-")));
        let one = version_one_file(&dump, &dir);
        let before = triggers(&Connection::open(&one.path).unwrap());
        assert!(
            !before
                .iter()
                .any(|(n, _, _)| n.starts_with("account_events_no_")),
            "{name}: version 1 has no account log triggers"
        );
        upgrade_probing(&one.path, 5000, NO_ROOM_QUESTION).unwrap();
        let migrated = triggers(&Connection::open(&one.path).unwrap());
        assert_eq!(
            migrated, fresh,
            "{name}: the triggers differ from a fresh file's"
        );
    }
}

/// The triggers do what they say: an `UPDATE` or a `DELETE` of an event is refused with the trigger's own message, and an `INSERT` works.
#[test]
fn the_account_log_refuses_an_update_and_a_delete_and_takes_an_insert() {
    let db = SqliteDb::open_in_memory().unwrap();
    let conn = db.lock().unwrap();
    conn.execute(
        "INSERT INTO account_events (account, kind, \"by\", detail, at) VALUES ('alice', 'created', 'operator', '', 5)",
        [],
    )
    .unwrap();
    for sql in [
        "UPDATE account_events SET at = 6",
        "UPDATE account_events SET detail = 'x' WHERE id = 1",
        "DELETE FROM account_events",
        "DELETE FROM account_events WHERE id = 1",
    ] {
        let e = conn.execute(sql, []).unwrap_err().to_string();
        assert!(e.contains("account_events is append-only"), "{sql}: {e}");
    }
    conn.execute(
        "INSERT INTO account_events (account, kind, \"by\", detail, at) VALUES ('alice', 'enabled', 'operator', '', 7)",
        [],
    )
    .unwrap();
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM account_events", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 2, "nothing was changed or removed");
}

// ---------------------------------------------------------------------------------------------------------------------------------- the room

/// What a row of the three tables costs, as `needed` counts it: the length of every column's value and 16.
fn row_bytes(values: &[&str]) -> u64 {
    16 + values.iter().map(|v| v.len() as u64).sum::<u64>()
}

/// **The room is the formula, and its boundary is exact:** `needed = 2 × (rows of the three tables) + 64 pages + the log`; `needed - 1` is refused and
/// writes nothing, `needed` runs. And it is not the size of the file: a file made big by another table asks for the same.
#[test]
fn the_room_is_two_times_the_three_tables_and_a_margin_and_its_boundary_is_exact() {
    let dir = scratch("v2-room");
    let one = version_one_file(&dump_text("0.14.0"), &dir);
    // the rows the dump already has (counted here, by a statement of the test's own), and then the ones this test makes
    let mut rows: u64 = {
        let c = Connection::open(&one.path).unwrap();
        let one_sum = |sql: &str| -> u64 {
            c.query_row(sql, [], |r| r.get::<_, i64>(0))
                .unwrap()
                .try_into()
                .unwrap()
        };
        one_sum(
            "SELECT COALESCE(SUM(LENGTH(user) + LENGTH(org) + LENGTH(role) + 16), 0) FROM org_roles",
        ) + one_sum("SELECT COALESCE(SUM(LENGTH(team) + LENGTH(org) + 16), 0) FROM teams")
            + one_sum(
                "SELECT COALESCE(SUM(LENGTH(repo_id) + LENGTH(owner_kind) + LENGTH(owner) + LENGTH(name) + LENGTH(visibility) \
                 + LENGTH(CAST(created_at AS TEXT)) + COALESCE(LENGTH(prikk_format_version), 0) + LENGTH(path) + LENGTH(proposals) + LENGTH(state) + 16), 0) \
                 FROM repositories",
            )
    };
    {
        let c = Connection::open(&one.path).unwrap();
        c.execute_batch("BEGIN").unwrap();
        for i in 0..400 {
            let (user, org, role) = (format!("user{i}"), format!("Org{}", i % 37), "member");
            c.execute(
                "INSERT INTO org_roles (user, org, role) VALUES (?1, ?2, ?3)",
                rusqlite::params![user, org, role],
            )
            .unwrap();
            rows += row_bytes(&[&user, &org, role]);
            let (team, org) = (format!("team{i}"), format!("Org{}", i % 41));
            c.execute(
                "INSERT INTO teams (team, org) VALUES (?1, ?2)",
                rusqlite::params![team, org],
            )
            .unwrap();
            rows += row_bytes(&[&team, &org]);
            let (id, owner, name, path) = (
                format!("repo-{i:05}"),
                format!("Owner{}", i % 53),
                format!("name{i}"),
                format!("/srv/repos/{i}/.prikk"),
            );
            c.execute(
                "INSERT INTO repositories (repo_id, owner_kind, owner, name, visibility, created_at, prikk_format_version, path, proposals, state) \
                 VALUES (?1, 'org', ?2, ?3, 'private', 1798290290, NULL, ?4, 'members', 'ready')",
                rusqlite::params![id, owner, name, path],
            )
            .unwrap();
            rows += row_bytes(&[
                &id,
                "org",
                &owner,
                &name,
                "private",
                "1798290290",
                &path,
                "members",
                "ready",
            ]);
        }
        c.execute_batch("COMMIT").unwrap();
        c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
            .unwrap();
    }
    let page: u64 = Connection::open(&one.path)
        .unwrap()
        .query_row("PRAGMA page_size", [], |r| r.get::<_, i64>(0))
        .unwrap()
        .try_into()
        .unwrap();
    let snapshot = Snapshot::of(&one.path);
    let plan = preview_probing(&one.path, NO_ROOM_QUESTION).unwrap();
    let expected = 2 * rows + 64 * page + plan.log_bytes;
    assert_eq!(plan.log_bytes, snapshot.log.len() as u64);
    assert_eq!(
        plan.needed, expected,
        "needed = 2 x {rows} B of rows + 64 x {page} B + {} B of log",
        plan.log_bytes
    );
    assert!(
        plan.needed < plan.db_bytes,
        "not the file's size: asks {} for a file of {}",
        plan.needed,
        plan.db_bytes
    );
    let needed = plan.needed;
    eprintln!(
        "room: rows {rows} B, page {page} B, log {} B, needed {needed} B, file {} B; boundary {} refuses / {needed} runs",
        plan.log_bytes,
        plan.db_bytes,
        needed - 1
    );
    // one byte short: refused, nothing written
    let short = upgrade_probing(&one.path, 5000, &move |_| Some(needed - 1));
    match short {
        Err(OpenError::NoRoom {
            needed: n, free, ..
        }) => assert_eq!((n, free), (needed, needed - 1)),
        other => panic!("{other:?}"),
    }
    assert_eq!(Snapshot::of(&one.path), snapshot, "a refusal wrote");
    // exactly enough: runs
    let done = upgrade_probing(&one.path, 5000, &move |_| Some(needed)).unwrap();
    assert!(matches!(done, Upgraded::Done(m) if m.to == 2), "{done:?}");
}

// ---------------------------------------------------------------------------------------------------------------------------------- the writers

fn key_of(db: &SqliteDb, sql: &str, p: impl rusqlite::Params) -> Vec<String> {
    let conn = db.lock().unwrap();
    conn.prepare(sql)
        .unwrap()
        .query_map(p, |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn a_team_moved_to_another_organization_has_the_key_of_the_new_one() {
    use planeter_store::{OrgId, TeamId};
    let db = SqliteDb::open_in_memory().unwrap();
    let m = SqliteMembershipStore::new(db.clone());
    m.create_team(TeamId::new("t1"), OrgId::new("Acme"))
        .unwrap();
    assert_eq!(
        key_of(&db, "SELECT org_key FROM teams WHERE team = 't1'", []),
        ["acme"]
    );
    m.create_team(TeamId::new("t1"), OrgId::new("Beta"))
        .unwrap();
    assert_eq!(
        key_of(
            &db,
            "SELECT org || '/' || org_key FROM teams WHERE team = 't1'",
            []
        ),
        ["Beta/beta"],
        "moved Acme to Beta: the key is `beta`, in the same statement"
    );
}

#[test]
fn a_role_upsert_writes_the_key_and_repositories_store_the_fold_under_any_spelling() {
    use planeter_store::{
        OrgId, OrgRole, Owner, ProposalPolicy, RepoId, RepositoryRecord, RepositoryStore,
        Reservation, UserId, Visibility,
    };
    let db = SqliteDb::open_in_memory().unwrap();
    let m = SqliteMembershipStore::new(db.clone());
    m.set_org_role(
        UserId::new("alice"),
        OrgId::new("AcmeCorp"),
        OrgRole::Member,
    )
    .unwrap();
    m.set_org_role(UserId::new("alice"), OrgId::new("AcmeCorp"), OrgRole::Admin)
        .unwrap();
    assert_eq!(
        key_of(&db, "SELECT role || ':' || org_key FROM org_roles", []),
        ["admin:acmecorp"]
    );
    let repos = SqliteRepositoryStore::new(db.clone());
    for (i, owner) in [
        Owner::User("Carol".to_owned()),
        Owner::Org("MiXeD".to_owned()),
        Owner::User("dave".to_owned()),
    ]
    .into_iter()
    .enumerate()
    {
        let r = repos
            .reserve(
                RepositoryRecord {
                    repo_id: RepoId::new(format!("r{i}")),
                    owner,
                    name: "x".to_owned(),
                    visibility: Visibility::Private,
                    created_at: 1,
                    prikk_format_version: None,
                    proposals: ProposalPolicy::default(),
                    path: PathBuf::from(format!("/r{i}")),
                },
                None,
            )
            .unwrap();
        assert!(matches!(r, Reservation::Reserved));
    }
    assert_eq!(
        key_of(
            &db,
            "SELECT owner || '>' || owner_key FROM repositories ORDER BY repo_id",
            []
        ),
        ["Carol>carol", "MiXeD>mixed", "dave>dave"]
    );
}

/// The writers of the organizations' tables refuse another principal's key with the store's own `Invalid`, and the same principal is not a collision.
#[test]
fn the_organizations_writers_refuse_a_handle_another_principal_holds_and_the_same_principal_is_no_collision()
 {
    use planeter_store::{OrgId, OrgRole, StoreError, TeamId, UserId};
    let db = SqliteDb::open_in_memory().unwrap();
    let m = SqliteMembershipStore::new(db.clone());
    let ops = SqliteAccountOps::new(db.clone()).unwrap();
    use planeter_auth::{AccountOps, EventBy};
    ops.create_account(
        "alice",
        "Alice",
        &handle_key("alice"),
        None,
        1,
        EventBy::Operator,
        1,
    )
    .unwrap();
    // an organization named like the account, in any case: refused (the account is ('user', alice); the organization would be ('org', _))
    for org in ["alice", "Alice", "ALICE"] {
        let r = m.set_org_role(UserId::new("bob"), OrgId::new(org), OrgRole::Member);
        assert!(
            matches!(r, Err(StoreError::Invalid(ref s)) if s.starts_with("handle taken")),
            "{org}: {r:?}"
        );
        let t = m.create_team(TeamId::new("t"), OrgId::new(org));
        assert!(matches!(t, Err(StoreError::Invalid(_))), "{org}: {t:?}");
    }
    // an organization and its second row, same spelling: one principal
    m.set_org_role(UserId::new("bob"), OrgId::new("Acme"), OrgRole::Member)
        .unwrap();
    m.set_org_role(UserId::new("carol"), OrgId::new("Acme"), OrgRole::Admin)
        .unwrap();
    m.create_team(TeamId::new("t1"), OrgId::new("Acme"))
        .unwrap();
    m.create_team(TeamId::new("t2"), OrgId::new("Acme"))
        .unwrap();
    // another spelling of it: another principal, same key
    let r = m.set_org_role(UserId::new("dave"), OrgId::new("ACME"), OrgRole::Member);
    assert!(matches!(r, Err(StoreError::Invalid(_))), "{r:?}");
    let t = m.create_team(TeamId::new("t3"), OrgId::new("acme"));
    assert!(matches!(t, Err(StoreError::Invalid(_))), "{t:?}");
    // and the account of the key of an organization is refused by the account writer
    let taken = ops.create_account(
        "acme",
        "Acme",
        &handle_key("acme"),
        None,
        1,
        EventBy::Operator,
        1,
    );
    assert!(
        matches!(taken, Err(planeter_auth::AccountRefusal::HandleTaken)),
        "{taken:?}"
    );
    assert_eq!(
        key_of(
            &db,
            "SELECT COUNT(*) || '' FROM org_roles WHERE org_key = 'acme'",
            []
        ),
        ["2"]
    );
}

// ------------------------------------------------------------------------------------------------------- the engine has no `lower(` left

/// **No `lower(` is left in the engine's non-test code outside baseline's one frozen backfill** (`UPDATE accounts SET handle_key = lower(user) …`): the
/// four questions are asked of stored keys made by the one function.
#[test]
fn no_sql_lower_is_left_in_the_engine_outside_the_baselines_one_frozen_backfill() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut seen = 0;
    let mut hits: Vec<String> = Vec::new();
    for entry in std::fs::read_dir(&src).unwrap() {
        let path = entry.unwrap().path();
        if !path.extension().is_some_and(|e| e == "rs") {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&path).unwrap();
        // The non-test code: before the first `#[cfg(test)]`, without its comment lines.
        let code = text.split("#[cfg(test)]").next().unwrap();
        seen += 1;
        for (n, line) in code.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            if line.to_ascii_lowercase().contains("lower(") {
                hits.push(format!("{name}:{}: {}", n + 1, line.trim()));
            }
        }
    }
    assert!(seen >= 15, "the scan read the sources: {seen}");
    assert_eq!(
        hits.len(),
        1,
        "exactly one `lower(` stays, the baseline's frozen backfill: {hits:#?}"
    );
    assert!(
        hits[0].starts_with("baseline.rs:")
            && hits[0].contains("UPDATE accounts SET handle_key = lower(user)"),
        "{hits:?}"
    );
}

/// The four questions of `handle_taken` use the stored keys' indexes: the three new ones by their named index; the accounts' by the table's own unique
/// partial index when the key is not a colliding one. (The plans are printed for the review request.)
#[test]
fn the_questions_use_the_indexes_of_the_keys() {
    let db = SqliteDb::open_in_memory().unwrap();
    let conn = db.lock().unwrap();
    for (sql, index) in [
        (
            "SELECT 1 FROM org_roles WHERE org_key = 'x'",
            "org_roles_org_key",
        ),
        ("SELECT 1 FROM teams WHERE org_key = 'x'", "teams_org_key"),
        (
            "SELECT 1 FROM repositories WHERE owner_key = 'x'",
            "repositories_owner_key",
        ),
        (
            "SELECT 1 FROM accounts WHERE handle_key = 'x' AND handle_collides = 0",
            "accounts_handle_key",
        ),
    ] {
        let plan: Vec<String> = conn
            .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
            .unwrap()
            .query_map([], |r| r.get::<_, String>(3))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        eprintln!("plan: {sql} -> {plan:?}");
        assert!(plan.iter().any(|p| p.contains(index)), "{sql}: {plan:?}");
    }
    let plan: Vec<String> = conn
        .prepare("EXPLAIN QUERY PLAN SELECT 1 FROM accounts WHERE handle_key = 'x'")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(3))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    eprintln!("plan of the accounts' question as asked (any account of the key counts): {plan:?}");
}

// ------------------------------------------------------------------------------------------------------------------------ G2.4: the collisions

/// The groups `collisions.txt` names for a variant: `(key, entries)`.
fn collisions_of(variant: &str) -> Vec<(String, Vec<String>)> {
    let text = std::fs::read_to_string(corpus_dir().join("../corpus-v2/collisions.txt")).unwrap();
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| {
            let mut parts = l.split('\t');
            (parts.next()? == variant).then(|| {
                let key = parts.next().unwrap().to_owned();
                (key, parts.map(str::to_owned).collect())
            })
        })
        .collect()
}

/// **A collision already in a file is counted, reported and never refused or repaired:** the three variants go through the act, the groups the store
/// reports are the groups of `collisions.txt`, nothing is renamed, the server starts, and reading them writes nothing (M-7).
#[test]
fn the_collisions_in_a_file_are_the_groups_of_the_corpus_and_the_act_does_not_refuse_them() {
    for variant in COLLISION_VARIANTS {
        let dir = scratch(&format!("v2-collisions-{variant}"));
        let text = std::fs::read_to_string(
            corpus_dir().join(format!("../corpus-v2/variants/{variant}.sql")),
        )
        .unwrap();
        let one = version_one_file(&text, &dir);
        let rows_before = {
            let c = Connection::open(&one.path).unwrap();
            let mut r = rows_in(&c);
            r.remove("schema_migrations");
            r
        };
        let done = upgrade_probing(&one.path, 5000, NO_ROOM_QUESTION).unwrap();
        assert!(
            matches!(done, Upgraded::Done(m) if m.to == 2),
            "{variant}: {done:?}"
        );
        // the server starts on it, and reading the state writes nothing
        let mut stores = Stores::open_server(&one.path, Transport::SpoolAndArtifacts).unwrap();
        stores.open_accounts_observing(&mut |_| {}).unwrap();
        let settled = Snapshot::of(&one.path);
        let found = stores.account_ops.key_collisions().unwrap();
        assert_eq!(Snapshot::of(&one.path), settled, "{variant}: reading wrote");
        let want = collisions_of(variant);
        assert!(!want.is_empty(), "{variant}: collisions.txt names it");
        assert_eq!(found, want, "{variant}: the groups are the corpus' own");
        drop(stores);
        // nothing renamed or removed: every old row is as it was
        let c = Connection::open(&one.path).unwrap();
        let mut after = rows_in(&c);
        after.remove("schema_migrations");
        assert_eq!(
            rows_beyond_the_steps(&rows_before, &after),
            Vec::<String>::new(),
            "{variant}"
        );
        eprintln!(
            "collisions {variant}: {} group(s): {}",
            found.len(),
            found
                .iter()
                .map(|(k, e)| format!("{k} = [{}]", e.join(", ")))
                .collect::<Vec<_>>()
                .join("; ")
        );
    }
}

/// A file with no collision reports none (the three variants' counterpart: the fresh stand-in).
#[test]
fn a_file_with_no_collision_reports_none() {
    let db = Stores::open_in_memory().unwrap();
    assert!(db.account_ops.key_collisions().unwrap().is_empty());
    // an account that owns repositories under its own handle, and an organization of many rows, are no collision
    let dir = scratch("v2-no-collision");
    let one = version_one_file(
        &std::fs::read_to_string(corpus_dir().join("../corpus-v2/fresh-0.15.0.sql")).unwrap(),
        &dir,
    );
    upgrade_probing(&one.path, 5000, NO_ROOM_QUESTION).unwrap();
    let mut stores = Stores::open_server(&one.path, Transport::SpoolAndArtifacts).unwrap();
    stores.open_accounts_observing(&mut |_| {}).unwrap();
    {
        let conn = stores.connection();
        conn.execute_batch(
            "INSERT INTO accounts (user, display_name, email, password_hash, created_at, handle_key, handle_collides) VALUES ('carol', 'Carol', NULL, NULL, 1, 'carol', 0);
             INSERT INTO repositories (repo_id, owner_kind, owner, name, visibility, created_at, path, owner_key) VALUES ('a', 'user', 'carol', 'x', 'public', 0, '/a', 'carol'), ('b', 'user', 'carol', 'y', 'public', 0, '/b', 'carol');
             INSERT INTO org_roles (user, org, role, org_key) VALUES ('carol', 'Acme', 'admin', 'acme'), ('bob', 'Acme', 'member', 'acme');
             INSERT INTO teams (team, org, org_key) VALUES ('t1', 'Acme', 'acme');",
        )
        .unwrap();
    }
    assert!(stores.account_ops.key_collisions().unwrap().is_empty());
}

// ------------------------------------------------------------------------------------ addendum 1, A1: an owner `('user', X)` is the account `X`

fn record(id: &str, owner: planeter_store::Owner, name: &str) -> planeter_store::RepositoryRecord {
    planeter_store::RepositoryRecord {
        repo_id: planeter_store::RepoId::new(id),
        owner,
        name: name.to_owned(),
        visibility: planeter_store::Visibility::Private,
        created_at: 1,
        prikk_format_version: None,
        proposals: planeter_store::ProposalPolicy::default(),
        path: PathBuf::from(format!("/{id}")),
    }
}

/// The file of the corpus with a legacy pair (`Carol` and `carol`, flagged, "they keep working and are not renamed"), brought up by the act and opened
/// as the server does.
fn flagged_pair(name: &str) -> (Stores, PathBuf) {
    let dir = scratch(name);
    let one = version_one_file(&dump_text(VARIANT_FLAGGED), &dir);
    upgrade_probing(&one.path, 5000, NO_ROOM_QUESTION).unwrap();
    let mut stores = Stores::open_server(&one.path, Transport::SpoolAndArtifacts).unwrap();
    stores.open_accounts_observing(&mut |_| {}).unwrap();
    (stores, one.path)
}

/// (a) and (b): **each account of a legacy pair places a repository under its own name**, twice (one principal under one spelling is no collision), and the
/// organization of that key is still refused; with a single account `alice`, the owner `Alice` is another principal and is refused.
#[test]
fn the_accounts_of_a_legacy_pair_each_place_a_repository_under_their_own_name() {
    use planeter_store::{Owner, Reservation};
    let (stores, path) = flagged_pair("v2-a1-pair");
    let before = Connection::open(&path)
        .unwrap()
        .query_row("SELECT COUNT(*) FROM repositories", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap();
    let mut n = 0;
    for owner in ["Carol", "carol"] {
        for name in ["first", "second"] {
            n += 1;
            let got = stores
                .repositories
                .reserve(
                    record(&format!("a1-{n}"), Owner::User(owner.to_owned()), name),
                    None,
                )
                .unwrap();
            assert!(
                matches!(got, Reservation::Reserved),
                "the account `{owner}` places `{name}`: {got:?}"
            );
        }
    }
    // the organization of that key, in any spelling, is another principal; and the owner `CAROL` (no account of that spelling) is too
    for (i, owner) in [
        Owner::Org("carol".to_owned()),
        Owner::Org("Carol".to_owned()),
        Owner::User("CAROL".to_owned()),
    ]
    .into_iter()
    .enumerate()
    {
        let got = stores
            .repositories
            .reserve(record(&format!("a1-x{i}"), owner.clone(), "x"), None)
            .unwrap();
        assert!(
            matches!(got, Reservation::NameTaken),
            "{owner:?} beside the pair: {got:?}"
        );
    }
    // the corpus table's `rows equal` is unchanged: the four new rows are the only difference
    let after = Connection::open(&path)
        .unwrap()
        .query_row("SELECT COUNT(*) FROM repositories", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap();
    assert_eq!(after, before + 4);
    eprintln!(
        "a1 pair: Carol and carol each placed two repositories; Org(carol), Org(Carol), User(CAROL) were NameTaken"
    );
    // beside only the account `alice` (no sibling), the owner `Alice` is another principal: refused, as before
    let db = Stores::open_in_memory().unwrap();
    let ops = &db.account_ops;
    use planeter_auth::EventBy;
    ops.create_account(
        "alice",
        "Alice",
        &handle_key("alice"),
        None,
        1,
        EventBy::Operator,
        1,
    )
    .unwrap();
    let got = db
        .repositories
        .reserve(record("s1", Owner::User("Alice".to_owned()), "x"), None)
        .unwrap();
    assert!(matches!(got, Reservation::NameTaken), "{got:?}");
    let got = db
        .repositories
        .reserve(record("s2", Owner::User("alice".to_owned()), "x"), None)
        .unwrap();
    assert!(matches!(got, Reservation::Reserved), "{got:?}");
}

/// (c): **the legacy pair with a repository owned by one of them is not reported across the tables** (the accounts' own group is the only one, in
/// `collisions()`), at the store and in what `account list --check` prints from it.
#[test]
fn a_legacy_pair_with_a_repository_of_one_of_them_is_reported_once_not_across_the_tables() {
    use planeter_store::{Owner, Reservation};
    let (stores, path) = flagged_pair("v2-a1-report");
    for (i, owner) in ["Carol", "carol"].into_iter().enumerate() {
        let got = stores
            .repositories
            .reserve(
                record(&format!("r{i}"), Owner::User(owner.to_owned()), "x"),
                None,
            )
            .unwrap();
        assert!(matches!(got, Reservation::Reserved), "{got:?}");
    }
    let settled = Snapshot::of(&path);
    assert_eq!(
        stores.account_ops.key_collisions().unwrap(),
        Vec::<(String, Vec<String>)>::new(),
        "no cross-table group"
    );
    assert_eq!(Snapshot::of(&path), settled, "reading wrote");
    // the accounts' own group is still the accounts' own
    let own = stores.account_ops.collisions().unwrap();
    assert_eq!(own.len(), 1, "{own:?}");
    eprintln!("a1 report: key_collisions empty; the accounts' own groups: {own:?}");
}

/// (d): an owner of kind `user` with **no** account of that spelling is still a principal of its own and still reports (the variant of `collisions.txt`
/// keeps its count: `Bob` beside the account `bob`); an organization beside a legacy pair reports too.
#[test]
fn an_owner_of_kind_user_with_no_account_of_that_spelling_still_reports() {
    let dir = scratch("v2-a1-owner-without-account");
    let text = std::fs::read_to_string(
        corpus_dir().join("../corpus-v2/variants/repository-owner-equals-an-account.sql"),
    )
    .unwrap();
    let one = version_one_file(&text, &dir);
    upgrade_probing(&one.path, 5000, NO_ROOM_QUESTION).unwrap();
    let mut stores = Stores::open_server(&one.path, Transport::SpoolAndArtifacts).unwrap();
    stores.open_accounts_observing(&mut |_| {}).unwrap();
    let found = stores.account_ops.key_collisions().unwrap();
    assert_eq!(found, collisions_of("repository-owner-equals-an-account"));
    assert_eq!(found.len(), 1);
    // an organization of the key of a legacy pair reports, with the accounts of the pair and the organization
    let (stores, path) = flagged_pair("v2-a1-org-beside-pair");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "INSERT INTO org_roles (user, org, role, org_key) VALUES ('x', 'CAROL', 'member', 'carol')",
    )
    .unwrap();
    let found = stores.account_ops.key_collisions().unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].1.contains(&"org_roles.org=CAROL".to_owned())
            && found[0].1.contains(&"accounts.user=Carol".to_owned()),
        "{found:?}"
    );
}

// ------------------------------------------------------------------------------------------- A4 (IS-158): the act asks for the rewrite's room

/// Whether the file still has the old sign-in values to rewrite: the old `sessions` table, or the marker of a rewrite that did not finish.
fn rewrite_is_due(path: &Path) -> bool {
    let c = Connection::open(path).unwrap();
    c.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('sessions', 'pending_rewrite')",
        [],
        |r| r.get::<_, i64>(0),
    )
    .unwrap()
        > 0
}

/// The room the rewrite asks of the file *as the migrations leave it* (`VACUUM`: twice the file and its log, a sixteenth more), written out again here
/// and not called from the engine.
fn rewrite_room(db: u64, log: u64) -> u64 {
    2 * (db + log) + (db + log) / 16
}

/// A scratch file made from a dump and **not** brought to any version: what the act finds on a file made by 0.11.0 (the old `sessions` table, no record).
fn file_of_the_dump(text: &str, dir: &Path) -> PathBuf {
    let path = dir.join("state.db");
    let c = Connection::open(&path).unwrap();
    c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys = OFF;")
        .unwrap();
    c.execute_batch(text).unwrap();
    c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
        .unwrap();
    path
}

fn has_table(path: &Path, name: &str) -> bool {
    Connection::open(path)
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [name],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
        > 0
}

/// **What the act asked for before A4, per file** (`name`, brought to version 1 first, bytes): measured with the code of the commit before A4 (`4733301`),
/// pinned here so that "unchanged" is a comparison with a number and not with the engine's own function.
const BEFORE_A4: [(&str, bool, u64); 40] = [
    ("0.1.0", false, 2097152),
    ("0.1.0", true, 262144),
    ("0.1.1", false, 2097152),
    ("0.1.1", true, 262144),
    ("0.2.0", false, 2097152),
    ("0.2.0", true, 262144),
    ("0.3.0", false, 2097152),
    ("0.3.0", true, 262144),
    ("0.4.0", false, 2097152),
    ("0.4.0", true, 262144),
    ("0.5.0", false, 2097152),
    ("0.5.0", true, 262144),
    ("0.6.0", false, 2097152),
    ("0.6.0", true, 262144),
    ("0.7.0", false, 2097152),
    ("0.7.0", true, 262144),
    ("0.8.0", false, 2097152),
    ("0.8.0", true, 262144),
    ("0.9.0", false, 2097152),
    ("0.9.0", true, 262144),
    ("0.10.0", false, 2097152),
    ("0.10.0", true, 262606),
    ("0.11.0", false, 2097152),
    ("0.11.0", true, 262606),
    ("0.12.0", false, 2097152),
    ("0.12.0", true, 262606),
    ("0.12.1", false, 2097152),
    ("0.12.1", true, 262606),
    ("0.12.2", false, 2097152),
    ("0.12.2", true, 262606),
    ("0.13.0", false, 2097152),
    ("0.13.0", true, 262606),
    ("0.14.0", false, 2097152),
    ("0.14.0", true, 262606),
    ("fresh-0.14.0", false, 2097152),
    ("fresh-0.14.0", true, 262144),
    ("variants/0.9.0-accounts-without-keys", false, 2170880),
    ("variants/0.9.0-accounts-without-keys", true, 262144),
    ("variants/0.14.0-collision-flagged", false, 2097152),
    ("variants/0.14.0-collision-flagged", true, 262606),
];

/// **The room of the act, over the whole corpus (A4.3, 2):** every dump, in the two forms the act can meet it: as the release made it (no record: the
/// old `sessions` table is there when the release had it) and brought to version 1 by the baseline (which leaves the marker where it dropped the table).
/// A file with no old sign-in values to rewrite asks **exactly what it asked before A4** (the migrations' own, `testing::migrations_own_need`); a file
/// that has them asks the migrations' own **plus** the rewrite's of the file as the migrations leave it.
#[test]
fn the_act_asks_for_the_rewrites_room_only_where_the_old_sign_in_values_are_and_nothing_else_moves()
{
    let (mut due, mut not_due) = (0, 0);
    let (mut with_table, mut with_marker) = (0, 0);
    assert_eq!(
        BEFORE_A4.len(),
        all_dumps().len() * 2,
        "the table covers every file, in both forms"
    );
    eprintln!("A4 needs: file | form | rewrite due | migrations' own | the act's figure");
    for name in all_dumps() {
        for (form, brought) in [("as made", false), ("at version 1", true)] {
            let dir = scratch(&format!("a4-corpus-{name}-{}", u8::from(brought)));
            let text = dump_text(name);
            let path = if brought {
                version_one_file(&text, &dir).path
            } else {
                file_of_the_dump(&text, &dir)
            };
            let is_due = rewrite_is_due(&path);
            with_table += usize::from(has_table(&path, "sessions"));
            with_marker += usize::from(has_table(&path, "pending_rewrite"));
            let own = planeter_store_sqlite::testing::migrations_own_need(&path);
            let plan = preview_probing(&path, NO_ROOM_QUESTION).unwrap();
            let before = BEFORE_A4
                .iter()
                .find(|(n, b, _)| *n == name && *b == brought)
                .unwrap_or_else(|| panic!("{name} ({form}) is not in the table"))
                .2;
            assert_eq!(
                own, before,
                "{name} ({form}): the migrations' own figure is what the act asked before"
            );
            let expected = if is_due {
                due += 1;
                before + rewrite_room(plan.db_bytes + before, plan.log_bytes)
            } else {
                not_due += 1;
                before
            };
            assert_eq!(
                plan.needed, expected,
                "{name} ({form}): due {is_due}, own {own}"
            );
            eprintln!(
                "A4 needs: {name} | {form} | {is_due} | {own} | {}",
                plan.needed
            );
        }
    }
    assert!(
        due >= 5 && not_due >= 10 && with_table >= 3 && with_marker >= 3,
        "the corpus has every kind: {due} due, {not_due} not, {with_table} with the table, {with_marker} with the marker"
    );
}

/// **The boundary is exact, on a file of the old shape and on a file with the marker (A4.3, 1):** at *needs − 1* the act is refused, `sessions` (or the
/// marker) is still there and the bytes of the file and its log are as they were; at *needs* it runs (and the old table and the marker are what the act
/// leaves: the marker, for the server's first start).
#[test]
fn the_acts_room_for_a_file_with_old_sign_in_values_has_an_exact_boundary_and_a_refusal_drops_nothing()
 {
    for (what, old_table) in [
        ("the old shape (the `sessions` table, no record)", true),
        (
            "the marker (the baseline dropped the table, the rewrite did not finish)",
            false,
        ),
    ] {
        let dir = scratch(&format!("a4-boundary-{}", u8::from(old_table)));
        let text = dump_text("0.11.0");
        let path = if old_table {
            file_of_the_dump(&text, &dir)
        } else {
            version_one_file(&text, &dir).path
        };
        let left = if old_table {
            "sessions"
        } else {
            "pending_rewrite"
        };
        assert!(has_table(&path, left), "{what}");
        let snapshot = Snapshot::of(&path);
        let plan = preview_probing(&path, NO_ROOM_QUESTION).unwrap();
        let needed = plan.needed;
        let own = planeter_store_sqlite::testing::migrations_own_need(&path);
        assert_eq!(
            needed,
            own + rewrite_room(plan.db_bytes + own, plan.log_bytes),
            "{what}: the migrations' own and the rewrite's of the file as they leave it"
        );
        assert!(needed > own, "{what}: more than the migrations' own");
        eprintln!(
            "A4 boundary ({what}): file {} B, log {} B, own {own} B, the act asks {needed} B; {} refuses / {needed} runs",
            plan.db_bytes,
            plan.log_bytes,
            needed - 1
        );
        let short = upgrade_probing(&path, 5000, &move |_| Some(needed - 1));
        match short {
            Err(OpenError::NoRoom {
                needed: n, free, ..
            }) => assert_eq!((n, free), (needed, needed - 1), "{what}"),
            other => panic!("{what}: {other:?}"),
        }
        assert_eq!(Snapshot::of(&path), snapshot, "{what}: a refusal wrote");
        assert!(has_table(&path, left), "{what}: the refusal dropped it");
        let done = upgrade_probing(&path, 5000, &move |_| Some(needed)).unwrap();
        assert!(
            matches!(done, Upgraded::Done(m) if m.to == 2),
            "{what}: {done:?}"
        );
        assert!(
            has_table(&path, "pending_rewrite"),
            "{what}: the act leaves the marker for the server's first start"
        );
        assert!(!has_table(&path, "sessions"), "{what}");
    }
}

/// **The old-shape files through the act in a tmpfs-sized room (A4.3, 2):** a dump as the release made it (no record), run by the act with room, lands
/// on the same schema as the same dump brought to version 1 and then run: the same fingerprint, the marker where the old table was, no `sessions`.
/// (The room the act now asks for changes nothing of what it does.)
#[test]
fn a_file_as_the_release_made_it_runs_through_the_act_to_the_same_schema_as_one_brought_to_version_1_first()
 {
    for name in all_dumps() {
        let text = dump_text(name);
        let old = file_of_the_dump(&text, &scratch(&format!("a4-run-old-{name}")));
        let had_table = has_table(&old, "sessions");
        let needed = preview_probing(&old, NO_ROOM_QUESTION).unwrap().needed;
        let done = upgrade_probing(&old, 5000, &move |_| Some(needed)).unwrap();
        assert!(
            matches!(done, Upgraded::Done(m) if m.to == 2),
            "{name}: {done:?}"
        );
        let via_one = version_one_file(&text, &scratch(&format!("a4-run-one-{name}"))).path;
        let done = upgrade_probing(&via_one, 5000, NO_ROOM_QUESTION).unwrap();
        assert!(
            matches!(done, Upgraded::Done(m) if m.to == 2),
            "{name}: {done:?}"
        );
        assert_eq!(
            fingerprint(&Connection::open(&old).unwrap()),
            fingerprint(&Connection::open(&via_one).unwrap()),
            "{name}: the two ways land on one schema"
        );
        assert_eq!(
            has_table(&old, "pending_rewrite"),
            had_table,
            "{name}: the marker is where the old table was"
        );
        assert!(!has_table(&old, "sessions"), "{name}");
    }
}
