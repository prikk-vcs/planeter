//! The SQLite lease-holder records, moved whole from `planeter-store::lease` (RFC 016 step C): the same schema, statements and pragmas.

use rusqlite::params;

use crate::sqlite::{SqliteDb, backend};
use planeter_store::store::Result;
use planeter_store::{HolderRecord, LeaseRecordStore, RepoId};

/// Holder records in the shared SQLite database.
#[derive(Clone)]
pub struct SqliteLeaseRecords {
    db: SqliteDb,
}

const LEASE_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS lease_holders (
    holder_id  TEXT PRIMARY KEY,
    repo_id    TEXT NOT NULL,
    class      TEXT NOT NULL,        -- 'X' | 'W'
    operation  TEXT NOT NULL,
    boot_id    TEXT NOT NULL,
    since_unix INTEGER NOT NULL
);
";

impl SqliteLeaseRecords {
    /// Open over `db`, creating the table if it is not there.
    pub fn new(db: SqliteDb) -> Result<Self> {
        db.apply_schema(LEASE_SCHEMA)?;
        Ok(Self { db })
    }

    /// **Without its schema step**: the store a caller has not opened ([`crate::Stores::open_core`]): over a private empty database, so that
    /// every call of it fails at once ("no such table") and none can read or write the real file.
    pub(crate) fn attach(db: SqliteDb) -> Self {
        Self { db }
    }
}

impl LeaseRecordStore for SqliteLeaseRecords {
    fn record(&self, h: &HolderRecord) -> Result<()> {
        self.db
            .lock()?
            .execute(
                "INSERT OR REPLACE INTO lease_holders (holder_id, repo_id, class, operation, boot_id, since_unix) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    h.holder_id,
                    h.repo_id.as_str(),
                    h.class,
                    h.operation,
                    h.boot_id,
                    i64::try_from(h.since_unix).unwrap_or(i64::MAX)
                ],
            )
            .map_err(backend)?;
        Ok(())
    }

    fn clear(&self, holder_id: &str) -> Result<()> {
        self.db
            .lock()?
            .execute(
                "DELETE FROM lease_holders WHERE holder_id = ?1",
                params![holder_id],
            )
            .map_err(backend)?;
        Ok(())
    }

    fn list(&self) -> Result<Vec<HolderRecord>> {
        let conn = self.db.lock()?;
        let mut stmt = conn
            .prepare(
                "SELECT holder_id, repo_id, class, operation, boot_id, since_unix FROM lease_holders \
                 ORDER BY since_unix, holder_id",
            )
            .map_err(backend)?;
        let rows = stmt
            .query_map([], |r| {
                Ok(HolderRecord {
                    holder_id: r.get(0)?,
                    repo_id: RepoId::new(r.get::<_, String>(1)?),
                    class: r.get(2)?,
                    operation: r.get(3)?,
                    boot_id: r.get(4)?,
                    since_unix: u64::try_from(r.get::<_, i64>(5)?).unwrap_or(0),
                })
            })
            .map_err(backend)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(backend)?);
        }
        Ok(out)
    }
}
