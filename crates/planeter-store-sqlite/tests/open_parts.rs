//! **The file is as it was in every configuration** (RFC 016 D1, the fix): a caller of [`Stores`] makes the tables it made before `Stores`
//! existed, and no others. `Stores::open` and `open_in_memory` make them all (tests); the server makes what its configuration needs
//! (`open_server`, then `open_accounts_observing`); an operator command names the parts it uses (`open_parts`, or `open_core` and `add`).
//! A store that was not opened fails at once on any call and cannot reach the real file.
//!
//! (The comparison against the released binary and the build of `fed27d3`, per configuration, is `d-fix-configurations.py` of the review
//! request: these tests keep the shape of it from being lost.)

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
fn the_core_is_the_database_and_nothing_else() {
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
    assert_eq!(core, plain, "the core makes what `SqliteDb::open` makes");
    assert!(has(&core, "repositories") && !has(&core, "changes") && !has(&core, "accounts"));
}

#[test]
fn a_server_makes_the_records_its_transport_needs_and_the_accounts_where_it_always_did() {
    let mut observed = |_event| {};
    let off = Stores::open_server(file("off"), Transport::Off).unwrap();
    let spool = Stores::open_server(file("spool"), Transport::Spool).unwrap();
    let full = Stores::open_server(file("full"), Transport::SpoolAndArtifacts).unwrap();
    let (off_t, spool_t, full_t) = (tables(&off), tables(&spool), tables(&full));

    // No spool: the lease, key, change and stage records (and the repositories); no revision counters, no recoveries, reviews or deliveries.
    for name in ["repositories", "changes", "repo_key_events"] {
        assert!(has(&off_t, name), "{name}");
    }
    for name in ["repo_revisions", "recoveries", "comments", "deliveries"] {
        assert!(!has(&off_t, name), "no spool: no {name}");
    }
    // A spool and no artifact store: the revision counters, and nothing of the proposals'.
    assert!(has(&spool_t, "repo_revisions"));
    for name in ["recoveries", "comments", "deliveries"] {
        assert!(!has(&spool_t, name), "a spool alone: no {name}");
    }
    // Both: the proposals' records too.
    for name in ["repo_revisions", "recoveries", "comments", "deliveries"] {
        assert!(has(&full_t, name), "{name}");
    }
    // **None of the three has an account table yet**: the server opens them after the start-up sweep of the creations.
    for t in [&off_t, &spool_t, &full_t] {
        assert!(!has(t, "accounts") && !has(t, "tokens") && !has(t, "login_sessions"));
    }

    let mut off = off;
    off.open_accounts_observing(&mut observed).unwrap();
    let t = tables(&off);
    assert!(has(&t, "accounts") && has(&t, "tokens") && has(&t, "login_sessions"));
    assert!(
        !has(&t, "repo_revisions"),
        "the accounts' step adds no transport record"
    );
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
fn an_operator_command_makes_only_the_tables_of_the_stores_it_names() {
    // `account …`: the account operations and the events; `token …`: and the credentials. Neither makes a record of a repository's changes.
    let account = tables(
        &Stores::open_parts(file("account"), &[Part::AccountOps, Part::AccountEvents]).unwrap(),
    );
    let token = tables(
        &Stores::open_parts(
            file("token"),
            &[Part::AccountOps, Part::Credentials, Part::AccountEvents],
        )
        .unwrap(),
    );
    for t in [&account, &token] {
        assert!(has(t, "accounts") && has(t, "account_events"));
        for name in ["changes", "repo_revisions", "deliveries", "repo_key_events"] {
            assert!(!has(t, name), "an account or token command makes no {name}");
        }
    }

    // `key add`: each store at its place; a command that stops before it has made none of them.
    let mut key = Stores::open_core(file("key")).unwrap();
    let core = tables(&key);
    assert!(!has(&core, "changes") && !has(&core, "accounts"));
    key.add(Part::Changes).unwrap();
    key.add(Part::Deliveries).unwrap();
    key.add(Part::Leases).unwrap();
    let before_keys = tables(&key);
    assert!(has(&before_keys, "changes") && has(&before_keys, "deliveries"));
    assert!(!has(&before_keys, "repo_key_events") && !has(&before_keys, "repo_revisions"));
    key.add(Part::KeyRecords).unwrap();
    key.add(Part::Revisions).unwrap();
    let after = tables(&key);
    assert!(has(&after, "repo_key_events") && has(&after, "repo_revisions"));
    assert!(!has(&after, "accounts") && !has(&after, "recoveries"));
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
    // ... and none of the calls made a table in the real file.
    assert_eq!(
        tables(&core),
        tables(&Stores::open_core(file("again")).unwrap())
    );
}
