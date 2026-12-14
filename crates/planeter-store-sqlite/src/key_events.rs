//! The SQLite key-event store, moved whole from `planeter-store::key_events` (RFC 016 step C): the same schema, statements and pragmas.

use rusqlite::params;

use crate::ints::{from_db, to_db};
use crate::sqlite::{SqliteDb, backend};
use planeter_store::store::Result;
use planeter_store::{KeyEvent, KeyEventStore, KeySource, RepoId, StoreError};

// ---------------------------------------------------------------------------------------------------- SQLite

/// The table. Applied by [`SqliteKeyEventStore::new`]. The primary key is the "first record wins" rule.
pub const KEY_EVENT_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS repo_key_events (
    repo_id     TEXT NOT NULL,
    key_id      TEXT NOT NULL,
    public_key  TEXT NOT NULL,
    source      TEXT NOT NULL CHECK (source IN ('creation','delivery','operator')),
    detail      TEXT NOT NULL DEFAULT '',
    delivery_id TEXT,
    recorded_at INTEGER NOT NULL,
    backfilled  INTEGER NOT NULL DEFAULT 0 CHECK (backfilled IN (0, 1)),
    PRIMARY KEY (repo_id, public_key)
);
";

/// [`KeyEventStore`] over SQLite.
#[derive(Clone)]
pub struct SqliteKeyEventStore {
    db: SqliteDb,
}

impl SqliteKeyEventStore {
    /// Open the store on `db`, creating its table (idempotent).
    pub fn new(db: SqliteDb) -> Result<Self> {
        db.apply_schema(KEY_EVENT_SCHEMA)?;
        Ok(Self { db })
    }

    /// **Without its schema step**: the store a caller has not opened ([`crate::Stores::open_core`]): over a private empty database, so that
    /// every call of it fails at once ("no such table") and none can read or write the real file.
    pub(crate) fn attach(db: SqliteDb) -> Self {
        Self { db }
    }
}

const INSERT: &str = "INSERT INTO repo_key_events \
    (repo_id, key_id, public_key, source, detail, delivery_id, recorded_at, backfilled) \
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) ON CONFLICT (repo_id, public_key) DO NOTHING";

/// One event, first record wins; the rows written (0 or 1). Shared with [`crate::SqliteRepositoryStore`]'s `mark_ready`, which writes a repository's
/// first events in the step that makes it ready.
pub(crate) fn insert(conn: &rusqlite::Connection, e: &KeyEvent) -> Result<usize> {
    conn.execute(
        INSERT,
        params![
            e.repo_id.as_str(),
            e.key_id,
            e.public_key,
            e.source.as_str(),
            e.detail,
            e.delivery_id,
            to_db(e.recorded_at)?,
            i64::from(e.backfilled)
        ],
    )
    .map_err(backend)
}

impl KeyEventStore for SqliteKeyEventStore {
    fn record(&self, event: &KeyEvent) -> Result<bool> {
        let e = event.checked()?;
        let conn = self.db.lock()?;
        Ok(insert(&conn, &e)? == 1)
    }

    fn record_if_none(&self, repo: &RepoId, events: &[KeyEvent]) -> Result<bool> {
        let checked: Vec<KeyEvent> = events
            .iter()
            .map(KeyEvent::checked)
            .collect::<Result<_>>()?;
        if checked.iter().any(|e| &e.repo_id != repo) {
            return Err(StoreError::Invalid(
                "an event of another repository".to_owned(),
            ));
        }
        // **Immediate**: the look at the repository's rows and the writes are one step that holds the write lock from its start, so two fills,
        // on any handle, take turns (a deferred transaction that read first could not be upgraded to a write and failed busy).
        let mut conn = self.db.lock()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(backend)?;
        let any: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM repo_key_events WHERE repo_id = ?1",
                params![repo.as_str()],
                |r| r.get(0),
            )
            .map_err(backend)?;
        if any > 0 {
            return Ok(false);
        }
        for e in &checked {
            insert(&tx, e)?;
        }
        tx.commit().map_err(backend)?;
        Ok(true)
    }

    fn events(&self, repo: &RepoId) -> Result<Vec<KeyEvent>> {
        let conn = self.db.lock()?;
        let mut stmt = conn
            .prepare(
                "SELECT key_id, public_key, source, detail, delivery_id, recorded_at, backfilled \
                 FROM repo_key_events WHERE repo_id = ?1 ORDER BY recorded_at, key_id, public_key",
            )
            .map_err(backend)?;
        let rows = stmt
            .query_map(params![repo.as_str()], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                ))
            })
            .map_err(backend)?;
        let mut out = Vec::new();
        for row in rows {
            let (key_id, public_key, source, detail, delivery_id, at, backfilled) =
                row.map_err(backend)?;
            out.push(KeyEvent {
                repo_id: repo.clone(),
                key_id,
                public_key,
                source: KeySource::parse(&source)?,
                detail,
                delivery_id,
                recorded_at: from_db(at)?,
                backfilled: backfilled != 0,
            });
        }
        Ok(out)
    }

    fn has_any(&self, repo: &RepoId) -> Result<bool> {
        let conn = self.db.lock()?;
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM repo_key_events WHERE repo_id = ?1",
                params![repo.as_str()],
                |r| r.get(0),
            )
            .map_err(backend)?;
        Ok(n > 0)
    }
}
