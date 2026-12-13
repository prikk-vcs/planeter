//! The SQLite revision counters, moved whole from `planeter-store::revision` (RFC 016 step C): the same schema, statements and pragmas.

use rusqlite::params;

use crate::sqlite::{SqliteDb, backend};
use planeter_store::store::Result;
use planeter_store::{RepoId, RevisionStore};

/// Counters in the shared SQLite database.
#[derive(Clone)]
pub struct SqliteRevisions {
    db: SqliteDb,
}

const REVISION_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS repo_revisions (
    repo_id  TEXT PRIMARY KEY,
    revision INTEGER NOT NULL
);
";

impl SqliteRevisions {
    /// Open over `db`, creating the table if it is not there.
    pub fn new(db: SqliteDb) -> Result<Self> {
        db.apply_schema(REVISION_SCHEMA)?;
        Ok(Self { db })
    }

    /// **Without its schema step**: the store a caller has not opened ([`crate::Stores::open_core`]): over a private empty database, so that
    /// every call of it fails at once ("no such table") and none can read or write the real file.
    pub(crate) fn attach(db: SqliteDb) -> Self {
        Self { db }
    }
}

impl RevisionStore for SqliteRevisions {
    fn get(&self, repo_id: &RepoId) -> Result<u64> {
        let conn = self.db.lock()?;
        let mut stmt = conn
            .prepare("SELECT revision FROM repo_revisions WHERE repo_id = ?1")
            .map_err(backend)?;
        let mut rows = stmt.query(params![repo_id.as_str()]).map_err(backend)?;
        match rows.next().map_err(backend)? {
            Some(r) => Ok(u64::try_from(r.get::<_, i64>(0).map_err(backend)?).unwrap_or(0)),
            None => Ok(0),
        }
    }

    fn bump(&self, repo_id: &RepoId) -> Result<u64> {
        let conn = self.db.lock()?;
        // One statement: an upsert that adds one, so two bumps never read the same value.
        conn.execute(
            "INSERT INTO repo_revisions (repo_id, revision) VALUES (?1, 1) \
             ON CONFLICT(repo_id) DO UPDATE SET revision = revision + 1",
            params![repo_id.as_str()],
        )
        .map_err(backend)?;
        let n: i64 = conn
            .query_row(
                "SELECT revision FROM repo_revisions WHERE repo_id = ?1",
                params![repo_id.as_str()],
                |r| r.get(0),
            )
            .map_err(backend)?;
        Ok(u64::try_from(n).unwrap_or(0))
    }
}
