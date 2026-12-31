//! **The corpus, in Rust** (RFC 016 Amendment 2 §5; package C): the eighteen text dumps of the databases the published releases made (0.1.0 to 0.14.0
//! and a fresh 0.14.0), and the two hand-made variants, each loaded into a file and opened by the code of this crate.
//!
//! **A file adopted from any of them has the fingerprint of a fresh file, its rows unchanged but for the steps' work, and a second open changes nothing:
//! not the fingerprint, the rows, the file's bytes, or the log (M-7).** The same holds after an operator-style partial open. The Rust fingerprint of
//! `support/` is held to the goldens the Python tool wrote (the first test): that is what makes "equal" mean the same in both.

mod support;

use planeter_store_sqlite::{Part, RewriteEvent, Stores, Transport};
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use support::*;

/// What a **server** does, in the order it does it: the records and the file's schema, then the accounts and the rewrite when it is due.
fn server_open(db: &std::path::Path) -> (Stores, Vec<RewriteEvent>) {
    let mut events = Vec::new();
    let mut stores = Stores::open_server(db, Transport::SpoolAndArtifacts).unwrap();
    stores
        .open_accounts_observing(&mut |e| events.push(e))
        .unwrap();
    (stores, events)
}

#[allow(dead_code)]
fn fresh_fingerprint() -> String {
    golden_of(FRESH)
}

// ------------------------------------------------------------------------------------------------------------- the Rust fingerprint

#[test]
fn the_rust_fingerprint_reproduces_every_golden_of_the_corpus_byte_for_byte() {
    let all = goldens();
    assert_eq!(all.len(), 20, "eighteen dumps and two variants");
    for (hash, dump, _) in &all {
        let golden = golden_of(dump);
        assert_eq!(
            hex(&Sha256::digest(golden.as_bytes())),
            *hash,
            "GOLDENS.txt says the sha256 of the golden of {dump}"
        );
        let mine = fingerprint_of_dump(&dump_text(dump));
        assert_eq!(
            mine, golden,
            "the Rust fingerprint of {dump} is not the golden's"
        );
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn the_fresh_golden_has_the_three_autoincrement_tables() {
    let f = fresh_fingerprint();
    for table in ["account_events", "comment_moderation", "decision_history"] {
        let at = f.find(&format!("    \"{table}\": {{")).unwrap();
        assert!(f[at..].contains("\"autoincrement\": 1"), "{table}");
    }
    assert_eq!(f.matches("\"autoincrement\": 1").count(), 3);
}

// ----------------------------------------------------------------------------------------------------------------- every file adopted

/// Bring every dump up **through the act** (`planeter operator database upgrade --yes`, the production registry: migrations 1 and 2), then start the
/// server on it: the file lands on the golden of version 2, its rows change only by the steps' work, and **a second open writes nothing** (M-7):
/// neither the file nor the log, and says nothing. The open of a file with tables, before the act, is refused and writes nothing.
#[test]
fn every_dump_is_adopted_to_the_fresh_schema_and_a_second_open_writes_nothing() {
    for name in all_dumps() {
        let dir = scratch(&format!("adopt-{}", name.replace('/', "-")));
        let db = file_from_dump(name, &dir);
        let obs = Observer::new(&db);
        let before_rows = rows_in(&obs.conn);
        let had_tables = !before_rows.is_empty();
        let before = obs.measure();

        if had_tables {
            assert!(
                matches!(
                    Stores::open_server(&db, Transport::SpoolAndArtifacts),
                    Err(planeter_store_sqlite::OpenError::NeedsUpgrade { .. })
                ),
                "{name}: a file with tables is refused by the open until the act has been run"
            );
            assert_eq!(
                obs.measure(),
                before,
                "{name}: the refusal wrote to the file or the log"
            );
        }
        planeter_store_sqlite::upgrade(&db).unwrap();
        // (the control of the measure: the act does write, and the measure sees it)
        assert_ne!(
            obs.measure(),
            before,
            "{name}: the act on a dump changes the file or its log"
        );
        let (first, events) = server_open(&db);
        assert_fresh(
            &fingerprint(&obs.conn),
            &format!("{name}: after the act and one start"),
        );
        let after_rows = rows_in(&obs.conn);
        assert_eq!(
            rows_beyond_the_steps(&before_rows, &after_rows),
            Vec::<String>::new(),
            "{name}: the rows change only by the steps' work"
        );
        // the start after the act has nothing pending
        assert!(first.migrated.is_none(), "{name}: the act did it");
        // the rewrite is announced exactly when the file had the old table (empty or not) and says so once
        let had_sessions = before_rows.contains_key("sessions");
        assert_eq!(
            events.len(),
            if had_sessions { 2 } else { 0 },
            "{name}: {events:?}"
        );
        assert!(after_rows.contains_key("schema_migrations"), "{name}");
        assert_eq!(
            after_rows["schema_migrations"].1.len(),
            2,
            "{name}: two rows, migrations 1 and 2"
        );
        assert!(
            !after_rows.contains_key("pending_rewrite"),
            "{name}: the marker is cleared by the server's rewrite"
        );
        drop(first);

        // the second open: nothing is written, nothing is said
        let rows_1 = rows_in(&obs.conn);
        let measure_1 = obs.measure();
        let (second, again) = server_open(&db);
        assert!(
            again.is_empty(),
            "{name}: nothing to rewrite, nothing said: {again:?}"
        );
        assert!(second.migrated.is_none(), "{name}: nothing was pending");
        let measure_2 = obs.measure();
        assert_eq!(
            measure_2, measure_1,
            "{name}: a second open wrote to the file or to the log"
        );
        eprintln!(
            "adopt {name}: fingerprint equal (golden of version 2); rows by the steps only; second open wrote {} B",
            measure_2.written_since(&measure_1)
        );
        assert_eq!(measure_2.written_since(&measure_1), 0, "{name}");
        assert_fresh(
            &fingerprint(&obs.conn),
            &format!("{name}: after the second open"),
        );
        assert_eq!(rows_in(&obs.conn), rows_1, "{name}: the rows are the rows");
        drop(second);
    }
}

/// **The same after an operator-style partial open** (`Part::AccountOps` only, as `planeter operator account` opens): one open of any kind lands the file
/// on the fresh schema. The one thing it leaves is **the rewrite's marker** (`pending_rewrite`) on a file that had the old `sessions` table: the server's
/// next start finishes that, and **is then fresh**, exactly.
#[test]
fn an_operator_style_open_lands_the_file_on_fresh_and_leaves_only_the_rewrites_marker() {
    for name in all_dumps() {
        let dir = scratch(&format!("partial-{}", name.replace('/', "-")));
        let db = file_from_dump(name, &dir);
        let obs = Observer::new(&db);
        let had_sessions = rows_in(&obs.conn).contains_key("sessions");

        planeter_store_sqlite::upgrade(&db).unwrap();
        let ops = Stores::open_parts(&db, &[Part::AccountOps]).unwrap();
        let marker = rows_in(&obs.conn).contains_key("pending_rewrite");
        assert_eq!(
            marker, had_sessions,
            "{name}: the marker stands exactly when the old table was there"
        );
        let mut fp = fingerprint(&obs.conn);
        if marker {
            assert!(fp.contains("\"pending_rewrite\""));
            // The fresh fingerprint plus the marker's table, and nothing else.
            fp = without_table(&fp, "pending_rewrite");
        }
        assert_fresh(
            &fp,
            &format!("{name}: one partial open lands on the fresh fingerprint"),
        );
        drop(ops);

        // A second partial open of any kind writes nothing; the server's next start finishes the rewrite and is exactly fresh.
        let before = obs.measure();
        drop(
            Stores::open_parts(
                &db,
                &[Part::AccountOps, Part::Credentials, Part::AccountEvents],
            )
            .unwrap(),
        );
        drop(Stores::open_core(&db).unwrap());
        assert_eq!(
            obs.measure(),
            before,
            "{name}: a second operator-style open wrote"
        );
        eprintln!("partial {name}: marker {marker}; second partial open wrote 0 B");
        let (server, events) = server_open(&db);
        assert_eq!(
            events.len(),
            if had_sessions { 2 } else { 0 },
            "{name}: {events:?}"
        );
        assert_fresh(
            &fingerprint(&obs.conn),
            &format!("{name}: the server's next start"),
        );
        drop(server);
    }
}

/// A fresh file and an adopted one are made by the same code: `open` on an empty path and on each dump give equal fingerprints.
#[test]
fn a_fresh_file_and_an_adopted_one_are_made_by_the_same_path() {
    let dir = scratch("fresh-path");
    let fresh = dir.join("fresh.db");
    let stores = Stores::open(&fresh).unwrap();
    assert!(
        stores.migrated.is_none(),
        "a fresh file is made, not brought up to date"
    );
    drop(stores);
    let c = Connection::open(&fresh).unwrap();
    assert_fresh(&fingerprint(&c), "a fresh file");
    let row: (i64, String, String) = c
        .query_row(
            "SELECT version, name, applied_by FROM schema_migrations WHERE version = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!((row.0, row.1.as_str()), (1, "baseline"));
    assert_eq!(row.2, env!("CARGO_PKG_VERSION"));
    let two: (i64, String) = c
        .query_row(
            "SELECT version, name FROM schema_migrations WHERE version = 2",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(two, (2, "handle_keys_and_account_log".to_owned()));
    // In memory too.
    let mem = Stores::open_in_memory().unwrap();
    assert!(mem.migrated.is_none());
    assert_fresh(&fingerprint(&mem.connection()), "an in-memory file");
}

/// M-7 on the file the released 0.14.0 left: an open of a current file writes **0 bytes** to the file and to its log, for every way of opening.
#[test]
fn an_open_of_a_current_file_writes_nothing_by_any_opener() {
    let dir = scratch("m7");
    let db = file_from_dump("0.14.0", &dir);
    planeter_store_sqlite::upgrade(&db).unwrap();
    drop(server_open(&db)); // the file is current now
    let obs = Observer::new(&db);
    let before = obs.measure();
    for round in 0..3 {
        drop(Stores::open(&db).unwrap());
        drop(Stores::open_core(&db).unwrap());
        drop(Stores::open_parts(&db, &[Part::AccountOps, Part::AccountEvents]).unwrap());
        drop(
            Stores::open_parts(
                &db,
                &[Part::AccountOps, Part::Credentials, Part::AccountEvents],
            )
            .unwrap(),
        );
        drop(server_open(&db));
        assert_eq!(
            obs.measure(),
            before,
            "round {round}: the file or the log was written"
        );
    }
}

// --------------------------------------------------------------------------------------------------------- what the steps did to the rows

/// **The one table more** (Amendment 2 §1): `schema_migrations` is exactly `version INTEGER PRIMARY KEY, name TEXT NOT NULL, applied_at INTEGER NOT NULL,
/// applied_by TEXT NOT NULL`, with no index and nothing else, and it holds **two rows** on a fresh file, `(1, "baseline", now, <this program's
/// version>)` and `(2, "handle_keys_and_account_log", …)`. No other object differs from the golden of version 2 (`assert_fresh`).
#[test]
fn the_record_is_the_one_table_more() {
    let dir = scratch("record");
    let db = dir.join("state.db");
    drop(Stores::open(&db).unwrap());
    let c = Connection::open(&db).unwrap();
    let fp = fingerprint(&c);
    assert_eq!(table_entry(&fp, "schema_migrations"), RECORD_ENTRY);
    assert!(!fp.contains("autoindex(schema_migrations"));
    let (n, version, name, at, by): (i64, i64, String, i64, String) = c
        .query_row(
            "SELECT COUNT(*), MAX(version), MAX(name), MAX(applied_at), MAX(applied_by) FROM schema_migrations",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap();
    assert_eq!(
        (n, version, name.as_str()),
        (2, 2, "handle_keys_and_account_log")
    );
    assert!(at > 1_700_000_000, "seconds since the epoch: {at}");
    assert_eq!(by, env!("CARGO_PKG_VERSION"));
    assert_eq!(
        c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0,
        "`PRAGMA user_version` is not used"
    );
}

const RECORD_ENTRY: &str = r#"    "schema_migrations": {
      "autoincrement": 0,
      "checks": [],
      "columns": [
        {
          "default": null,
          "hidden": 0,
          "name": "applied_at",
          "notnull": 1,
          "pk": 0,
          "type": "INTEGER"
        },
        {
          "default": null,
          "hidden": 0,
          "name": "applied_by",
          "notnull": 1,
          "pk": 0,
          "type": "TEXT"
        },
        {
          "default": null,
          "hidden": 0,
          "name": "name",
          "notnull": 1,
          "pk": 0,
          "type": "TEXT"
        },
        {
          "default": null,
          "hidden": 0,
          "name": "version",
          "notnull": 0,
          "pk": 1,
          "type": "INTEGER"
        }
      ],
      "foreign_keys": [],
      "strict": 0,
      "without_rowid": 0
    }"#;

/// The data steps on rows that have none of what they give (the hand-made 0.9.0 variant: no key, no id, no name): every account gets its handle's
/// key, **`Bob` and `bob` are flagged and kept** (nobody is renamed), every token gets an id and a name, the unique indexes stand.
#[test]
fn the_data_steps_give_keys_flags_ids_and_names_to_rows_that_had_none() {
    let dir = scratch("variant-keyless");
    let db = file_from_dump(VARIANT_KEYLESS, &dir);
    planeter_store_sqlite::upgrade(&db).unwrap();
    let (stores, _) = server_open(&db);
    // (what the steps did is in the rows below; the state read at the start is the pair)
    assert_eq!(stores.accounts_migration.colliding_accounts, 2);
    let c = Connection::open(&db).unwrap();
    let rows: Vec<(String, String, i64)> = c
        .prepare("SELECT user, handle_key, handle_collides FROM accounts ORDER BY user")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let want = [
        ("Alice", "alice", 0),
        ("Bob", "bob", 1),
        ("Zed", "zed", 0),
        ("bob", "bob", 1),
    ];
    assert_eq!(
        rows.iter()
            .map(|(a, b, c)| (a.as_str(), b.as_str(), *c))
            .collect::<Vec<_>>(),
        want
    );
    let tokens: Vec<(String, String)> = c
        .prepare("SELECT id, name FROM tokens")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(tokens.len(), 2);
    for (id, name) in &tokens {
        assert!(!id.is_empty());
        assert_eq!(name, "(created before 0.10.0)");
    }
    assert_ne!(tokens[0].0, tokens[1].0, "two tokens, two ids");
    // The unique indexes hold the rules in the file: a third `bob` that is not flagged is refused by the index only if it does not collide; the
    // colliding pair is left out of it.
    let idx: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE name IN ('accounts_handle_key', 'tokens_id')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(idx, 2);
}

/// The state the baseline must **leave alone** (the hand-made 0.14.0 variant: a colliding pair already flagged by 0.14.0's own steps): no row changes,
/// the pair is counted (the state, read at every open), and a second open changes nothing.
#[test]
fn a_flagged_pair_is_left_alone_and_counted() {
    let dir = scratch("variant-flagged");
    let db = file_from_dump(VARIANT_FLAGGED, &dir);
    let obs = Observer::new(&db);
    let before = rows_in(&obs.conn);
    planeter_store_sqlite::upgrade(&db).unwrap();
    let (stores, _) = server_open(&db);
    assert_eq!(
        stores.accounts_migration.colliding_accounts, 2,
        "the state is read"
    );
    assert_eq!(stores.accounts_migration.handles_keyed, 0);
    assert_eq!(stores.accounts_migration.tokens_identified, 0);
    let after = rows_in(&obs.conn);
    for (table, (_, rows)) in &before {
        // (the three tables of migration 2 gain a column: their old columns are compared in the proofs of migration 2)
        if ["org_roles", "teams", "repositories", "schema_migrations"].contains(&table.as_str()) {
            continue;
        }
        assert_eq!(&after[table].1, rows, "{table}: no row changed");
    }
    drop(stores);
    let m1 = obs.measure();
    let (again, _) = server_open(&db);
    assert_eq!(
        again.accounts_migration.colliding_accounts, 2,
        "the state is still read"
    );
    assert_eq!(obs.measure(), m1);
}

/// **The hand-made refusal case:** keyless account rows beside the index `accounts_handle_key` (a file no release can make). The key fill gives both
/// rows of a pair the same key while both still say "not colliding", and the partial unique index refuses it: the migration is **refused whole**,
/// the file is as it was (the version stays 0, no table is made), and the refusal is the program's own (not a raw database error).
#[test]
fn keyless_rows_beside_the_index_are_refused_whole_and_the_file_is_unchanged() {
    use planeter_store_sqlite::OpenError;
    let dir = scratch("refusal-keyless");
    let db = dir.join("state.db");
    load_dump(&dump_text("0.14.0"), &db);
    {
        let c = Connection::open(&db).unwrap();
        c.execute_batch(
            "INSERT INTO accounts (user, display_name, email, password_hash, created_at, handle_key) VALUES ('Carol', 'Carol', NULL, NULL, 1, NULL);\
             INSERT INTO accounts (user, display_name, email, password_hash, created_at, handle_key) VALUES ('carol', 'carol again', NULL, NULL, 2, NULL);",
        )
        .unwrap();
    }
    let obs = Observer::new(&db);
    let (rows, fp, bytes) = (rows_in(&obs.conn), fingerprint(&obs.conn), obs.measure());
    let e = match planeter_store_sqlite::upgrade(&db) {
        Err(e) => e,
        Ok(_) => panic!("the file was brought up"),
    };
    match &e {
        OpenError::MigrationFailed { version, name, .. } => {
            assert_eq!((*version, *name), (1, "baseline"))
        }
        other => panic!("{other:?}"),
    }
    let said = e.to_string();
    assert!(
        !said.contains("UNIQUE") && !said.contains("handle_key"),
        "the program's words, not the database's: {said}"
    );
    assert!(said.contains("Nothing was changed"), "{said}");
    assert_eq!(rows_in(&obs.conn), rows);
    assert_eq!(fingerprint(&obs.conn), fp);
    assert_eq!(
        obs.measure(),
        bytes,
        "the file and the log are as they were"
    );
    assert!(!rows.contains_key("schema_migrations"));
}
