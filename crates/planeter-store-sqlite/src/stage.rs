//! The SQLite stage store, moved whole from `planeter-store::stage` (RFC 016 step C): the same schema, statements and pragmas.

use rusqlite::{OptionalExtension, params};

use crate::ints::{from_db, to_db};
use crate::sqlite::{SqliteDb, backend};
use planeter_store::stage::refusal;
use planeter_store::store::Result;
use planeter_store::{
    Claim, Owner, ProposalPolicy, Put, StageLimits, StageRecord, StageState, StageStore,
    StoreError, Visibility,
};

// ---------------------------------------------------------------------------------------------------- SQLite

/// The stage table. Applied by [`SqliteStageStore::new`].
pub const STAGE_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS repo_stages (
    stage_id       TEXT PRIMARY KEY,
    principal      TEXT NOT NULL,
    owner_kind     TEXT NOT NULL CHECK (owner_kind IN ('user', 'org')),
    owner          TEXT NOT NULL,
    name           TEXT NOT NULL,
    visibility     TEXT NOT NULL CHECK (visibility IN ('public', 'internal', 'private')),
    proposals      TEXT NOT NULL CHECK (proposals IN ('members', 'any-authenticated')),
    archive_digest TEXT NOT NULL,
    archive_bytes  INTEGER NOT NULL CHECK (archive_bytes >= 0),
    created_at     INTEGER NOT NULL,
    expires_at     INTEGER NOT NULL,
    state          TEXT NOT NULL CHECK (state IN ('staged', 'confirming')),
    report         TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS repo_stages_by_principal ON repo_stages (principal);
";

/// [`StageStore`] over SQLite.
#[derive(Clone)]
pub struct SqliteStageStore {
    db: SqliteDb,
}

type Row = (
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    i64,
    i64,
    i64,
    String,
    String,
);

const COLUMNS: &str = "stage_id, principal, owner_kind, owner, name, visibility, proposals, archive_digest, \
                       archive_bytes, created_at, expires_at, state, report";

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
    ))
}

fn decode(row: Row) -> Result<StageRecord> {
    let (
        stage_id,
        principal,
        kind,
        owner,
        name,
        vis,
        proposals,
        digest,
        bytes,
        created,
        expires,
        state,
        report,
    ) = row;
    Ok(StageRecord {
        stage_id,
        principal,
        owner: match kind.as_str() {
            "user" => Owner::User(owner),
            "org" => Owner::Org(owner),
            other => return Err(StoreError::Backend(format!("bad owner_kind {other:?}"))),
        },
        name,
        visibility: match vis.as_str() {
            "public" => Visibility::Public,
            "internal" => Visibility::Internal,
            "private" => Visibility::Private,
            other => return Err(StoreError::Backend(format!("bad visibility {other:?}"))),
        },
        proposals: ProposalPolicy::parse(&proposals)
            .map_err(|e| StoreError::Backend(e.to_string()))?,
        archive_digest: digest,
        archive_bytes: from_db(bytes)?,
        created_at: from_db(created)?,
        expires_at: from_db(expires)?,
        state: StageState::parse(&state)?,
        report,
    })
}

impl SqliteStageStore {
    /// Open the store on `db`, creating its table.
    pub fn new(db: SqliteDb) -> Result<Self> {
        db.apply_schema(STAGE_SCHEMA)?;
        Ok(Self { db })
    }

    /// **Without its schema step**: the store a caller has not opened ([`crate::Stores::open_core`]): over a private empty database, so that
    /// every call of it fails at once ("no such table") and none can read or write the real file.
    pub(crate) fn attach(db: SqliteDb) -> Self {
        Self { db }
    }

    fn query(&self, sql: &str, args: &[&dyn rusqlite::ToSql]) -> Result<Vec<StageRecord>> {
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

impl StageStore for SqliteStageStore {
    fn put(&self, record: StageRecord, limits: StageLimits) -> Result<Put> {
        let mut conn = self.db.lock()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(backend)?;
        let existing: Vec<StageRecord> = {
            let mut stmt = tx
                .prepare(&format!("SELECT {COLUMNS} FROM repo_stages"))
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
        let (kind, handle) = match &record.owner {
            Owner::User(h) => ("user", h.as_str()),
            Owner::Org(h) => ("org", h.as_str()),
        };
        tx.execute(
            &format!("INSERT INTO repo_stages ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)"),
            params![
                record.stage_id,
                record.principal,
                kind,
                handle,
                record.name,
                match record.visibility {
                    Visibility::Public => "public",
                    Visibility::Internal => "internal",
                    Visibility::Private => "private",
                },
                record.proposals.as_str(),
                record.archive_digest,
                to_db(record.archive_bytes)?,
                to_db(record.created_at)?,
                to_db(record.expires_at)?,
                record.state.as_str(),
                record.report,
            ],
        )
        .map_err(backend)?;
        tx.commit().map_err(backend)?;
        Ok(Put::Kept)
    }

    fn get(&self, stage_id: &str) -> Result<Option<StageRecord>> {
        Ok(self
            .query(
                &format!("SELECT {COLUMNS} FROM repo_stages WHERE stage_id = ?1"),
                &[&stage_id],
            )?
            .into_iter()
            .next())
    }

    fn claim(&self, stage_id: &str, principal: &str, now: u64) -> Result<Claim> {
        let mut conn = self.db.lock()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(backend)?;
        let row = tx
            .query_row(
                &format!(
                    "SELECT {COLUMNS} FROM repo_stages WHERE stage_id = ?1 AND principal = ?2"
                ),
                params![stage_id, principal],
                read_row,
            )
            .optional()
            .map_err(backend)?;
        let Some(row) = row else {
            return Ok(Claim::NotFound);
        };
        let mut record = decode(row)?;
        if record.state == StageState::Confirming {
            return Ok(Claim::InUse);
        }
        if record.expires_at <= now {
            return Ok(Claim::Expired);
        }
        // The row count is the answer (RFC 016 Amendment 1 R-2): a claim whose update changed no row did not claim, whatever it read.
        let changed = tx
            .execute(
                "UPDATE repo_stages SET state = 'confirming' WHERE stage_id = ?1 AND state = 'staged'",
                params![stage_id],
            )
            .map_err(backend)?;
        if changed != 1 {
            return Ok(Claim::InUse);
        }
        tx.commit().map_err(backend)?;
        record.state = StageState::Confirming;
        Ok(Claim::Claimed(record))
    }

    fn remove_if_expired(&self, stage_id: &str, now: u64) -> Result<bool> {
        // One statement, and its own answer: the record goes only if it is still `staged` and its time is over, and the row count says whether
        // this call removed it (a claim that came first left it `confirming`, and nothing is removed).
        let n = self
            .db
            .lock()?
            .execute(
                "DELETE FROM repo_stages WHERE stage_id = ?1 AND state = 'staged' AND expires_at <= ?2",
                params![stage_id, to_db(now)?],
            )
            .map_err(backend)?;
        Ok(n == 1)
    }

    fn release(&self, stage_id: &str) -> Result<()> {
        self.db
            .lock()?
            .execute(
                "UPDATE repo_stages SET state = 'staged' WHERE stage_id = ?1",
                params![stage_id],
            )
            .map_err(backend)?;
        Ok(())
    }

    fn remove(&self, stage_id: &str) -> Result<()> {
        self.db
            .lock()?
            .execute(
                "DELETE FROM repo_stages WHERE stage_id = ?1",
                params![stage_id],
            )
            .map_err(backend)?;
        Ok(())
    }

    fn expired(&self, now: u64) -> Result<Vec<StageRecord>> {
        let now = to_db(now)?;
        self.query(
            &format!(
                "SELECT {COLUMNS} FROM repo_stages WHERE state = 'staged' AND expires_at <= ?1 ORDER BY stage_id"
            ),
            &[&now],
        )
    }

    fn all(&self) -> Result<Vec<StageRecord>> {
        self.query(
            &format!("SELECT {COLUMNS} FROM repo_stages ORDER BY stage_id"),
            &[],
        )
    }
}
