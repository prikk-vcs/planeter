//! The recovery records (RFC 004 part 4, T1): one row per run of the recovery procedure, one row per step, written
//! **before** a step that changes something is taken and completed after it, so a record that has a step without an
//! end shows exactly where a procedure that was itself interrupted stopped.
//!
//! The text of each prikk call is kept (bounded to [`DETAIL_MAX_BYTES`] a step) because recovery removes locks of the
//! storage engine, and every removal must be justified by evidence the record shows.

use crate::model::RepoId;
use crate::store::Result;

/// The most bytes of prikk's text one step keeps.
pub const DETAIL_MAX_BYTES: usize = 64 * 1024;

/// One step of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryStep {
    pub seq: u32,
    /// A stable name (`witnesses`, `lease`, `doctor`, `unlock-list`, `unlock-force`, `repair`, `verify`,
    /// `clear-records`, `clear-flag`, `abandon-intent`, …).
    pub name: String,
    pub started_at: u64,
    pub ended_at: Option<u64>,
    /// `ok`, `stopped`, `skipped`, … while unfinished: `None`.
    pub outcome: Option<String>,
    /// What was done and what prikk said, verbatim (bounded).
    pub detail: String,
}

/// One run of the procedure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryRecord {
    pub recovery_id: String,
    pub repo_id: RepoId,
    /// A user id, or `automatic`.
    pub actor: String,
    pub started_at: u64,
    pub ended_at: Option<u64>,
    /// `recovered`, `stopped`, `not_now`, `nothing_to_do`; `None` while it runs (or if the server died in it).
    pub outcome: Option<String>,
    pub steps: Vec<RecoveryStep>,
}

/// Where recovery records are kept.
pub trait RecoveryStore: Send + Sync {
    fn begin(&self, recovery_id: &str, repo_id: &RepoId, actor: &str, now: u64) -> Result<()>;
    /// Write a step **before** it is taken. `StoreError::Conflict` if `seq` is used.
    fn begin_step(&self, recovery_id: &str, seq: u32, name: &str, now: u64) -> Result<()>;
    fn end_step(
        &self,
        recovery_id: &str,
        seq: u32,
        outcome: &str,
        detail: &str,
        now: u64,
    ) -> Result<()>;
    fn end(&self, recovery_id: &str, outcome: &str, now: u64) -> Result<()>;
    fn get(&self, recovery_id: &str) -> Result<Option<RecoveryRecord>>;
    /// The repository's runs, newest first (by `started_at`, then recovery id, the greater first), at most `limit`, each with its steps in `seq` order; **one snapshot**: the runs and all their steps as of one moment. `get` is the same for one run.
    fn recent(&self, repo_id: &RepoId, limit: usize) -> Result<Vec<RecoveryRecord>>;
}

pub fn bounded(detail: &str) -> String {
    if detail.len() <= DETAIL_MAX_BYTES {
        return detail.to_owned();
    }
    let mut end = DETAIL_MAX_BYTES;
    while !detail.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}… [{} bytes more]", &detail[..end], detail.len() - end)
}
