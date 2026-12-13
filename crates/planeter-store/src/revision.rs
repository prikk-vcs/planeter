//! The per-repository **revision counter** (RFC 004 D-2): a number planeter bumps, under the repository's W lease,
//! every time a write to the repository completes. It is the primary signal of the transport's state fingerprint
//! (the cache key of a fetch and its `ETag`); the transport also cross-checks the repository's files, so an
//! out-of-band write invalidates the cache too. A repository that has never been written has revision 0.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::model::RepoId;
use crate::store::{Result, StoreError};

/// Where revision counters are kept. Implementations must be safe to share across threads.
pub trait RevisionStore: Send + Sync {
    /// The repository's current revision (0 if it has none yet).
    fn get(&self, repo_id: &RepoId) -> Result<u64>;
    /// Add one to the repository's revision and return the new value.
    fn bump(&self, repo_id: &RepoId) -> Result<u64>;
}

/// In-memory counters (tests, development).
#[derive(Default)]
pub struct InMemoryRevisions {
    counters: Mutex<HashMap<String, u64>>,
}

impl InMemoryRevisions {
    pub fn new() -> Self {
        Self::default()
    }
}

impl RevisionStore for InMemoryRevisions {
    fn get(&self, repo_id: &RepoId) -> Result<u64> {
        Ok(*self
            .counters
            .lock()
            .map_err(|_| StoreError::Backend("revisions lock poisoned".to_owned()))?
            .get(repo_id.as_str())
            .unwrap_or(&0))
    }

    fn bump(&self, repo_id: &RepoId) -> Result<u64> {
        let mut m = self
            .counters
            .lock()
            .map_err(|_| StoreError::Backend("revisions lock poisoned".to_owned()))?;
        let n = m.entry(repo_id.as_str().to_owned()).or_insert(0);
        *n += 1;
        Ok(*n)
    }
}
