//! **A `VACUUM` keeps the order of a tie** (RFC 016 Amendment 3, S-3 withdrawn; package F3). It asserts what the code does today; it changes nothing.
//!
//! Three queries break a tie of one second by `rowid`, and `VACUUM` is allowed to renumber the `rowid` of a table that has no `INTEGER PRIMARY KEY`
//! (`login_sessions` and `tokens` have a text one): the person's sessions newest first (`SessionStore::list`), their tokens newest first
//! (`CredentialStore::list_tokens`), and the eviction of the **oldest** live sessions when an account is at its bound (`open_session`).
//! Each is run on a file made by the real schema (`SqliteDb::open`), with rows of the same second inserted out of time order and a third of them
//! deleted, **before and after a `VACUUM`**; the answer is compared with a model written here from the contract (newest first; a tie by the greater
//! row, the one inserted later; eviction: oldest first, a tie by the smaller row), and the two answers with each other.
//!
//! **Where else this order is asserted:** the traits say it (`SessionStore::list` in `planeter-auth/src/session.rs`, `CredentialStore::list_tokens`
//! in `credential.rs`), the shared suite asserts it for events only (`the_account_listings_come_in_their_documented_order`, with its tie by the
//! greater event id) and for sessions and tokens at **distinct** seconds, so **no test asserted a tie of sessions or tokens before this file**.
//! There is no in-memory implementation of the session or the token store (the only engine is SQLite; its in-memory *database* is what the shared
//! suite runs on), so there is no second order to compare with.

use std::path::PathBuf;

use planeter_auth::{
    CredentialStore as _, SESSIONS_PER_ACCOUNT_MAX, SessionStore as _, Sha256TokenHasher,
    TokenHasher as _, TokenRecord,
};
use planeter_core::{RepoScope, Scope, ScopeAccess};
use planeter_store::UserId;
use planeter_store_sqlite::{SqliteCredentialStore, SqliteDb, SqliteSessionStore};

const FAR: u64 = 4_000_000_000;

fn file(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("vacuum-order-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("state.db")
}

/// The seconds the rows are given, in the order they are inserted: four seconds, cycled, so that equal seconds are never neighbours.
fn second_of(i: usize) -> u64 {
    1_000 + [2u64, 0, 3, 1, 2, 0, 0, 3][i % 8]
}

fn vacuum(db: &SqliteDb) {
    db.lock().unwrap().execute_batch("VACUUM").unwrap();
}

/// `rowid`s of a table, in the order of the column given: a record of what the file did (the test does not require them to change).
fn rowids(db: &SqliteDb, table: &str, key: &str) -> Vec<(String, i64)> {
    let conn = db.lock().unwrap();
    let mut stmt = conn
        .prepare(&format!("SELECT {key}, rowid FROM {table} ORDER BY rowid"))
        .unwrap();
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn a_vacuum_keeps_the_order_of_sessions_and_tokens_made_in_one_second() {
    let path = file("lists");
    let db = SqliteDb::open(&path).unwrap();
    let sessions = SqliteSessionStore::new(db.clone()).unwrap();
    let creds = SqliteCredentialStore::new(db.clone()).unwrap();
    let alice = UserId::new("alice");

    // ---- sessions: 36 of them in four seconds, inserted out of time order
    let mut made = Vec::new(); // (insertion number, handle, second, the session's id for the delete)
    for i in 0..36 {
        let s = sessions
            .create_unchecked(alice.clone(), second_of(i), FAR)
            .unwrap();
        made.push((i, s.handle.clone(), second_of(i), s.id));
    }
    // a third of them are ended: the holes that a VACUUM closes
    for (i, _, _, id) in &made {
        if i % 3 == 1 {
            sessions.delete(id).unwrap();
        }
    }
    let live: Vec<_> = made.iter().filter(|(i, ..)| i % 3 != 1).collect();
    // the model: newest first, a tie by the greater insertion number (the one inserted later)
    let mut model: Vec<_> = live
        .iter()
        .map(|(i, h, t, _)| (*t, *i, h.clone()))
        .collect();
    model.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    let want: Vec<String> = model.iter().map(|m| m.2.clone()).collect();
    let listed = |now: u64| -> Vec<String> {
        sessions
            .list(&alice, now)
            .unwrap()
            .into_iter()
            .map(|s| s.handle)
            .collect()
    };
    let before = listed(2_000);
    assert_eq!(before.len(), 24);
    assert_eq!(
        before, want,
        "the order of ties before the VACUUM is the contract's"
    );
    let version: String = db
        .lock()
        .unwrap()
        .query_row("SELECT sqlite_version()", [], |r| r.get(0))
        .unwrap();
    eprintln!("SQLite {version}");
    let ids_before = rowids(&db, "login_sessions", "handle");
    vacuum(&db);
    let ids_after = rowids(&db, "login_sessions", "handle");
    eprintln!(
        "login_sessions rowids before the VACUUM: {ids_before:?}\nlogin_sessions rowids after the VACUUM:  {ids_after:?}"
    );
    assert_eq!(
        listed(2_000),
        before,
        "a VACUUM changed the order of sessions"
    );
    assert_eq!(
        ids_after.iter().map(|r| &r.0).collect::<Vec<_>>(),
        ids_before.iter().map(|r| &r.0).collect::<Vec<_>>(),
        "a VACUUM changed the order in which the rows are kept"
    );

    // ---- tokens: 36 of them in four seconds (and three that were made before the time was recorded: the oldest)
    let mut tokens = Vec::new(); // (insertion number, id, created_at as the list reads it)
    for i in 0..39 {
        let created = if i >= 36 { None } else { Some(second_of(i)) };
        let id = format!("{i:016x}");
        creds
            .add_token(TokenRecord {
                hash: Sha256TokenHasher.hash(&format!("order-{i}")),
                user: alice.clone(),
                scope: Scope {
                    access: ScopeAccess::Write,
                    repos: RepoScope::All,
                    expires_at: None,
                },
                id: id.clone(),
                name: format!("t{i}"),
                created_at: created,
                last_used_at: None,
            })
            .unwrap();
        tokens.push((i, id, created.unwrap_or(0)));
    }
    for (i, id, _) in &tokens {
        if i % 3 == 1 {
            db.lock()
                .unwrap()
                .execute("DELETE FROM tokens WHERE id = ?1", [id])
                .unwrap();
        }
    }
    let mut model: Vec<_> = tokens
        .iter()
        .filter(|(i, ..)| i % 3 != 1)
        .map(|(i, id, t)| (*t, *i, id.clone()))
        .collect();
    model.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    let want: Vec<String> = model.iter().map(|m| m.2.clone()).collect();
    let listed = || -> Vec<String> {
        creds
            .list_tokens(&alice)
            .unwrap()
            .into_iter()
            .map(|t| t.id)
            .collect()
    };
    let before = listed();
    assert_eq!(before.len(), 26);
    assert_eq!(
        before, want,
        "the order of ties before the VACUUM is the contract's"
    );
    assert!(
        creds
            .list_tokens(&alice)
            .unwrap()
            .last()
            .is_some_and(|t| t.created_at.is_none()),
        "a token with no creation time is the oldest"
    );
    let ids_before = rowids(&db, "tokens", "id");
    vacuum(&db);
    let ids_after = rowids(&db, "tokens", "id");
    eprintln!(
        "tokens rowids before the VACUUM: {ids_before:?}\ntokens rowids after the VACUUM:  {ids_after:?}"
    );
    assert_eq!(listed(), before, "a VACUUM changed the order of tokens");
    assert_eq!(
        ids_after.iter().map(|r| &r.0).collect::<Vec<_>>(),
        ids_before.iter().map(|r| &r.0).collect::<Vec<_>>(),
        "a VACUUM changed the order in which the rows are kept"
    );
}

#[test]
fn a_vacuum_does_not_change_which_session_is_ended_to_make_room() {
    // An account at its bound: the oldest live session is the one that ends when a new one is made, a tie by the smaller row (the one inserted
    // earlier). The ties here are all in the OLDEST second, so the choice between them is the `rowid`'s alone.
    let most = SESSIONS_PER_ACCOUNT_MAX;
    let mut survivors = Vec::new();
    for round in ["without a VACUUM", "with a VACUUM"] {
        let path = file(if round.starts_with("with a") {
            "evict-vacuum"
        } else {
            "evict-plain"
        });
        let db = SqliteDb::open(&path).unwrap();
        let sessions = SqliteSessionStore::new(db.clone()).unwrap();
        let bob = UserId::new("bob");
        let mut made = Vec::new(); // (insertion number, handle, second, id)
        let mut put = |n: usize, second: u64| {
            let s = sessions.create_unchecked(bob.clone(), second, FAR).unwrap();
            made.push((n, s.handle.clone(), second, s.id));
        };
        // `most` sessions, the first ten of them (and the tenth of the rest, interleaved) in the oldest second; the rest in later ones
        for n in 0..most {
            put(
                n,
                if n % 5 == 0 {
                    1_000
                } else {
                    1_001 + (n as u64 % 3)
                },
            );
        }
        // nine ended (the numbers below; 5, 10 and 20 are in the oldest second), then nine made, so that the file has holes and the account is at its bound again
        let ended: Vec<usize> = vec![1, 2, 5, 7, 10, 11, 20, 25, 33];
        for n in &ended {
            let id = made.iter().find(|m| m.0 == *n).unwrap().3.clone();
            sessions.delete(&id).unwrap();
        }
        made.retain(|m| !ended.contains(&m.0));
        for next in (most..).take(ended.len()) {
            let second = 1_000 + (next as u64 % 4);
            let s = sessions.create_unchecked(bob.clone(), second, FAR).unwrap();
            made.push((next, s.handle.clone(), second, s.id));
        }
        assert_eq!(made.len(), most, "{round}: the account is at its bound");
        let at_the_bound = || -> Vec<String> {
            let mut v: Vec<String> = sessions
                .list(&bob, 2_000)
                .unwrap()
                .into_iter()
                .map(|s| s.handle)
                .collect();
            v.sort();
            v
        };
        let mut model_before: Vec<String> = made.iter().map(|m| m.1.clone()).collect();
        model_before.sort();
        assert_eq!(
            at_the_bound(),
            model_before,
            "{round}: the file and the model agree before the last one"
        );
        if round.starts_with("with a") {
            vacuum(&db);
            assert_eq!(
                at_the_bound(),
                model_before,
                "{round}: a VACUUM changed what is there"
            );
        }
        // one more: the oldest ends, a tie by the smaller row
        let victim = made.iter().min_by_key(|m| (m.2, m.0)).unwrap().1.clone();
        let fresh = sessions.create_unchecked(bob.clone(), 1_100, FAR).unwrap();
        let mut model_after: Vec<String> = made
            .iter()
            .filter(|m| m.1 != victim)
            .map(|m| m.1.clone())
            .collect();
        model_after.push(fresh.handle.clone());
        model_after.sort();
        let after = at_the_bound();
        assert_eq!(
            after, model_after,
            "{round}: the session that ended is the oldest, a tie by the earlier insertion"
        );
        assert!(!after.contains(&victim), "{round}: the victim is gone");
        assert!(
            after.contains(&fresh.handle),
            "{round}: the session just made is kept"
        );
        // the survivors by insertion number: the same set with and without the VACUUM
        let mut by_number: Vec<usize> =
            made.iter().filter(|m| m.1 != victim).map(|m| m.0).collect();
        by_number.sort();
        survivors.push(by_number);
    }
    assert_eq!(
        survivors[0], survivors[1],
        "the same sessions survive with and without a VACUUM"
    );
}

#[test]
fn the_check_can_fail_the_order_of_a_tie_follows_the_row() {
    // The control of the two tests above: if a tie were broken the other way round (what a renumbering that reversed the rows would do), the same
    // assertion on the same query would fail. Here the rows are renumbered by hand, in reverse.
    let db = SqliteDb::open(file("teeth")).unwrap();
    let sessions = SqliteSessionStore::new(db.clone()).unwrap();
    let alice = UserId::new("alice");
    for i in 0..8 {
        sessions
            .create_unchecked(alice.clone(), 1_000 + (i % 2), FAR)
            .unwrap();
    }
    let before: Vec<String> = sessions
        .list(&alice, 2_000)
        .unwrap()
        .into_iter()
        .map(|s| s.handle)
        .collect();
    db.lock()
        .unwrap()
        .execute_batch("UPDATE login_sessions SET rowid = 100 - rowid")
        .unwrap();
    let after: Vec<String> = sessions
        .list(&alice, 2_000)
        .unwrap()
        .into_iter()
        .map(|s| s.handle)
        .collect();
    assert_ne!(before, after, "the order of a tie did not follow the row");
    // and it is the ties that moved: the seconds are still newest first
    let times = |v: &[String]| -> Vec<u64> {
        let all = sessions.list(&alice, 2_000).unwrap();
        v.iter()
            .map(|h| all.iter().find(|s| &s.handle == h).unwrap().created_at)
            .collect()
    };
    assert_eq!(times(&before), times(&after));
}
