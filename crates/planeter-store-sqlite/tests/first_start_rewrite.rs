//! IS-111: the first start of 0.12 drops the old `sessions` table (the cookies' own values) and rewrites the whole database file once, so
//! that no old value is left in the file or its log. A rewrite that fails or is killed is **not forgotten**: a marker made in the same
//! transaction as the drop stays until the rewrite and the truncating checkpoint have both succeeded, and the next start finishes it.

use std::path::{Path, PathBuf};

use planeter_auth::AuthError;
use planeter_store_sqlite::SqliteDb;
use planeter_store_sqlite::{RewriteEvent, SqliteAccountStore};
use rusqlite::Connection;

const SECRET: &str = "plain-cookie-value-0123456789abcdef-must-not-survive";

fn scratch(name: &str) -> PathBuf {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("first-start-rewrite-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("state.db")
}

/// A database of 0.11.0: the old table, with the secret in it (and many other rows, so that the file is not one page).
fn database_of_0_11_0(path: &Path) {
    let c = Connection::open(path).unwrap();
    c.execute_batch("PRAGMA journal_mode = WAL;").unwrap();
    c.execute_batch(
        "CREATE TABLE sessions (id TEXT PRIMARY KEY, user TEXT NOT NULL, created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL);",
    )
    .unwrap();
    for i in 0..300 {
        c.execute(
            "INSERT INTO sessions VALUES (?1, 'alice', 10, 4000000000)",
            rusqlite::params![format!("{SECRET}-{i}")],
        )
        .unwrap();
    }
}

fn everywhere(path: &Path) -> Vec<u8> {
    let mut all = std::fs::read(path).unwrap_or_default();
    let mut wal = path.as_os_str().to_owned();
    wal.push("-wal");
    all.extend(std::fs::read(PathBuf::from(wal)).unwrap_or_default());
    all
}

fn holds_secret(path: &Path) -> bool {
    let all = everywhere(path);
    all.windows(SECRET.len()).any(|w| w == SECRET.as_bytes())
}

fn marker_exists(path: &Path) -> bool {
    let c = Connection::open(path).unwrap();
    c.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE name = 'pending_rewrite'",
        [],
        |r| r.get::<_, i64>(0),
    )
    .unwrap()
        > 0
}

#[test]
fn the_first_start_rewrites_the_file_says_so_and_leaves_no_old_value_and_no_marker() {
    let path = scratch("first");
    database_of_0_11_0(&path);
    let act = planeter_store_sqlite::testing::bring_to_current_reporting(&path);
    let mut seen = Vec::new();
    let db = SqliteDb::open(&path).unwrap();
    let store = SqliteAccountStore::new_observing(db, &mut |e| seen.push(e)).unwrap();
    assert_eq!(act.old_sign_ins_ended, 300);
    assert_eq!(seen.len(), 2, "{seen:?}");
    let RewriteEvent::Begin { database_bytes, .. } = seen[0] else {
        panic!("{seen:?}")
    };
    assert!(database_bytes > 0);
    let RewriteEvent::End {
        before_bytes,
        after_bytes,
        finished,
        ..
    } = seen[1]
    else {
        panic!("{seen:?}")
    };
    assert!(finished, "{seen:?}");
    assert_eq!(before_bytes, database_bytes);
    assert!(after_bytes > 0);
    drop(store);
    assert!(!marker_exists(&path), "the marker is cleared at the end");
    assert!(
        !holds_secret(&path),
        "no old cookie value is left in the file or its log"
    );
    // a second start: nothing to do, nothing to say
    let mut again = Vec::new();
    SqliteAccountStore::new_observing(SqliteDb::open(&path).unwrap(), &mut |e| again.push(e))
        .unwrap();
    assert!(again.is_empty(), "{again:?}");
}

#[test]
fn a_rewrite_that_did_not_finish_is_finished_by_the_next_start() {
    let path = scratch("unfinished");
    database_of_0_11_0(&path);
    // What a failed or killed first rewrite leaves: the table is gone, the marker is there, and the values are still in the file's free pages.
    {
        let c = Connection::open(&path).unwrap();
        c.execute_batch(
            "BEGIN; DROP TABLE sessions; CREATE TABLE pending_rewrite (reason TEXT); COMMIT;",
        )
        .unwrap();
    }
    assert!(marker_exists(&path));
    assert!(
        holds_secret(&path),
        "before the next start the free pages still hold the old values (this is what the marker is for)"
    );
    planeter_store_sqlite::testing::bring_to_current(&path);
    let mut seen = Vec::new();
    SqliteAccountStore::new_observing(SqliteDb::open(&path).unwrap(), &mut |e| seen.push(e))
        .unwrap();
    assert_eq!(seen.len(), 2, "the retry says it begins and ends: {seen:?}");
    assert!(!marker_exists(&path));
    assert!(!holds_secret(&path));
}

#[test]
fn only_the_servers_constructor_rewrites_the_others_leave_the_marker_for_its_next_start() {
    let path = scratch("only-the-server");
    database_of_0_11_0(&path);
    // Every other constructor drops the old table and writes the marker in the same transaction, and does not rewrite.
    let act = planeter_store_sqlite::testing::bring_to_current_reporting(&path);
    let db = SqliteDb::open(&path).unwrap();
    let _store = SqliteAccountStore::new(db.clone()).unwrap();
    assert_eq!(act.old_sign_ins_ended, 300);
    planeter_store_sqlite::SqliteCredentialStore::new(db.clone()).unwrap();
    planeter_store_sqlite::SqliteSessionStore::new(db).unwrap();
    assert!(marker_exists(&path), "the marker stands");
    assert!(
        holds_secret(&path),
        "no rewrite was done by a store that is not the server's"
    );
    // The server's start finds the marker and rewrites once, announced; a start after that does nothing.
    let mut seen = Vec::new();
    SqliteAccountStore::new_observing(SqliteDb::open(&path).unwrap(), &mut |e| seen.push(e))
        .unwrap();
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert!(!marker_exists(&path));
    assert!(!holds_secret(&path));
    let mut again = Vec::new();
    SqliteAccountStore::new_observing(SqliteDb::open(&path).unwrap(), &mut |e| again.push(e))
        .unwrap();
    assert!(again.is_empty(), "{again:?}");
}

#[test]
fn a_file_with_nothing_to_rewrite_is_not_rewritten_and_says_nothing() {
    let path = scratch("none");
    let mut seen = Vec::new();
    SqliteAccountStore::new_observing(SqliteDb::open(&path).unwrap(), &mut |e| seen.push(e))
        .unwrap();
    assert!(seen.is_empty(), "{seen:?}");
}

#[test]
fn the_error_of_a_short_disk_carries_the_numbers_and_says_nothing_was_changed() {
    let e = AuthError::NoRoomToRewrite {
        needed: 3 << 30,
        found: 1 << 30,
        place: "/var/lib/planeter".into(),
    };
    let said = e.to_string();
    assert!(said.contains("nothing was changed"), "{said}");
    assert!(said.contains("/var/lib/planeter"), "{said}");
}
