//! The SQLite account-event store (the table, its one insert and its reads), over the server's shared database. The records and the
//! interface stay in `planeter_auth::events`; the engine moved here whole with its statements.

use rusqlite::params;

use planeter_auth::events::{RECENT_MAX, sanitize_detail};
use planeter_auth::{AccountEvent, AccountEventKind, AccountEventStore, AuthError, EventBy};

use crate::auth::be;
use crate::ints::{sql_i64, sql_limit, sql_u64};
use crate::sqlite::SqliteDb;

type Result<T> = std::result::Result<T, AuthError>;

/// The table, applied idempotently with the rest of the auth schema.
pub(crate) const EVENTS_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS account_events (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    account TEXT NOT NULL,
    kind    TEXT NOT NULL CHECK (kind IN ('created', 'password_set', 'password_changed', 'identity_linked', 'identity_unlinked',
                                          'token_created', 'token_revoked', 'session_ended', 'role_granted', 'role_revoked',
                                          'disabled', 'enabled', 'signed_in_new_method')),
    \"by\"    TEXT NOT NULL CHECK (\"by\" IN ('self', 'operator', 'provider')),
    detail  TEXT NOT NULL DEFAULT '',
    at      INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS account_events_by_account ON account_events (account, id);
";

/// Write one event on an open connection (used by the store below and, inside a transaction, by the account writes).
pub(crate) fn insert_event(
    conn: &rusqlite::Connection,
    event: &AccountEvent,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO account_events (account, kind, \"by\", detail, at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            event.account,
            event.kind.as_str(),
            event.by.as_str(),
            sanitize_detail(&event.detail),
            sql_i64(event.at)?
        ],
    )?;
    Ok(())
}

fn row_to_event(r: &rusqlite::Row<'_>) -> rusqlite::Result<AccountEvent> {
    let kind: String = r.get(1)?;
    let by: String = r.get(2)?;
    Ok(AccountEvent {
        account: r.get(0)?,
        kind: AccountEventKind::parse(&kind).unwrap_or(AccountEventKind::Created),
        by: EventBy::parse(&by).unwrap_or(EventBy::Operator),
        detail: r.get(3)?,
        at: sql_u64(r.get::<_, i64>(4)?)?,
    })
}

/// The SQLite [`AccountEventStore`], over the server's shared database.
#[derive(Clone)]
pub struct SqliteAccountEventStore {
    db: SqliteDb,
}

impl SqliteAccountEventStore {
    pub fn new(db: SqliteDb) -> Result<Self> {
        db.apply_schema(EVENTS_SCHEMA)
            .map_err(|e| AuthError::Backend(e.to_string()))?;
        Ok(Self { db })
    }
}

impl SqliteAccountEventStore {
    /// Over `db` **without a schema step of its own**: only for [`crate::Stores`], whose account step has already applied the events schema.
    pub(crate) fn over(db: SqliteDb) -> Self {
        Self { db }
    }
}

impl AccountEventStore for SqliteAccountEventStore {
    fn recent(&self, account: &str, limit: usize) -> Result<Vec<AccountEvent>> {
        let conn = self.db.lock().map_err(be)?;
        let mut stmt = conn
            .prepare(
                "SELECT account, kind, \"by\", detail, at FROM account_events WHERE account = ?1 ORDER BY id DESC LIMIT ?2",
            )
            .map_err(be)?;
        let rows = stmt
            .query_map(
                params![account, sql_limit(limit.min(RECENT_MAX)).map_err(be)?],
                row_to_event,
            )
            .map_err(be)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(be)?;
        Ok(rows)
    }
}

/// **Tests only** (the `test-support` feature): the two calls that are not the server's. A log is written by the operation it records, in
/// the same transaction ([`AccountOps`](planeter_auth::AccountOps)); a test sets one up here, and reads one whole.
#[cfg(feature = "test-support")]
impl SqliteAccountEventStore {
    /// Append one event as it is (its detail is made display-safe and cut again, so a hand-built one cannot write a disguise).
    pub fn record(&self, event: &AccountEvent) -> Result<()> {
        let conn = self.db.lock().map_err(be)?;
        insert_event(&conn, event).map_err(be)
    }

    /// Every event of the account, oldest first.
    pub fn all(&self, account: &str) -> Result<Vec<AccountEvent>> {
        let conn = self.db.lock().map_err(be)?;
        let mut stmt = conn
            .prepare("SELECT account, kind, \"by\", detail, at FROM account_events WHERE account = ?1 ORDER BY id")
            .map_err(be)?;
        let rows = stmt
            .query_map(params![account], row_to_event)
            .map_err(be)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(be)?;
        Ok(rows)
    }
}
