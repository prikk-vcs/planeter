//! The durable record of who holds a repository's exclusive lease (RFC 004 D-7).
//!
//! The lease itself lives in `planeter-core` and in memory. What survives a restart is this **record**: one row
//! per holder of an `X` or `W` lease, written when the lease is granted and removed when it is released. After a
//! crash the rows of the dead process are still here, so recovery (RFC 004 part 4) can see that a holder died and
//! what it was doing. A row is told apart from a live one by its **boot id**, a random value each server process
//! picks at start: a row whose boot id is not the current one belongs to a process that no longer exists.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::model::RepoId;
use crate::store::{Result, StoreError};

/// One holder of an exclusive lease.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HolderRecord {
    pub repo_id: RepoId,
    /// `"X"` (export) or `"W"` (write).
    pub class: String,
    /// What the holder is doing (`"sync accept"`, `"archive export"`, …): a short label, never user input.
    pub operation: String,
    /// Unique per grant.
    pub holder_id: String,
    /// The server process that granted it.
    pub boot_id: String,
    /// Unix seconds at the grant.
    pub since_unix: u64,
}

/// Where holder records are kept. Implementations must be safe to share across threads.
pub trait LeaseRecordStore: Send + Sync {
    /// Record a grant.
    fn record(&self, holder: &HolderRecord) -> Result<()>;
    /// Remove a holder's record (a no-op if it is already gone).
    fn clear(&self, holder_id: &str) -> Result<()>;
    /// Every record, oldest first.
    fn list(&self) -> Result<Vec<HolderRecord>>;
}

/// An in-memory record store (tests, development).
#[derive(Default)]
pub struct InMemoryLeaseRecords {
    rows: Mutex<HashMap<String, HolderRecord>>,
}

impl InMemoryLeaseRecords {
    pub fn new() -> Self {
        Self::default()
    }
}

impl LeaseRecordStore for InMemoryLeaseRecords {
    fn record(&self, holder: &HolderRecord) -> Result<()> {
        self.rows
            .lock()
            .map_err(|_| StoreError::Backend("lease records lock poisoned".to_owned()))?
            .insert(holder.holder_id.clone(), holder.clone());
        Ok(())
    }

    fn clear(&self, holder_id: &str) -> Result<()> {
        self.rows
            .lock()
            .map_err(|_| StoreError::Backend("lease records lock poisoned".to_owned()))?
            .remove(holder_id);
        Ok(())
    }

    fn list(&self) -> Result<Vec<HolderRecord>> {
        let mut v: Vec<HolderRecord> = self
            .rows
            .lock()
            .map_err(|_| StoreError::Backend("lease records lock poisoned".to_owned()))?
            .values()
            .cloned()
            .collect();
        v.sort_by(|a, b| (a.since_unix, &a.holder_id).cmp(&(b.since_unix, &b.holder_id)));
        Ok(v)
    }
}
