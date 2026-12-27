//! The SQLite recovery store, moved whole from `planeter-store::recovery` (RFC 016 step C): the same schema, statements and pragmas.

use rusqlite::{OptionalExtension, params};

use crate::ints::{col_opt_u64, col_u32, col_u64, from_db, to_db};
use crate::sqlite::{SqliteDb, backend};
use planeter_store::recovery::bounded;
use planeter_store::store::Result;
use planeter_store::{RecoveryRecord, RecoveryStep, RecoveryStore, RepoId, Rule, StoreError};

// ------------------------------------------------------------------------------------------------ SQLite

/// The schema, as created (idempotent).
pub const RECOVERY_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS recoveries (
    recovery_id TEXT PRIMARY KEY,
    repo_id     TEXT NOT NULL,
    actor       TEXT NOT NULL,
    started_at  INTEGER NOT NULL,
    ended_at    INTEGER,
    outcome     TEXT
);
CREATE INDEX IF NOT EXISTS recoveries_by_repo ON recoveries (repo_id, started_at);

CREATE TABLE IF NOT EXISTS recovery_steps (
    recovery_id TEXT NOT NULL REFERENCES recoveries (recovery_id),
    seq         INTEGER NOT NULL CHECK (seq >= 1),
    name        TEXT NOT NULL,
    started_at  INTEGER NOT NULL,
    ended_at    INTEGER,
    outcome     TEXT,
    detail      TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (recovery_id, seq)
);
";

/// The SQLite [`RecoveryStore`].
#[derive(Clone)]
pub struct SqliteRecoveries {
    db: SqliteDb,
}

impl SqliteRecoveries {
    /// Open over `db` (the open made the tables).
    pub fn new(db: SqliteDb) -> Result<Self> {
        Ok(Self { db })
    }

    /// **Without its schema step**: the store a caller has not opened ([`crate::Stores::open_core`]): over a private empty database, so that
    /// every call of it fails at once ("no such table") and none can read or write the real file.
    pub(crate) fn attach(db: SqliteDb) -> Self {
        Self { db }
    }
}

fn steps_of(conn: &rusqlite::Connection, id: &str) -> Result<Vec<RecoveryStep>> {
    let mut stmt = conn
        .prepare("SELECT seq, name, started_at, ended_at, outcome, detail FROM recovery_steps WHERE recovery_id = ?1 ORDER BY seq")
        .map_err(backend)?;
    let rows = stmt
        .query_map(params![id], |r| {
            Ok(RecoveryStep {
                seq: col_u32(r, 0)?,
                name: r.get(1)?,
                started_at: col_u64(r, 2)?,
                ended_at: col_opt_u64(r, 3)?,
                outcome: r.get(4)?,
                detail: r.get(5)?,
            })
        })
        .map_err(backend)?;
    rows.map(|r| r.map_err(backend)).collect()
}

type RunRow = (String, String, String, i64, Option<i64>, Option<String>);

fn run_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<RunRow> {
    Ok((
        r.get(0)?,
        r.get(1)?,
        r.get(2)?,
        r.get(3)?,
        r.get(4)?,
        r.get(5)?,
    ))
}

fn run_from(row: RunRow, steps: Vec<RecoveryStep>) -> Result<RecoveryRecord> {
    Ok(RecoveryRecord {
        recovery_id: row.0,
        repo_id: RepoId::new(row.1),
        actor: row.2,
        started_at: from_db(row.3)?,
        ended_at: row.4.map(from_db).transpose()?,
        outcome: row.5,
        steps,
    })
}

const SELECT_RUN: &str =
    "SELECT recovery_id, repo_id, actor, started_at, ended_at, outcome FROM recoveries";

impl RecoveryStore for SqliteRecoveries {
    fn begin(&self, id: &str, repo: &RepoId, actor: &str, now: u64) -> Result<()> {
        self.db
            .lock()?
            .execute(
                "INSERT INTO recoveries (recovery_id, repo_id, actor, started_at) VALUES (?1,?2,?3,?4)",
                params![id, repo.as_str(), actor, to_db(now)?],
            )
            .map(drop)
            .map_err(|e| match e {
                rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation => {
                    StoreError::Conflict(Rule::RecoveryId)
                }
                other => backend(other),
            })
    }

    fn begin_step(&self, id: &str, seq: u32, name: &str, now: u64) -> Result<()> {
        let conn = self.db.lock()?;
        let known: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM recoveries WHERE recovery_id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()
            .map_err(backend)?;
        if known.is_none() {
            return Err(StoreError::NotFound);
        }
        conn.execute(
            "INSERT INTO recovery_steps (recovery_id, seq, name, started_at) VALUES (?1,?2,?3,?4)",
            params![id, i64::from(seq), name, to_db(now)?],
        )
        .map(drop)
        .map_err(|e| match e {
            rusqlite::Error::SqliteFailure(f, _)
                if f.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                StoreError::Conflict(Rule::StepNumber)
            }
            other => backend(other),
        })
    }

    fn end_step(&self, id: &str, seq: u32, outcome: &str, detail: &str, now: u64) -> Result<()> {
        let n = self
            .db
            .lock()?
            .execute(
                "UPDATE recovery_steps SET ended_at = ?3, outcome = ?4, detail = ?5 WHERE recovery_id = ?1 AND seq = ?2",
                params![id, i64::from(seq), to_db(now)?, outcome, bounded(detail)],
            )
            .map_err(backend)?;
        if n == 1 {
            Ok(())
        } else {
            Err(StoreError::NotFound)
        }
    }

    fn end(&self, id: &str, outcome: &str, now: u64) -> Result<()> {
        let n = self
            .db
            .lock()?
            .execute(
                "UPDATE recoveries SET ended_at = ?2, outcome = ?3 WHERE recovery_id = ?1",
                params![id, to_db(now)?, outcome],
            )
            .map_err(backend)?;
        if n == 1 {
            Ok(())
        } else {
            Err(StoreError::NotFound)
        }
    }

    fn get(&self, id: &str) -> Result<Option<RecoveryRecord>> {
        // **One snapshot** (RFC 016 Amendment 1 R-2): the run and its steps are read in one read transaction, so a writer that is adding steps
        // is seen as of one moment, never between the two reads.
        let mut conn = self.db.lock()?;
        let tx = conn.transaction().map_err(backend)?;
        let row = tx
            .query_row(
                &format!("{SELECT_RUN} WHERE recovery_id = ?1"),
                params![id],
                run_row,
            )
            .optional()
            .map_err(backend)?;
        row.map(|row| {
            let steps = steps_of(&tx, &row.0)?;
            run_from(row, steps)
        })
        .transpose()
    }

    fn recent(&self, repo: &RepoId, limit: usize) -> Result<Vec<RecoveryRecord>> {
        // One read transaction, **two queries**: the runs, and the steps of all of them (not one query per run), as of one moment.
        let limit = to_db(limit as u64)?;
        let mut conn = self.db.lock()?;
        let tx = conn.transaction().map_err(backend)?;
        let runs: Vec<RunRow> = {
            let mut stmt = tx
                .prepare(&format!("{SELECT_RUN} WHERE repo_id = ?1 ORDER BY started_at DESC, recovery_id DESC LIMIT ?2"))
                .map_err(backend)?;
            stmt.query_map(params![repo.as_str(), limit], run_row)
                .map_err(backend)?
                .collect::<std::result::Result<_, _>>()
                .map_err(backend)?
        };
        let mut steps: std::collections::HashMap<String, Vec<RecoveryStep>> =
            std::collections::HashMap::new();
        {
            let mut stmt = tx
                .prepare(
                    "SELECT recovery_id, seq, name, started_at, ended_at, outcome, detail FROM recovery_steps \
                     WHERE recovery_id IN (SELECT recovery_id FROM recoveries WHERE repo_id = ?1 \
                     ORDER BY started_at DESC, recovery_id DESC LIMIT ?2) ORDER BY recovery_id, seq",
                )
                .map_err(backend)?;
            let rows = stmt
                .query_map(params![repo.as_str(), limit], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        RecoveryStep {
                            seq: col_u32(r, 1)?,
                            name: r.get(2)?,
                            started_at: col_u64(r, 3)?,
                            ended_at: col_opt_u64(r, 4)?,
                            outcome: r.get(5)?,
                            detail: r.get(6)?,
                        },
                    ))
                })
                .map_err(backend)?;
            for row in rows {
                let (id, step) = row.map_err(backend)?;
                steps.entry(id).or_default().push(step);
            }
        }
        runs.into_iter()
            .map(|row| {
                let own = steps.remove(&row.0).unwrap_or_default();
                run_from(row, own)
            })
            .collect()
    }
}
