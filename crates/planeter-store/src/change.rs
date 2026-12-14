//! The records behind a proposed change (RFC 005 D-1…D-3, D-6, D-9) and the intent journal (RFC 004 D-3, D-6):
//! **changes**, their immutable **revisions**, the **intents** that make a revision derivable after a killed accept,
//! the per-repository **needs-recovery** flag, and the **usage queries** the quotas are computed from.
//!
//! Plain data and one trait, [`ChangeStore`], with its SQLite implementation in `planeter-store-sqlite`. **No history is copied** (NG-6): only ids. Nothing here calls prikk.
//!
//! # How the lists are stored, and why
//!
//! * **Patch ids and claim ids** (`pending_before`, `added_patch_ids`, `declared_patch_ids`, `claim_ids`) are
//!   64-character lowercase hexadecimal ids, packed into a **BLOB of 32 raw bytes each**: half the size of their
//!   text, order preserved, and a malformed id is refused at the door ([`StoreError::Invalid`]). `pending_before` can
//!   be large — an accept is bounded at 20,000 objects (RFC 004 D-5), so an intent's list is at most
//!   20,000 × 32 B = **640,000 bytes**; the row is written once (the first attempt's list is never overwritten).
//! * **Claim outcomes** and **author key ids** are short, heterogeneous lists (`ed25519-…` is not hex): JSON text.
//!
//! # The rules the store itself enforces
//!
//! `state` is one of three words (a CHECK constraint); `UNIQUE(change_id, seq)`; `UNIQUE(repo_id, artifact_digest)`
//! (an identical artifact is one revision); at most **one open intent per (repository, artifact)**; a change leaves
//! `open` once and never returns; and [`ChangeStore::record_revision`] inserts the revision (and the
//! change, if the push opened one) and closes the intent in **one transaction**: any failure leaves the intent
//! `open` and nothing else written.
//!
//! # Whole operations (RFC 016 Amendment 1 §2.2, R-1, R-2)
//!
//! **A check and the act that relies on it are one operation.** [`ChangeStore::leave_open`] moves a proposal only if it is still open
//! (and, when asked, still has the revisions the caller saw); [`ChangeStore::record_revision`] records only into a proposal that is still
//! open and gives the revision **the next number itself**; a caller that loses a race is told so by name ([`LeaveOutcome`], [`RecordOutcome`]),
//! never by an error. Each is one *immediate* transaction in the SQLite engine: of two callers (on one handle or on two connections of one
//! file) one waits for the other, and then sees what the other did.

use crate::model::RepoId;
use crate::store::{Result, StoreError};

// ------------------------------------------------------------------------------------------------ states

/// A proposal's state (RFC 005 D-2) — a *proposal* in the product's words; the code's internal name for it is *change*.
/// `landed` and `closed` are final.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeState {
    Open,
    Landed,
    Closed,
}

impl ChangeState {
    pub fn as_str(self) -> &'static str {
        match self {
            ChangeState::Open => "open",
            ChangeState::Landed => "landed",
            ChangeState::Closed => "closed",
        }
    }
    pub fn parse(s: &str) -> Result<Self> {
        match s {
            "open" => Ok(ChangeState::Open),
            "landed" => Ok(ChangeState::Landed),
            "closed" => Ok(ChangeState::Closed),
            other => Err(StoreError::Invalid(format!(
                "unknown change state {other:?}"
            ))),
        }
    }
}

/// An intent's state (RFC 004 D-3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntentState {
    Open,
    Complete,
    Abandoned,
}

impl IntentState {
    pub fn as_str(self) -> &'static str {
        match self {
            IntentState::Open => "open",
            IntentState::Complete => "complete",
            IntentState::Abandoned => "abandoned",
        }
    }
    pub fn parse(s: &str) -> Result<Self> {
        match s {
            "open" => Ok(IntentState::Open),
            "complete" => Ok(IntentState::Complete),
            "abandoned" => Ok(IntentState::Abandoned),
            other => Err(StoreError::Invalid(format!(
                "unknown intent state {other:?}"
            ))),
        }
    }
}

// ------------------------------------------------------------------------------------------------ records

/// A *proposal* in the product's words (the code's internal name is *change*; in the glossary a *change* is a recorded unit of
/// history, prikk's block). RFC 005 D-2. `description` is stored as text and rendered only through the sanitizer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeRecord {
    pub change_id: String,
    pub repo_id: RepoId,
    pub title: String,
    pub description: String,
    /// The ref name the submitter intends (advisory only).
    pub target_ref: Option<String>,
    pub state: ChangeState,
    /// Why it was closed (`closed` only).
    pub closed_reason: Option<String>,
    pub opened_by: String,
    pub opened_at: u64,
    pub updated_at: u64,
    /// When its artifacts may be reclaimed: set when the change leaves `open`.
    pub retain_until: Option<u64>,
}

/// What accept reported for one claim: its id and the outcome as prikk said it (stored, not re-asserted).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimOutcome {
    pub claim_id: String,
    pub outcome: String,
}

/// One revision of a proposal (internally a *change*): one accepted artifact. Ids only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevisionRecord {
    pub revision_id: String,
    pub change_id: String,
    pub repo_id: RepoId,
    /// 1, 2, … within the change.
    pub seq: u32,
    pub artifact_digest: String,
    pub artifact_bytes: u64,
    /// The block id the submitter says it built against (D-3); `None` records `base: none`.
    pub declared_base: Option<String>,
    pub claim_ids: Vec<String>,
    /// What this accept newly stored (pending-after minus the intent's pending-before).
    pub added_patch_ids: Vec<String>,
    /// The patch ids the submitter says its artifact contains; `None` for a push by plain prikk.
    pub declared_patch_ids: Option<Vec<String>>,
    pub claim_outcomes: Vec<ClaimOutcome>,
    pub submitter: String,
    pub author_key_ids: Vec<String>,
    pub created_at: u64,
}

/// A revision as it is **handed to the store** ([`ChangeStore::record_revision`]): a [`RevisionRecord`] **without its number**. The number is
/// assigned by the record, under the store's lock (RFC 016 Amendment 1 §2.2), so a caller has none to give.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRevision {
    pub revision_id: String,
    pub change_id: String,
    pub repo_id: RepoId,
    pub artifact_digest: String,
    pub artifact_bytes: u64,
    /// The block id the submitter says it built against (D-3); `None` records `base: none`.
    pub declared_base: Option<String>,
    pub claim_ids: Vec<String>,
    /// What this accept newly stored (pending-after minus the intent's pending-before).
    pub added_patch_ids: Vec<String>,
    /// The patch ids the submitter says its artifact contains; `None` for a push by plain prikk.
    pub declared_patch_ids: Option<Vec<String>>,
    pub claim_outcomes: Vec<ClaimOutcome>,
    pub submitter: String,
    pub author_key_ids: Vec<String>,
    pub created_at: u64,
}

impl RevisionRecord {
    /// This record as it is handed to the store: without its number (what a test that has a stored record to write again, or builds one with a
    /// number in mind, uses).
    pub fn as_new(&self) -> NewRevision {
        NewRevision {
            revision_id: self.revision_id.clone(),
            change_id: self.change_id.clone(),
            repo_id: self.repo_id.clone(),
            artifact_digest: self.artifact_digest.clone(),
            artifact_bytes: self.artifact_bytes,
            declared_base: self.declared_base.clone(),
            claim_ids: self.claim_ids.clone(),
            added_patch_ids: self.added_patch_ids.clone(),
            declared_patch_ids: self.declared_patch_ids.clone(),
            claim_outcomes: self.claim_outcomes.clone(),
            submitter: self.submitter.clone(),
            author_key_ids: self.author_key_ids.clone(),
            created_at: self.created_at,
        }
    }
}

/// A journal entry for one artifact being accepted (RFC 004 D-3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntentRecord {
    pub intent_id: String,
    pub repo_id: RepoId,
    pub artifact_digest: String,
    /// The pending patch ids **before the first attempt** — never overwritten by a retry.
    pub pending_before: Vec<String>,
    pub principal: String,
    pub started_at: u64,
    pub attempts: u32,
    pub state: IntentState,
    pub completed_at: Option<u64>,
    pub revision_id: Option<String>,
    /// The size of the artifact being accepted, written when the intent is opened. While the intent is open and has
    /// no revision, this many bytes are **owed**: the patches are in the repository and cannot be removed, and the
    /// usage queries count them (RFC 004 part 4, IS-50). Rows made before this column existed read as 0.
    pub artifact_bytes: u64,
}

/// The repository's recovery flag (RFC 004 D-6).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RepoFlags {
    pub needs_recovery: bool,
    pub reason: Option<String>,
    pub since: Option<u64>,
}

/// What the quotas are computed from (RFC 005 D-9), read straight from `changes` and `revisions`: there are no
/// separate counters, so they cannot drift.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Usage {
    /// Open changes opened by the principal in the repository.
    pub open_changes: u64,
    /// Bytes of every artifact the principal has had accepted in the repository (they stay in the store).
    pub accepted_bytes: u64,
    /// Bytes of every artifact the repository **still retains**, whoever sent it: those of its open changes and those
    /// of changes that left `open` less than their grace ago (`retain_until` not yet passed). That is what occupies
    /// the disk (RFC 005 D-9; the review of part 3a).
    pub repo_retained_bytes: u64,
}

/// A failure point the tests can arm to prove atomicity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailPoint {
    /// After the revision (and the change) were written, before the intent was closed.
    AfterRevisionInsert,
}

/// What [`ChangeStore::leave_open`] did (R-1: a refusal that two honest callers can meet is an answer).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeaveOutcome {
    /// The proposal was open (and had the revisions asked for) and is now `landed` or `closed`.
    Left,
    /// It was not open: the state the call found. (Of a close and a landing that race, this is the loser's answer.)
    NotOpen(ChangeState),
    /// There is no such proposal.
    NotFound,
    /// It is open, but has not the number of revisions the caller observed (a revision was recorded since): nothing was changed.
    RevisionsChanged,
}

/// Which proposal [`ChangeStore::record_revision`] records into.
#[derive(Debug, Clone, Copy)]
pub enum RevisionTarget<'a> {
    /// The push opens this proposal: it is inserted, open, in the same transaction (its revision is number 1).
    New(&'a ChangeRecord),
    /// The push is to an existing proposal, which must be open (`revision.change_id` names it).
    Existing,
}

/// What [`ChangeStore::record_revision`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordOutcome {
    /// The revision was written with this number and the intent is `complete`.
    Recorded { seq: u32 },
    /// The intent is not open (abandoned, or already complete): nothing was written.
    IntentNotOpen,
    /// The proposal is not open: the state found. Nothing was written, **the intent is left as it was** (the caller decides).
    ProposalNotOpen(ChangeState),
    /// There is no such intent, or no such proposal.
    NotFound,
}

// ------------------------------------------------------------------------------------------------ ids

/// Pack 64-character lowercase hex ids into 32 raw bytes each.
pub fn pack_ids(ids: &[String]) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(ids.len() * 32);
    for id in ids {
        let b = id.as_bytes();
        if b.len() != 64 || !b.iter().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(StoreError::Invalid(
                "an id is 64 lowercase hexadecimal characters".to_owned(),
            ));
        }
        for pair in b.chunks(2) {
            let hex = |c: u8| if c <= b'9' { c - b'0' } else { c - b'a' + 10 };
            out.push(hex(pair[0]) << 4 | hex(pair[1]));
        }
    }
    Ok(out)
}

/// The inverse of [`pack_ids`].
pub fn unpack_ids(blob: &[u8]) -> Result<Vec<String>> {
    if !blob.len().is_multiple_of(32) {
        return Err(StoreError::Invalid(
            "a packed id list has a length that is a multiple of 32".to_owned(),
        ));
    }
    Ok(blob
        .chunks(32)
        .map(|c| c.iter().map(|b| format!("{b:02x}")).collect())
        .collect())
}

// ------------------------------------------------------------------------------------------------ the trait

/// Persistence of proposals (internally *changes*), revisions, intents and the recovery flag. Safe to share across threads.
pub trait ChangeStore: Send + Sync {
    // -- changes
    /// Insert a change. [`StoreError::Conflict`] if its id exists.
    fn create_change(&self, change: &ChangeRecord) -> Result<()>;
    fn get_change(&self, change_id: &str) -> Result<Option<ChangeRecord>>;
    /// The repository's changes, newest first (by `opened_at`, then change id, the greater first), optionally only those in `state`.
    fn list_changes(
        &self,
        repo_id: &RepoId,
        state: Option<ChangeState>,
    ) -> Result<Vec<ChangeRecord>>;
    /// Move an **open** proposal to `landed` or `closed` (the one operation that replaces `leave_open` and `leave_open_observed`).
    ///
    /// The move is made only if the proposal is open **at the moment of the write** and, when `expect_revisions` is `Some(k)`, has exactly
    /// *k* revisions then (RFC 005 part 5, T1: a compare-and-set: a revision recorded since the caller looked wins, and the move is
    /// discarded). Of a close and a landing that race, one is [`LeaveOutcome::Left`] and the other [`LeaveOutcome::NotOpen`], naming the state
    /// it found. `reason` is required for `closed`; `to` is never `open`: a request that breaks either is [`StoreError::Invalid`] and
    /// nothing is read.
    fn leave_open(
        &self,
        change_id: &str,
        to: ChangeState,
        reason: Option<&str>,
        now: u64,
        retain_until: Option<u64>,
        expect_revisions: Option<u32>,
    ) -> Result<LeaveOutcome>;
    /// How many changes the repository has, optionally only those in `state`.
    fn count_changes(&self, repo_id: &RepoId, state: Option<ChangeState>) -> Result<u64>;

    // -- revisions
    /// The change's revisions in `seq` order.
    fn revisions_of(&self, change_id: &str) -> Result<Vec<RevisionRecord>>;
    /// The revisions of changes that left `open` and whose `retain_until` is **before** `now` (the grace boundary is
    /// inclusive: at `retain_until` itself the artifact is still kept), in `revision_id` order, those after `after` (a
    /// `revision_id`) when it is given, at most `limit`. The retention sweep's candidates: it goes on from the last one it
    /// looked at, so a record whose files are long gone does not hold the sweep back from the ones after it. A candidate is
    /// removed only if [`ChangeStore::artifact_needed`] says nothing needs it.
    fn expired_revisions(
        &self,
        now: u64,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<RevisionRecord>>;
    /// Whether anything still needs the artifact with this digest: a revision of an `open` change, of a change that
    /// left `open` and is still within its grace (`retain_until >= now`, or none recorded), or an `open` intent that
    /// names it — in any repository.
    fn artifact_needed(&self, artifact_digest: &str, now: u64) -> Result<bool>;
    /// The revision of an artifact (by digest) in a repository, if one was recorded.
    fn revision_by_digest(
        &self,
        repo_id: &RepoId,
        artifact_digest: &str,
    ) -> Result<Option<RevisionRecord>>;

    // -- the intent journal
    /// Journal an intent for an artifact **before** its accept starts. If an intent for the same artifact is already
    /// `open`, that one is **resumed**: `attempts += 1`, its `pending_before` **not overwritten**, and it is
    /// returned. Otherwise a new open intent with `attempts = 1` is written. A repository may hold open intents for
    /// different artifacts only if the caller allows it; serializing them is the W lease's job.
    // The journal entry is one fact of eight, written once; a parameter struct would only move the list.
    #[allow(clippy::too_many_arguments)]
    fn open_or_resume_intent(
        &self,
        intent_id: &str,
        repo_id: &RepoId,
        artifact_digest: &str,
        artifact_bytes: u64,
        pending_before: &[String],
        principal: &str,
        now: u64,
    ) -> Result<IntentRecord>;
    fn get_intent(&self, intent_id: &str) -> Result<Option<IntentRecord>>;
    /// The repository's open intents, oldest first: by `started_at`, then intent id.
    fn open_intents(&self, repo_id: &RepoId) -> Result<Vec<IntentRecord>>;
    /// Give up an intent: `true` if it was open and is now abandoned; `false` if it was not open (or is unknown): **only an open intent is
    /// changed, and repeating the call changes nothing**.
    fn abandon_intent(&self, intent_id: &str, now: u64) -> Result<bool>;
    /// **In one transaction**: the intent is open; the target proposal is **open** (a new one is inserted by this call); the revision gets
    /// **the next number of its proposal, assigned here** (a [`NewRevision`] has none; the number is what [`RecordOutcome::Recorded`]
    /// returns); the revision is written and the intent closes as `complete` with the revision's id. Of two pushes to one proposal at once, both
    /// are recorded, numbered 1 and 2 or 2 and 3 in the order the engine serialised them; of a push and a close, exactly one wins (a push
    /// after the close is [`RecordOutcome::ProposalNotOpen`] and writes nothing; a close that expected the revisions the push would
    /// have added is [`LeaveOutcome::RevisionsChanged`]). A caller has no number to give (RFC 016 Amendment 1 §2.2: IS-118 a, b).
    ///
    /// The intent's repository and digest and the revision's must agree and the revision must name the proposal ([`StoreError::Invalid`]
    /// otherwise); an artifact already recorded in the repository is [`StoreError::Conflict`]`(`[`Rule::IdenticalArtifact`](crate::store::Rule)`)`. Any failure — a constraint, an invalid id, an armed
    /// [`FailPoint`] — leaves the intent `open` and writes nothing.
    fn record_revision(
        &self,
        intent_id: &str,
        target: RevisionTarget<'_>,
        revision: &NewRevision,
        now: u64,
    ) -> Result<RecordOutcome>;

    // -- the recovery flag
    fn repo_flags(&self, repo_id: &RepoId) -> Result<RepoFlags>;
    fn set_needs_recovery(&self, repo_id: &RepoId, reason: &str, now: u64) -> Result<()>;
    fn clear_needs_recovery(&self, repo_id: &RepoId) -> Result<()>;
    /// Every repository whose recovery flag is set, in a stable order.
    fn flagged_repos(&self) -> Result<Vec<RepoId>>;

    // -- usage (for the quotas)
    /// What the quotas are computed from: **one snapshot**. A reader racing a writer that adds a proposal with its revisions sees all of it or
    /// none of it, never part (the quotas rest on it).
    fn usage(&self, repo_id: &RepoId, principal: &str, now: u64) -> Result<Usage>;

    /// Test seam: arm or disarm a failure point.
    #[doc(hidden)]
    fn inject_failure(&self, point: FailPoint, on: bool);
}

pub fn validate_leave(from: ChangeState, to: ChangeState, reason: Option<&str>) -> Result<()> {
    if from != ChangeState::Open {
        return Err(StoreError::Invalid(
            "a change that is landed or closed never changes again".to_owned(),
        ));
    }
    match to {
        ChangeState::Open => Err(StoreError::Invalid(
            "a change cannot be reopened".to_owned(),
        )),
        ChangeState::Closed if reason.is_none_or(|r| r.trim().is_empty()) => Err(
            StoreError::Invalid("a change is closed with a reason".to_owned()),
        ),
        _ => Ok(()),
    }
}

impl<'a> From<Option<&'a ChangeRecord>> for RevisionTarget<'a> {
    /// `Some(change)`: the push opens it; `None`: the push is to an existing proposal.
    fn from(change: Option<&'a ChangeRecord>) -> Self {
        match change {
            Some(c) => RevisionTarget::New(c),
            None => RevisionTarget::Existing,
        }
    }
}
