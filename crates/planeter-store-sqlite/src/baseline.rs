//! **Migration 1, the baseline: the schema of 0.14.0** (RFC 016 Amendment 2, §2).
//!
//! It is the first schema of `SqliteDb::open` and the eleven store steps of 0.14.0 **moved here whole**, once, in one fixed order (the order the
//! server ran them in: `fill_records` with every transport, then the account step), as one unit in one transaction: the 53 `CREATE … IF NOT EXISTS`,
//! the 13 added columns, the handle keys, the collision flags, the two unique indexes, the token ids and names, the drop of the old `sessions` table
//! with the marker `pending_rewrite`. **It is the only path that makes a database**, so a fresh file and an adopted one are made by the same code.
//!
//! **One statement changed** (Amendment 2 §2.2): the recompute of `accounts.handle_collides` was one correlated subquery per account at every start
//! (quadratic; four times in one start; written even when nothing changed). It is now **one `GROUP BY handle_key HAVING COUNT(*) > 1` pass that writes
//! only the rows whose flag differs**, and it runs once, here. Its result is the same, which the corpus and the two hand-made variants show.
//!
//! **Frozen (M-6):** this file's SQL text is pinned by a test (`sql_text`'s SHA-256). The Rust data steps below (the key fill, the flags, the token ids,
//! the drop of `sessions`) are not in that text: they are held by the corpus (`tests/corpus.rs`), not by the hash.

use rusqlite::{Connection, params};

use planeter_auth::credential::{LEGACY_TOKEN_NAME, random_token_id};

use crate::auth::{AUTH_SCHEMA, AccountsMigration};
use crate::change::CHANGE_SCHEMA;
use crate::delivery::DELIVERY_SCHEMA;
use crate::events::EVENTS_SCHEMA;
use crate::key_events::KEY_EVENT_SCHEMA;
use crate::lease::LEASE_SCHEMA;
use crate::migrate::{Footprint, Migration, Need, Report};
use crate::recovery::RECOVERY_SCHEMA;
use crate::review::REVIEW_SCHEMA;
use crate::revision::REVISION_SCHEMA;
use crate::sqlite::STORE_SCHEMA;
use crate::stage::STAGE_SCHEMA;

/// One structural statement of the baseline, in the order it runs.
enum Structure {
    /// A batch of idempotent `CREATE … IF NOT EXISTS`.
    Batch(&'static str),
    /// `ALTER TABLE .. ADD COLUMN`, only when the column is not there.
    Column(&'static str, &'static str, &'static str),
}

/// The order of 0.14.0's server: the repositories' first schema and its two columns; the lease, key, change (and its column), stage, revision,
/// recovery, review and delivery records; the account schema, the events schema, and the ten columns of the account step.
const STRUCTURE: &[Structure] = &[
    Structure::Batch(STORE_SCHEMA),
    Structure::Column(
        "repositories",
        "proposals",
        "TEXT NOT NULL DEFAULT 'members'",
    ),
    // RFC 004 part 7: a repository is `creating` until its last creation step marks it `ready`; every row that existed before is `ready`.
    Structure::Column(
        "repositories",
        "state",
        "TEXT NOT NULL DEFAULT 'ready' CHECK (state IN ('creating', 'ready'))",
    ),
    Structure::Batch(LEASE_SCHEMA),
    Structure::Batch(KEY_EVENT_SCHEMA),
    Structure::Batch(CHANGE_SCHEMA),
    Structure::Column("intents", "artifact_bytes", "INTEGER NOT NULL DEFAULT 0"),
    Structure::Batch(STAGE_SCHEMA),
    Structure::Batch(REVISION_SCHEMA),
    Structure::Batch(RECOVERY_SCHEMA),
    Structure::Batch(REVIEW_SCHEMA),
    Structure::Batch(DELIVERY_SCHEMA),
    Structure::Batch(AUTH_SCHEMA),
    Structure::Batch(EVENTS_SCHEMA),
    Structure::Column("accounts", "created_at", "INTEGER"),
    Structure::Column("accounts", "disabled_at", "INTEGER"),
    Structure::Column("accounts", "disabled_reason", "TEXT"),
    Structure::Column("accounts", "password_changed_at", "INTEGER"),
    Structure::Column("accounts", "handle_key", "TEXT"),
    Structure::Column("accounts", "handle_collides", "INTEGER NOT NULL DEFAULT 0"),
    Structure::Column("tokens", "id", "TEXT"),
    Structure::Column("tokens", "name", "TEXT"),
    Structure::Column("tokens", "created_at", "INTEGER"),
    Structure::Column("tokens", "last_used_at", "INTEGER"),
];

// The data steps. Every account has a key: its handle in ASCII lowercase (SQLite's `lower` folds ASCII only, as `planeter_core::handle_key` does).
const KEY_THE_HANDLES: &str =
    "UPDATE accounts SET handle_key = lower(user) WHERE handle_key IS NULL";
// Which accounts share a key with another: one grouping pass, and only the rows whose flag is not what it should be are written.
const FLAG_THE_COLLISIONS: &str = "UPDATE accounts SET handle_collides = (handle_key IN (SELECT handle_key FROM accounts GROUP BY handle_key HAVING COUNT(*) > 1)) \
     WHERE handle_collides <> (handle_key IN (SELECT handle_key FROM accounts GROUP BY handle_key HAVING COUNT(*) > 1))";
const COUNT_THE_COLLIDING: &str = "SELECT COUNT(*) FROM accounts WHERE handle_collides = 1";
// The database holds the rule: unique among every account that does not collide (a colliding pair is left out of the index, which is why the
// creation of a new account also asks the table, not only the index).
const HANDLE_INDEX: &str = "CREATE UNIQUE INDEX IF NOT EXISTS accounts_handle_key ON accounts (handle_key) WHERE handle_collides = 0";
const TOKENS_WITHOUT_ID: &str = "SELECT rowid FROM tokens WHERE id IS NULL ORDER BY rowid";
const GIVE_A_TOKEN_ITS_ID: &str = "UPDATE tokens SET id = ?1 WHERE rowid = ?2";
const NAME_THE_TOKENS: &str = "UPDATE tokens SET name = ?1 WHERE name IS NULL";
const TOKEN_INDEX: &str = "CREATE UNIQUE INDEX IF NOT EXISTS tokens_id ON tokens (id)";
const OLD_SESSIONS_EXIST: &str =
    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'sessions'";
const OLD_SIGN_INS: &str = "SELECT COUNT(*) FROM sessions WHERE expires_at > ?1";
const DROP_OLD_SESSIONS: &str = "DROP TABLE sessions";
// The marker, in the same transaction: the file still holds the old values until the rewrite has finished, and a start that finds the marker
// finishes it (a failed or killed rewrite is not forgotten). It stays a table of its own (0.14.0 reads it; the way back).
const REWRITE_MARKER: &str = "CREATE TABLE IF NOT EXISTS pending_rewrite (reason TEXT)";

/// **The text the hash pins (M-6):** every structural statement in its order, then every data statement.
#[cfg(test)]
pub(crate) fn sql_text() -> String {
    let mut s = String::new();
    for step in STRUCTURE {
        match step {
            Structure::Batch(sql) => s.push_str(sql),
            Structure::Column(table, column, decl) => {
                s.push_str(&format!(
                    "ALTER TABLE {table} ADD COLUMN {column} {decl};\n"
                ));
            }
        }
        s.push('\n');
    }
    for sql in [
        KEY_THE_HANDLES,
        FLAG_THE_COLLISIONS,
        COUNT_THE_COLLIDING,
        HANDLE_INDEX,
        TOKENS_WITHOUT_ID,
        GIVE_A_TOKEN_ITS_ID,
        NAME_THE_TOKENS,
        TOKEN_INDEX,
        OLD_SESSIONS_EXIST,
        OLD_SIGN_INS,
        DROP_OLD_SESSIONS,
        REWRITE_MARKER,
    ] {
        s.push_str(sql);
        s.push('\n');
    }
    s
}

// A named stop of the migration, for the tests that fail it half way (the `test-support` feature: a thread-local, so that a test of one thread
// does not stop another's).
#[cfg(feature = "test-support")]
thread_local! {
    static FAILPOINT: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

/// **Tests only:** the migration of this thread fails at `point` (`after_structure`, `after_keys`, `end`), or at none when `None`.
#[cfg(feature = "test-support")]
pub fn set_migration_failpoint(point: Option<&'static str>) {
    FAILPOINT.with(|p| p.set(point));
}

#[cfg(feature = "test-support")]
fn failpoint(point: &str) -> rusqlite::Result<()> {
    if FAILPOINT.with(std::cell::Cell::get) == Some(point) {
        return Err(rusqlite::Error::InvalidParameterName(format!(
            "failpoint {point}"
        )));
    }
    Ok(())
}

#[cfg(not(feature = "test-support"))]
fn failpoint(_point: &str) -> rusqlite::Result<()> {
    Ok(())
}

/// Add `column` to `table` if it is not there. `declaration` is trusted code (never user input).
fn ensure_column(
    conn: &Connection,
    table: &str,
    column: &str,
    declaration: &str,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let present = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .filter_map(std::result::Result::ok)
        .any(|name| name == column);
    drop(stmt);
    if !present {
        conn.execute_batch(&format!(
            "ALTER TABLE {table} ADD COLUMN {column} {declaration}"
        ))?;
    }
    Ok(())
}

/// The room the baseline needs (M-5), **derived from what it will write, not from the size of the file** (D-244).
///
/// What the baseline writes is (a) the tables, indexes and triggers it makes, which are the same few pages for every file: the margin of two MiB; and
/// (b) **one change per row the data steps touch**: a row's new key, flag, id or name changes its page in the table (and, for a key or an id, a page of
/// its unique index), each page once into the write-ahead log, so **three pages per such row** (an over-count: rows that share a page share its log
/// entry). The rows are counted before the first write by the predicates the steps themselves use ([`rows_to_write`]); the old `sessions` table is
/// only dropped (freed pages are not written). So: `2 MiB + min(3 × page size × rows, 2 × (file + log))`: **a page rewritten into the log is at most twice what the
/// file and its log hold, and the file's own growth at most as much again** (a step that lengthens every row splits pages: measured on 100,000 keyless
/// accounts, the log held more than the file did and the file grew by a third besides; D-245). A commonest upgrade, a 0.14.0 file, has no such rows and asks for the margin, whatever the size of the file.
/// Nothing is asked when the file is fresh (it is made, not migrated). **The server adds the rewrite's own need** when the file has the old `sessions`
/// table or its marker (the `VACUUM` of IS-111 that follows: twice the file and its log and a sixteenth more, and the file's size in SQLite's temporary
/// directory when that is another filesystem), so that a short disk is still refused **before** the old table is dropped, as it was: the larger of the
/// two, not their sum (the migration's pages are in the log, which the rewrite empties). That part is unchanged.
pub(crate) fn needed(conn: &Connection, f: &Footprint) -> rusqlite::Result<Need> {
    if !f.has_tables {
        return Ok(Need::default());
    }
    let rows = rows_to_write(conn)?;
    let cap = f.db_bytes.saturating_add(f.log_bytes);
    let writes = rows
        .saturating_mul(PAGES_PER_ROW)
        .saturating_mul(f.page_size)
        .min(cap.saturating_mul(2));
    let mut need = Need {
        here: MARGIN.saturating_add(writes),
        temp: 0,
    };
    if f.for_server && f.rewrite_due {
        let rewrite = crate::auth::rewrite_need(f.db_bytes, f.log_bytes);
        need.here = need.here.max(rewrite.here);
        need.temp = rewrite.temp;
    }
    Ok(need)
}

/// The pages one row the baseline writes can cost: its page of the table, its page of a unique index, and the page's entry in the log's index.
const PAGES_PER_ROW: u64 = 3;

fn column_exists(conn: &Connection, table: &str, column: &str) -> rusqlite::Result<bool> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        if row.get::<_, String>(1)? == column {
            return Ok(true);
        }
    }
    Ok(false)
}

fn count(conn: &Connection, sql: &str) -> rusqlite::Result<u64> {
    Ok(u64::try_from(conn.query_row(sql, [], |r| r.get::<_, i64>(0))?).unwrap_or(u64::MAX))
}

fn index_exists(conn: &Connection, name: &str) -> rusqlite::Result<bool> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = ?1",
        [name],
        |r| r.get::<_, i64>(0),
    )? > 0)
}

/// **The rows the baseline can write, counted before it writes** (an over-count is allowed; an under-count is not). By the predicates of the data steps:
/// accounts without a `handle_key` (all of them when the column is absent; a keyless row that would share a key with a row that holds it is refused whole by
/// the unique index, so no other row's flag is written for it); accounts whose flag is not what the grouping says (all of them when either column
/// is absent); tokens without an `id` or without a `name` (all when a column is absent); and, when a unique index the baseline makes is absent, every row
/// of its table (the index is built over them). **0 for a table that is absent.**
fn rows_to_write(conn: &Connection) -> rusqlite::Result<u64> {
    let mut rows = 0u64;
    let table_exists = |name: &str| -> rusqlite::Result<bool> {
        Ok(conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [name],
            |r| r.get::<_, i64>(0),
        )? > 0)
    };
    if table_exists("accounts")? {
        let all = count(conn, "SELECT COUNT(*) FROM accounts")?;
        let (key, flag) = (
            column_exists(conn, "accounts", "handle_key")?,
            column_exists(conn, "accounts", "handle_collides")?,
        );
        if !key || !flag || !index_exists(conn, "accounts_handle_key")? {
            rows = rows.saturating_add(all);
        } else {
            let keyless = count(
                conn,
                "SELECT COUNT(*) FROM accounts WHERE handle_key IS NULL",
            )?;
            rows = rows.saturating_add(keyless);
            rows = rows.saturating_add(count(
                conn,
                "SELECT COUNT(*) FROM accounts WHERE handle_collides <> (handle_key IN (SELECT handle_key FROM accounts GROUP BY handle_key HAVING COUNT(*) > 1))",
            )?);
        }
    }
    if table_exists("tokens")? {
        let all = count(conn, "SELECT COUNT(*) FROM tokens")?;
        if !column_exists(conn, "tokens", "id")?
            || !column_exists(conn, "tokens", "name")?
            || !index_exists(conn, "tokens_id")?
        {
            rows = rows.saturating_add(all);
        } else {
            rows = rows.saturating_add(count(
                conn,
                "SELECT COUNT(*) FROM tokens WHERE id IS NULL OR name IS NULL",
            )?);
        }
    }
    Ok(rows)
}

/// Two MiB: what the migration adds to a file beyond the pages it changes (the oldest file of the corpus first opened with a log of 0.73 MiB).
pub(crate) const MARGIN: u64 = 2 << 20;

/// The work of migration 1, in the runner's transaction.
fn run(conn: &Connection) -> rusqlite::Result<Report> {
    for step in STRUCTURE {
        match step {
            Structure::Batch(sql) => conn.execute_batch(sql)?,
            Structure::Column(table, column, decl) => ensure_column(conn, table, column, decl)?,
        }
    }
    failpoint("after_structure")?;
    let handles_keyed = conn.execute(KEY_THE_HANDLES, [])?;
    conn.execute(FLAG_THE_COLLISIONS, [])?;
    let colliding_accounts =
        usize::try_from(conn.query_row(COUNT_THE_COLLIDING, [], |r| r.get::<_, i64>(0))?)
            .unwrap_or(usize::MAX);
    conn.execute_batch(HANDLE_INDEX)?;
    failpoint("after_keys")?;
    // Every token has a public id and a name, assigned once, in this transaction.
    let missing: Vec<i64> = {
        let mut stmt = conn.prepare(TOKENS_WITHOUT_ID)?;
        stmt.query_map([], |r| r.get(0))?
            .collect::<std::result::Result<_, _>>()?
    };
    for rowid in &missing {
        conn.execute(GIVE_A_TOKEN_ITS_ID, params![random_token_id(), rowid])?;
    }
    conn.execute(NAME_THE_TOKENS, params![LEGACY_TOKEN_NAME])?;
    conn.execute_batch(TOKEN_INDEX)?;
    // The clean cut of the sessions: the table that held plain ids goes, with its rows; a second start finds none.
    let old_sign_ins_ended = if conn.query_row(OLD_SESSIONS_EXIST, [], |r| r.get::<_, i64>(0))? > 0
    {
        // The people who were signed in: the rows that were still valid (the old table never removed an expired one).
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let now = i64::try_from(now).unwrap_or(i64::MAX);
        let n: i64 = conn.query_row(OLD_SIGN_INS, params![now], |r| r.get(0))?;
        conn.execute_batch(DROP_OLD_SESSIONS)?;
        conn.execute_batch(REWRITE_MARKER)?;
        usize::try_from(n).unwrap_or(usize::MAX)
    } else {
        0
    };
    failpoint("end")?;
    Ok(Report {
        accounts: AccountsMigration {
            handles_keyed,
            tokens_identified: missing.len(),
            colliding_accounts,
            old_sign_ins_ended,
        },
    })
}

/// The registry's first entry. **Additive relative to 0.14.0** (M-9): 0.14.0 still opens the file it leaves.
pub(crate) const BASELINE: Migration = Migration {
    version: 1,
    name: "baseline",
    additive: true,
    needed,
    run,
};

/// Every migration this program knows, in order: **the baseline (additive) and migration 2 (exclusive: the act runs it on a file that has tables).**
pub(crate) const REGISTRY: &[Migration] = &[BASELINE, crate::handle_keys::HANDLE_KEYS];

#[cfg(test)]
mod frozen {
    use sha2::{Digest, Sha256};

    /// **M-6: a released migration is never edited.** The SHA-256 of the SQL text of migration 1 is pinned. A change to any statement of the baseline
    /// changes the hash and fails this test: **the answer is a new migration (number 2), not a new hash here.** What this does **not** hold is the
    /// Rust of the data steps (which rows they give a key, a name, an id, in what order): that is held by the corpus (`tests/corpus.rs`), which opens
    /// every released database and compares the result with a fresh file's.
    const BASELINE_SQL_SHA256: &str =
        "55d666ef7e3710d389fb942319e81a9ca025be71d934c2e3cff01b8636e95a7f";

    #[test]
    fn the_sql_of_the_baseline_is_frozen() {
        let hash: String = Sha256::digest(super::sql_text().as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            hash, BASELINE_SQL_SHA256,
            "migration 1 was edited: a released migration is frozen (M-6); write migration 2 instead"
        );
    }
}
