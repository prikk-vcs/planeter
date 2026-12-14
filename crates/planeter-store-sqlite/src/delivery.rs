//! The SQLite delivery store, moved whole from `planeter-store::delivery` (RFC 016 step C): the same schema, statements and pragmas.

use rusqlite::{OptionalExtension, params};

use crate::ints::{from_db, to_db};
use crate::sqlite::{SqliteDb, backend};
use planeter_store::delivery::applied;
use planeter_store::delivery::refusal;
use planeter_store::store::Result;
use planeter_store::{
    Advance, DeliveryRecord, DeliveryState, DeliveryStore, DeliveryUpdate, RepoId, StageLimits,
    Start, transition,
};

// ---------------------------------------------------------------------------------------------------- SQLite

/// The delivery table. Applied by [`SqliteDeliveryStore::new`]. The partial unique index is the "one in flight per repository" rule.
pub const DELIVERY_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS deliveries (
    delivery_id    TEXT PRIMARY KEY,
    repo_id        TEXT NOT NULL,
    principal      TEXT NOT NULL,
    state          TEXT NOT NULL CHECK (state IN ('staged','reported','confirmed','exchanged','reaccepting','done','failed','abandoned','expired')),
    archive_digest TEXT NOT NULL,
    archive_bytes  INTEGER NOT NULL CHECK (archive_bytes >= 0),
    stage_dir      TEXT NOT NULL,
    old_tip        TEXT,
    new_tip        TEXT,
    report_json    TEXT,
    reason         TEXT,
    created_at     INTEGER NOT NULL,
    updated_at     INTEGER NOT NULL,
    finished_at    INTEGER
);
CREATE UNIQUE INDEX IF NOT EXISTS deliveries_one_in_flight ON deliveries (repo_id)
    WHERE state NOT IN ('done', 'failed', 'abandoned', 'expired');
CREATE INDEX IF NOT EXISTS deliveries_by_repo ON deliveries (repo_id, finished_at);
";

const COLUMNS: &str = "delivery_id, repo_id, principal, state, archive_digest, archive_bytes, stage_dir, old_tip, new_tip, \
                       report_json, reason, created_at, updated_at, finished_at";

/// [`DeliveryStore`] over SQLite.
#[derive(Clone)]
pub struct SqliteDeliveryStore {
    db: SqliteDb,
}

type Row = (
    String,
    String,
    String,
    String,
    String,
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
    i64,
    Option<i64>,
);

fn read_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
    Ok((
        r.get(0)?,
        r.get(1)?,
        r.get(2)?,
        r.get(3)?,
        r.get(4)?,
        r.get(5)?,
        r.get(6)?,
        r.get(7)?,
        r.get(8)?,
        r.get(9)?,
        r.get(10)?,
        r.get(11)?,
        r.get(12)?,
        r.get(13)?,
    ))
}

fn decode(row: Row) -> Result<DeliveryRecord> {
    let (
        id,
        repo,
        principal,
        state,
        digest,
        bytes,
        dir,
        old,
        new,
        report,
        reason,
        created,
        updated,
        finished,
    ) = row;
    Ok(DeliveryRecord {
        delivery_id: id,
        repo_id: RepoId::new(repo),
        principal,
        state: DeliveryState::parse(&state)?,
        archive_digest: digest,
        archive_bytes: from_db(bytes)?,
        stage_dir: dir,
        old_tip: old,
        new_tip: new,
        report_json: report,
        reason,
        created_at: from_db(created)?,
        updated_at: from_db(updated)?,
        finished_at: finished.map(from_db).transpose()?,
    })
}

impl SqliteDeliveryStore {
    /// Open the store on `db`, creating its table (idempotent).
    pub fn new(db: SqliteDb) -> Result<Self> {
        db.apply_schema(DELIVERY_SCHEMA)?;
        Ok(Self { db })
    }

    /// **Without its schema step**: the store a caller has not opened ([`crate::Stores::open_core`]): over a private empty database, so that
    /// every call of it fails at once ("no such table") and none can read or write the real file.
    pub(crate) fn attach(db: SqliteDb) -> Self {
        Self { db }
    }

    fn query(&self, sql: &str, args: &[&dyn rusqlite::ToSql]) -> Result<Vec<DeliveryRecord>> {
        let conn = self.db.lock()?;
        let mut stmt = conn.prepare(sql).map_err(backend)?;
        let rows = stmt.query_map(args, read_row).map_err(backend)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(decode(row.map_err(backend)?)?);
        }
        Ok(out)
    }
}

impl DeliveryStore for SqliteDeliveryStore {
    fn start(&self, record: DeliveryRecord, limits: StageLimits) -> Result<Start> {
        let mut conn = self.db.lock()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(backend)?;
        let existing: Vec<DeliveryRecord> = {
            let mut stmt = tx
                .prepare(&format!("SELECT {COLUMNS} FROM deliveries"))
                .map_err(backend)?;
            let rows = stmt.query_map([], read_row).map_err(backend)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(decode(row.map_err(backend)?)?);
            }
            out
        };
        if let Some(r) = refusal(&existing, &record, limits) {
            return Ok(r.into());
        }
        tx.execute(
            &format!("INSERT INTO deliveries ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)"),
            params![
                record.delivery_id,
                record.repo_id.as_str(),
                record.principal,
                record.state.as_str(),
                record.archive_digest,
                to_db(record.archive_bytes)?,
                record.stage_dir,
                record.old_tip,
                record.new_tip,
                record.report_json,
                record.reason,
                to_db(record.created_at)?,
                to_db(record.updated_at)?,
                record.finished_at.map(to_db).transpose()?,
            ],
        )
        .map_err(backend)?;
        tx.commit().map_err(backend)?;
        Ok(Start::Started)
    }

    fn get(&self, delivery_id: &str) -> Result<Option<DeliveryRecord>> {
        Ok(self
            .query(
                &format!("SELECT {COLUMNS} FROM deliveries WHERE delivery_id = ?1"),
                &[&delivery_id],
            )?
            .into_iter()
            .next())
    }

    fn set_archive(&self, delivery_id: &str, digest: &str, bytes: u64) -> Result<bool> {
        let n = self
            .db
            .lock()?
            .execute(
                "UPDATE deliveries SET archive_digest = ?2, archive_bytes = ?3 WHERE delivery_id = ?1 AND state = 'staged'",
                params![delivery_id, digest, to_db(bytes)?],
            )
            .map_err(backend)?;
        Ok(n == 1)
    }

    fn advance(
        &self,
        delivery_id: &str,
        from: DeliveryState,
        to: DeliveryState,
        update: DeliveryUpdate,
        now: u64,
    ) -> Result<Advance> {
        let mut conn = self.db.lock()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(backend)?;
        let row = tx
            .query_row(
                &format!("SELECT {COLUMNS} FROM deliveries WHERE delivery_id = ?1"),
                params![delivery_id],
                read_row,
            )
            .optional()
            .map_err(backend)?;
        let Some(row) = row else {
            return Ok(Advance::NotFound);
        };
        let row = decode(row)?;
        if row.state != from {
            return Ok(Advance::Changed { actual: row.state });
        }
        if let Err(e) = transition(from, to) {
            return Ok(e.into());
        }
        let next = applied(row, to, update, now);
        // `AND state = from` and the row count are the answer (RFC 016 Amendment 1 R-2): the update says whether it moved the row from the state
        // the caller named, whatever was read before it.
        let changed = tx
            .execute(
                "UPDATE deliveries SET state = ?2, old_tip = ?3, new_tip = ?4, report_json = ?5, reason = ?6, updated_at = ?7, finished_at = ?8 \
                 WHERE delivery_id = ?1 AND state = ?9",
                params![
                    delivery_id,
                    next.state.as_str(),
                    next.old_tip,
                    next.new_tip,
                    next.report_json,
                    next.reason,
                    to_db(next.updated_at)?,
                    next.finished_at.map(to_db).transpose()?,
                    from.as_str(),
                ],
            )
            .map_err(backend)?;
        if changed != 1 {
            let actual: String = tx
                .query_row(
                    "SELECT state FROM deliveries WHERE delivery_id = ?1",
                    params![delivery_id],
                    |r| r.get(0),
                )
                .map_err(backend)?;
            return Ok(Advance::Changed {
                actual: DeliveryState::parse(&actual)?,
            });
        }
        tx.commit().map_err(backend)?;
        Ok(Advance::Advanced(next))
    }

    fn non_final(&self) -> Result<Vec<DeliveryRecord>> {
        self.query(
            &format!(
                "SELECT {COLUMNS} FROM deliveries WHERE state NOT IN ('done','failed','abandoned','expired') ORDER BY created_at, delivery_id"
            ),
            &[],
        )
    }

    fn in_flight(&self, repo_id: &RepoId) -> Result<Option<DeliveryRecord>> {
        let repo = repo_id.as_str();
        Ok(self
            .query(
                &format!(
                    "SELECT {COLUMNS} FROM deliveries WHERE repo_id = ?1 AND state NOT IN ('done','failed','abandoned','expired')"
                ),
                &[&repo],
            )?
            .into_iter()
            .next())
    }

    fn last_done(&self, repo_id: &RepoId) -> Result<Option<DeliveryRecord>> {
        let repo = repo_id.as_str();
        Ok(self
            .query(
                &format!(
                    "SELECT {COLUMNS} FROM deliveries WHERE repo_id = ?1 AND state = 'done' ORDER BY finished_at DESC, delivery_id DESC LIMIT 1"
                ),
                &[&repo],
            )?
            .into_iter()
            .next())
    }

    fn all(&self) -> Result<Vec<DeliveryRecord>> {
        self.query(
            &format!("SELECT {COLUMNS} FROM deliveries ORDER BY delivery_id"),
            &[],
        )
    }
}
