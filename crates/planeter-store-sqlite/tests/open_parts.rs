//! **One open** (RFC 016 Amendment 2, §3): every way of opening the database file brings it to the schema version this program knows, so **every
//! caller of [`Stores`] gets the same tables whichever stores it names**; a [`Part`] names only which stores are *built*. A store that was not built
//! fails at once on any call and cannot reach the real file. (Before 0.15.0 each caller made only the tables of the stores it used: these tests held
//! that; the one open replaced it, and the three tests that held it say the new thing.)
//!
//! (The schema every one of them lands on is held against the corpus by `corpus.rs`.)

use std::collections::BTreeSet;
use std::path::PathBuf;

use planeter_store::RepoId;
use planeter_store_sqlite::{Part, SqliteDb, Stores, Transport};

fn file(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("open-parts-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("state.db")
}

fn tables(stores: &Stores) -> BTreeSet<String> {
    let conn = stores.connection();
    conn.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn has(set: &BTreeSet<String>, name: &str) -> bool {
    set.contains(name)
}

#[test]
fn the_core_has_the_whole_schema_and_builds_no_store_but_the_repositories() {
    let core = tables(&Stores::open_core(file("core")).unwrap());
    let db = SqliteDb::open(file("db")).unwrap();
    let conn = db.lock().unwrap();
    let plain: BTreeSet<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(core, plain, "the core is what `SqliteDb::open` makes");
    for name in ["repositories", "changes", "accounts", "schema_migrations"] {
        assert!(has(&core, name), "the one open makes {name}");
    }
}

#[test]
fn a_server_gets_the_whole_schema_whatever_its_transport_and_builds_the_stores_its_transport_needs()
{
    let mut observed = |_event| {};
    let off = Stores::open_server(file("off"), Transport::Off).unwrap();
    let spool = Stores::open_server(file("spool"), Transport::Spool).unwrap();
    let full = Stores::open_server(file("full"), Transport::SpoolAndArtifacts).unwrap();
    let (off_t, spool_t, full_t) = (tables(&off), tables(&spool), tables(&full));
    assert_eq!(off_t, spool_t, "the transport changes no table");
    assert_eq!(spool_t, full_t, "the transport changes no table");
    for name in [
        "repo_revisions",
        "recoveries",
        "comments",
        "deliveries",
        "accounts",
        "tokens",
        "login_sessions",
    ] {
        assert!(has(&full_t, name), "{name}");
    }

    // The transport decides which stores are built: no spool, no revision counters; a spool, no proposals' stores.
    let repo = RepoId::new("r1");
    assert!(
        off.revisions.bump(&repo).is_err(),
        "no spool: no revision store"
    );
    assert!(
        spool.revisions.bump(&repo).is_ok(),
        "a spool: the revision store"
    );
    assert!(
        spool.deliveries.in_flight(&repo).is_err(),
        "a spool alone: no delivery store"
    );
    assert!(
        full.deliveries.in_flight(&repo).is_ok(),
        "both: the delivery store"
    );

    let mut off = off;
    off.open_accounts_observing(&mut observed).unwrap();
    assert_eq!(tables(&off), full_t, "the account stores make no table");
}

#[test]
fn the_server_with_everything_and_open_make_the_same_tables() {
    let mut observed = |_event| {};
    let mut server = Stores::open_server(file("srv"), Transport::SpoolAndArtifacts).unwrap();
    server.open_accounts_observing(&mut observed).unwrap();
    let all = Stores::open(file("all")).unwrap();
    let mem = Stores::open_in_memory().unwrap();
    assert_eq!(tables(&server), tables(&all));
    assert_eq!(tables(&all), tables(&mem));
}

#[test]
fn an_operator_command_gets_the_whole_schema_and_builds_only_the_stores_it_names() {
    // `account …`: the account operations and the events; `token …`: and the credentials. Neither builds a store of a repository's changes, and
    // **both leave the same file as the server's open**.
    let all = tables(&Stores::open(file("everything")).unwrap());
    let account =
        Stores::open_parts(file("account"), &[Part::AccountOps, Part::AccountEvents]).unwrap();
    let token = Stores::open_parts(
        file("token"),
        &[Part::AccountOps, Part::Credentials, Part::AccountEvents],
    )
    .unwrap();
    assert_eq!(tables(&account), all);
    assert_eq!(tables(&token), all);
    let repo = RepoId::new("r1");
    assert!(
        account.changes.repo_flags(&repo).is_err(),
        "no change store was built"
    );
    assert!(
        account.account_ops.all_handles().is_ok(),
        "the account operations were"
    );

    // `key add`: each store built at its place; the file is whole from the first.
    let mut key = Stores::open_core(file("key")).unwrap();
    assert_eq!(tables(&key), all);
    assert!(key.changes.repo_flags(&repo).is_err());
    key.add(Part::Changes).unwrap();
    key.add(Part::Deliveries).unwrap();
    key.add(Part::Leases).unwrap();
    assert!(key.changes.repo_flags(&repo).is_ok() && key.deliveries.in_flight(&repo).is_ok());
    assert!(key.key_events.has_any(&repo).is_err() && key.revisions.bump(&repo).is_err());
    key.add(Part::KeyRecords).unwrap();
    key.add(Part::Revisions).unwrap();
    assert!(key.key_events.has_any(&repo).is_ok() && key.revisions.bump(&repo).is_ok());
    assert_eq!(tables(&key), all, "building stores makes no table");
}

#[test]
fn a_store_that_was_not_opened_fails_at_once_and_never_reaches_the_file() {
    let path = file("unopened");
    let core = Stores::open_core(&path).unwrap();
    let repo = RepoId::new("r1");
    assert!(core.changes.repo_flags(&repo).is_err(), "changes");
    assert!(core.deliveries.in_flight(&repo).is_err(), "deliveries");
    assert!(core.revisions.bump(&repo).is_err(), "revisions");
    assert!(core.key_events.has_any(&repo).is_err(), "key records");
    assert!(core.stages.all().is_err(), "stages");
    assert!(core.reviews.current_decisions("c1").is_err(), "reviews");
    assert!(
        core.account_ops.all_handles().is_err(),
        "account operations"
    );
    assert!(
        core.accounts
            .get(&planeter_store::UserId::new("alice"))
            .is_err(),
        "accounts"
    );
    // ... and none of the calls changed the real file's tables.
    assert_eq!(
        tables(&core),
        tables(&Stores::open_core(file("again")).unwrap())
    );
}
