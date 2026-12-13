//! The recovery records (RFC 004 part 4, T1): one row per run of the recovery procedure, one row per step, written
//! **before** a step that changes something is taken and completed after it, so a record that has a step without an
//! end shows exactly where a procedure that was itself interrupted stopped.
//!
//! The text of each prikk call is kept (bounded to [`DETAIL_MAX_BYTES`] a step) because recovery removes locks of the
//! storage engine, and every removal must be justified by evidence the record shows.

use std::collections::BTreeMap;
use std::sync::Mutex;

use crate::model::RepoId;
use crate::store::{Result, StoreError};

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
    /// Write a step **before** it is taken. [`StoreError::Conflict`] if `seq` is used.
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
    /// The repository's runs, newest first, with their steps.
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

// ------------------------------------------------------------------------------------------------ in memory

/// An in-memory [`RecoveryStore`] (tests, development).
#[derive(Default)]
pub struct InMemoryRecoveries {
    runs: Mutex<BTreeMap<String, RecoveryRecord>>,
}

impl InMemoryRecoveries {
    pub fn new() -> Self {
        Self::default()
    }
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, BTreeMap<String, RecoveryRecord>>> {
        self.runs
            .lock()
            .map_err(|_| StoreError::Backend("recoveries lock poisoned".to_owned()))
    }
}

impl RecoveryStore for InMemoryRecoveries {
    fn begin(&self, id: &str, repo: &RepoId, actor: &str, now: u64) -> Result<()> {
        let mut m = self.lock()?;
        if m.contains_key(id) {
            return Err(StoreError::Conflict("recovery id".to_owned()));
        }
        m.insert(
            id.to_owned(),
            RecoveryRecord {
                recovery_id: id.to_owned(),
                repo_id: repo.clone(),
                actor: actor.to_owned(),
                started_at: now,
                ended_at: None,
                outcome: None,
                steps: Vec::new(),
            },
        );
        Ok(())
    }

    fn begin_step(&self, id: &str, seq: u32, name: &str, now: u64) -> Result<()> {
        let mut m = self.lock()?;
        let run = m.get_mut(id).ok_or(StoreError::NotFound)?;
        if run.steps.iter().any(|s| s.seq == seq) {
            return Err(StoreError::Conflict("step number".to_owned()));
        }
        run.steps.push(RecoveryStep {
            seq,
            name: name.to_owned(),
            started_at: now,
            ended_at: None,
            outcome: None,
            detail: String::new(),
        });
        Ok(())
    }

    fn end_step(&self, id: &str, seq: u32, outcome: &str, detail: &str, now: u64) -> Result<()> {
        let mut m = self.lock()?;
        let run = m.get_mut(id).ok_or(StoreError::NotFound)?;
        let step = run
            .steps
            .iter_mut()
            .find(|s| s.seq == seq)
            .ok_or(StoreError::NotFound)?;
        step.ended_at = Some(now);
        step.outcome = Some(outcome.to_owned());
        step.detail = bounded(detail);
        Ok(())
    }

    fn end(&self, id: &str, outcome: &str, now: u64) -> Result<()> {
        let mut m = self.lock()?;
        let run = m.get_mut(id).ok_or(StoreError::NotFound)?;
        run.ended_at = Some(now);
        run.outcome = Some(outcome.to_owned());
        Ok(())
    }

    fn get(&self, id: &str) -> Result<Option<RecoveryRecord>> {
        Ok(self.lock()?.get(id).cloned().map(sorted))
    }

    fn recent(&self, repo: &RepoId, limit: usize) -> Result<Vec<RecoveryRecord>> {
        let mut v: Vec<RecoveryRecord> = self
            .lock()?
            .values()
            .filter(|r| &r.repo_id == repo)
            .cloned()
            .map(sorted)
            .collect();
        v.sort_by(|a, b| (b.started_at, &b.recovery_id).cmp(&(a.started_at, &a.recovery_id)));
        v.truncate(limit);
        Ok(v)
    }
}

fn sorted(mut r: RecoveryRecord) -> RecoveryRecord {
    r.steps.sort_by_key(|s| s.seq);
    r
}
