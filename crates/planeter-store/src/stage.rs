//! Stages of a repository creation from an archive (RFC 004 part 7, T3/T4).
//!
//! A creator uploads a maintainer's archive; the forge verifies it and keeps it, for a day, as a **stage**: the record
//! here, and the archive file in a working area outside every repository. The record is what makes the limits
//! (at most N stages per principal, a total byte budget) and the two rules of the confirmation (only the principal who
//! staged it, once at a time) *atomic*: each is one transaction, never a read followed by a write.
//!
//! A stage is `staged` until a confirmation **claims** it (`confirming`); a confirmation that succeeds removes it, one
//! that fails releases it for another try, and a stage a killed server left `confirming` is removed at the next start
//! together with the repository it was creating.

use crate::model::{Owner, ProposalPolicy, Visibility};
use crate::store::{Result, StoreError};

/// Where a stage is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageState {
    /// Verified and waiting for the creator's confirmation.
    Staged,
    /// A confirmation has claimed it and is running.
    Confirming,
}

impl StageState {
    pub fn as_str(self) -> &'static str {
        match self {
            StageState::Staged => "staged",
            StageState::Confirming => "confirming",
        }
    }

    pub fn parse(text: &str) -> Result<Self> {
        match text {
            "staged" => Ok(StageState::Staged),
            "confirming" => Ok(StageState::Confirming),
            other => Err(StoreError::Backend(format!("bad stage state {other:?}"))),
        }
    }
}

/// One stage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageRecord {
    pub stage_id: String,
    /// The principal who staged it (a user id): the only one who may confirm it.
    pub principal: String,
    pub owner: Owner,
    pub name: String,
    pub visibility: Visibility,
    pub proposals: ProposalPolicy,
    /// SHA-256 of the staged archive, 64 lowercase hexadecimal characters (the confirmation checks the file against it).
    pub archive_digest: String,
    pub archive_bytes: u64,
    pub created_at: u64,
    pub expires_at: u64,
    pub state: StageState,
    /// What the verification found, as the transport wrote it (JSON): the carried keys, the refs, the counts. Opaque here.
    pub report: String,
}

/// The limits a new stage must fit under (decided atomically with the insert).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StageLimits {
    /// The most stages one principal may hold at once.
    pub per_principal: u32,
    /// The most archive bytes all stages may hold together.
    pub total_bytes: u64,
}

/// Why a stage was not kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageRefusal {
    /// The principal already holds [`StageLimits::per_principal`] stages.
    TooManyForPrincipal { limit: u32 },
    /// The stages would hold more than [`StageLimits::total_bytes`].
    BudgetExceeded { limit: u64 },
    /// A stage with this id exists (a bug or a collision of random ids).
    IdTaken,
}

/// The answer of [`StageStore::put`]: **one flat enum** (RFC 016 Amendment 1 R-1; a nested `Result` is two kinds of "no" for one question).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Put {
    /// The stage is kept.
    Kept,
    /// The principal already holds [`StageLimits::per_principal`] stages.
    TooManyForPrincipal { limit: u32 },
    /// The stages would hold more than [`StageLimits::total_bytes`].
    BudgetExceeded { limit: u64 },
    /// A stage with this id exists (a bug or a collision of random ids).
    IdTaken,
}

impl Put {
    /// The refusal this answer is, if it is one (what a caller's own error carries).
    pub fn refusal(self) -> Option<StageRefusal> {
        match self {
            Put::Kept => None,
            Put::TooManyForPrincipal { limit } => Some(StageRefusal::TooManyForPrincipal { limit }),
            Put::BudgetExceeded { limit } => Some(StageRefusal::BudgetExceeded { limit }),
            Put::IdTaken => Some(StageRefusal::IdTaken),
        }
    }
}

impl From<StageRefusal> for Put {
    fn from(r: StageRefusal) -> Self {
        match r {
            StageRefusal::TooManyForPrincipal { limit } => Put::TooManyForPrincipal { limit },
            StageRefusal::BudgetExceeded { limit } => Put::BudgetExceeded { limit },
            StageRefusal::IdTaken => Put::IdTaken,
        }
    }
}

/// The answer of [`StageStore::claim`]: **one flat enum**.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Claim {
    /// The stage is `confirming` now, and this caller's: the record as it was claimed.
    Claimed(StageRecord),
    /// There is no such stage, or it is not this principal's: the two are not told apart.
    NotFound,
    /// Its day is over.
    Expired,
    /// A confirmation is running on it (a claim that lost to another's is this answer).
    InUse,
}

impl Claim {
    /// The record, if the stage was claimed.
    pub fn claimed(self) -> Option<StageRecord> {
        match self {
            Claim::Claimed(r) => Some(r),
            _ => None,
        }
    }
}

/// Persistence of [`StageRecord`]s.
pub trait StageStore: Send + Sync {
    /// Keep a new stage if it fits under `limits` (counting the rows now stored); **the check and the insert are one step** (one
    /// transaction that takes the write lock first), so of several callers racing for the last place of a principal, or for the last of the
    /// byte budget, exactly the ones that fit are [`Put::Kept`] and the others are told which limit they met. A record whose id exists is
    /// [`Put::IdTaken`], and nothing is written. The limits are those of this call, not stored.
    fn put(&self, record: StageRecord, limits: StageLimits) -> Result<Put>;

    /// The stage, whoever it belongs to (the caller compares the principal).
    fn get(&self, stage_id: &str) -> Result<Option<StageRecord>>;

    /// `staged` → `confirming`, for `principal`, at `now`: **one winner among concurrent callers**, the others [`Claim::InUse`]. A stage that
    /// does not exist or is another principal's is [`Claim::NotFound`]; one whose `expires_at` is at or before `now` is [`Claim::Expired`]
    /// (and is not claimed).
    fn claim(&self, stage_id: &str, principal: &str, now: u64) -> Result<Claim>;

    /// `confirming` → `staged` (a confirmation that failed in a way the creator may try again).
    fn release(&self, stage_id: &str) -> Result<()>;

    /// Remove the record (its file is the caller's to remove).
    fn remove(&self, stage_id: &str) -> Result<()>;

    /// The `staged` stages whose time is over at `now`, in stage-id order.
    fn expired(&self, now: u64) -> Result<Vec<StageRecord>>;

    /// Remove the record **only if it is still `staged` and its time is over at `now`** (`expires_at <= now`), in one step: `true` when this call
    /// removed it, `false` when there was nothing to remove (it is gone, it is not expired, or a confirmation has claimed it). RFC 016
    /// Amendment 1 R-2: the sweep lists the expired stages and then removes each by this, so a stage claimed between the list and the removal is
    /// never removed from under its confirmation; of a claim and a removal racing at the edge of the expiry exactly one wins. The record is removed
    /// **before** the stage's files are (the files of a record that is gone are an orphan the start-up sweep removes; the files of a record that
    /// is kept are a stage that cannot be confirmed).
    fn remove_if_expired(&self, stage_id: &str, now: u64) -> Result<bool>;

    /// Every stage, in stage-id order.
    fn all(&self) -> Result<Vec<StageRecord>>;
}

pub fn refusal(
    rows: &[StageRecord],
    new: &StageRecord,
    limits: StageLimits,
) -> Option<StageRefusal> {
    if rows.iter().any(|r| r.stage_id == new.stage_id) {
        return Some(StageRefusal::IdTaken);
    }
    let mine = rows.iter().filter(|r| r.principal == new.principal).count();
    if mine as u64 >= u64::from(limits.per_principal) {
        return Some(StageRefusal::TooManyForPrincipal {
            limit: limits.per_principal,
        });
    }
    let held: u64 = rows.iter().map(|r| r.archive_bytes).sum();
    if held.saturating_add(new.archive_bytes) > limits.total_bytes {
        return Some(StageRefusal::BudgetExceeded {
            limit: limits.total_bytes,
        });
    }
    None
}
