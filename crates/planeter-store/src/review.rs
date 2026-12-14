//! The records of review (RFC 005 part 6; D-5): **comments** in one-level threads, and **decisions** — one current decision per
//! reviewer per revision. (A *proposal* is the code's *change*: the records name it by `change_id`.)
//!
//! Plain data and one trait, [`ReviewStore`], with its SQLite implementation in `planeter-store-sqlite`.
//! Nothing here calls prikk and nothing here knows who may do what: the rules are `planeter_core::review`'s, and the
//! caller applies them before it writes. What the store itself guarantees, in the database where there is one:
//!
//! * **A comment is immutable and is never deleted.** There is no update and no delete in the trait, and in SQLite
//!   triggers refuse both (`UPDATE` of any column but the three moderation columns, and every `DELETE`). A typo is a new
//!   reply.
//! * **A thread is one level deep, inside one proposal**: a reply's parent must exist, belong to the same proposal and be
//!   a top-level comment (a trigger in SQLite).
//! * **Moderation is all or none**: `hidden_by`, `hidden_reason` and `hidden_at` are set together by [`hide_comment`]
//!   (a `CHECK`) and cleared together by [`unhide_comment`]; every hide and unhide is also appended to a log that nothing
//!   updates.
//! * **One current decision per (proposal, revision, reviewer)** — the primary key. Recording another for the same key
//!   *replaces* it in one transaction and moves the replaced one into an append-only history: newest wins, nothing is lost,
//!   and two writers at once leave exactly one current decision.
//!
//! [`hide_comment`]: ReviewStore::hide_comment
//! [`unhide_comment`]: ReviewStore::unhide_comment

use crate::store::{Result, StoreError};

/// The longest comment body, in bytes. (The database `CHECK` and `planeter_core::review` say the same number.)
pub const COMMENT_BODY_MAX_BYTES: usize = 16 * 1024;
/// The longest note on a decision, in bytes.
pub const DECISION_NOTE_MAX_BYTES: usize = 2 * 1024;
/// The longest path of an anchor, in characters.
pub const COMMENT_PATH_MAX_CHARS: usize = 1024;

/// A comment hidden by a maintainer: who, why, when. All three or none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HiddenRecord {
    pub by: String,
    pub reason: String,
    pub at: u64,
}

/// One comment. Immutable once written, except for its moderation record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentRecord {
    pub comment_id: String,
    pub change_id: String,
    /// The revision that was the latest when the comment was written.
    pub revision_seq: u32,
    /// The patch it is about, kept as written even when a later revision drops the patch.
    pub patch_id: Option<String>,
    /// Free text, never opened.
    pub path: Option<String>,
    pub line_from: Option<u32>,
    pub line_to: Option<u32>,
    /// The thread's first comment, for a reply.
    pub parent: Option<String>,
    pub author: String,
    /// Markdown source.
    pub body: String,
    pub created_at: u64,
    pub hidden: Option<HiddenRecord>,
}

/// One reviewer's decision on one revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionRecord {
    pub change_id: String,
    pub revision_seq: u32,
    pub reviewer: String,
    /// `approve` or `request-changes`.
    pub verdict: String,
    pub note: Option<String>,
    pub created_at: u64,
}

/// A hide or an unhide, as the log keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModerationEntry {
    pub comment_id: String,
    /// `hide` or `unhide`.
    pub action: String,
    pub by: String,
    /// The reason of a hide.
    pub reason: Option<String>,
    pub at: u64,
}

/// What [`ReviewStore::hide_comment`] and [`ReviewStore::unhide_comment`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModerationOutcome {
    /// The comment changed state and the entry was written (in one transaction).
    Done,
    /// The comment was already in the state asked for (hidden, or visible): nothing was written.
    AlreadyInThatState,
    /// There is no such comment.
    NotFound,
}

/// What [`ReviewStore::record_decision`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionOutcome {
    /// The decision is the reviewer's current one on that revision (a replaced one is in the history).
    Recorded,
    /// The proposal is not open: the state found. Nothing was written.
    ProposalNotOpen(crate::change::ChangeState),
    /// The proposal has no such revision (or there is no such proposal). Nothing was written.
    NoSuchRevision,
}

/// A failure point the tests can arm to prove atomicity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewFailPoint {
    /// After a replaced decision was moved to the history, before the new one was written.
    AfterHistoryInsert,
}

/// Persistence of comments and decisions. Safe to share across threads.
pub trait ReviewStore: Send + Sync {
    /// Write a comment. [`StoreError::Invalid`] for a rule the store enforces (empty or oversized body, a bad anchor, a
    /// parent that is not a top-level comment of the same proposal); [`StoreError::Conflict`] for a taken id.
    fn add_comment(&self, c: &CommentRecord) -> Result<()>;
    fn get_comment(&self, comment_id: &str) -> Result<Option<CommentRecord>>;
    /// The proposal's top-level comments, oldest first by `(created_at, comment_id)`, those after the cursor, at most `limit`.
    fn comment_threads(
        &self,
        change_id: &str,
        after: Option<(u64, &str)>,
        limit: usize,
    ) -> Result<Vec<CommentRecord>>;
    /// Every reply to any of `parents`, oldest first.
    fn replies_of(&self, change_id: &str, parents: &[String]) -> Result<Vec<CommentRecord>>;
    /// How many comments (top-level and replies) the proposal has.
    fn count_comments(&self, change_id: &str) -> Result<u64>;
    /// When `author` commented on the proposal after `since` (exclusive), for the rate limit.
    fn comment_times(&self, change_id: &str, author: &str, since: u64) -> Result<Vec<u64>>;

    /// Hide a comment with a reason. **One transaction**: the comment is hidden, and the log entry is written, only if it was **not** hidden
    /// when the call took its turn ([`ModerationOutcome::Done`]); otherwise nothing is written ([`ModerationOutcome::AlreadyInThatState`]).
    /// Of two moderators racing for one comment, one is `Done`, the other `AlreadyInThatState`, and **one** entry is in the log.
    fn hide_comment(
        &self,
        comment_id: &str,
        by: &str,
        reason: &str,
        now: u64,
    ) -> Result<ModerationOutcome>;
    /// Make a hidden comment visible again; the same rule the other way: it is shown, and the entry written, only if it was hidden.
    fn unhide_comment(&self, comment_id: &str, by: &str, now: u64) -> Result<ModerationOutcome>;
    /// Every hide and unhide of a comment, oldest first.
    fn moderation_log(&self, comment_id: &str) -> Result<Vec<ModerationEntry>>;

    /// Record a decision, in **one immediate transaction**: the proposal is open and has the revision the decision is on; the reviewer's
    /// current decision on that revision, if any, is copied to the history; the new one is written. A decision on a proposal that is not open
    /// is [`DecisionOutcome::ProposalNotOpen`] with the state found (so that a decision racing a close is never recorded after it); a revision the
    /// proposal does not have (or a proposal that does not exist) is [`DecisionOutcome::NoSuchRevision`]. Nothing is written in either case.
    fn record_decision(&self, d: &DecisionRecord) -> Result<DecisionOutcome>;
    /// Every current decision of the proposal, by revision then reviewer.
    fn current_decisions(&self, change_id: &str) -> Result<Vec<DecisionRecord>>;
    /// The current decisions of several proposals, each on the named revision only (the list's review word). **One snapshot; one answer per
    /// distinct pair** (a pair given twice is read once), **in the order (proposal, revision), and within one pair by reviewer**.
    fn decisions_on(&self, pairs: &[(String, u32)]) -> Result<Vec<DecisionRecord>>;
    /// The decisions that were replaced, oldest first (with `created_at` of the replaced decision).
    fn decision_history(&self, change_id: &str) -> Result<Vec<DecisionRecord>>;
    /// When `reviewer` decided on the proposal after `since` (exclusive), current and replaced alike, for the rate limit.
    fn decision_times(&self, change_id: &str, reviewer: &str, since: u64) -> Result<Vec<u64>>;

    /// Arm or disarm a failure point (tests).
    fn inject_failure(&self, point: ReviewFailPoint, on: bool);
}

pub fn check_comment(c: &CommentRecord) -> Result<()> {
    let invalid = |what: &str| Err(StoreError::Invalid(what.to_owned()));
    if c.comment_id.is_empty() || c.change_id.is_empty() || c.author.is_empty() {
        return invalid("a comment has an id, a proposal and an author");
    }
    if c.revision_seq < 1 {
        return invalid("a comment's revision starts at 1");
    }
    if c.body.trim().is_empty() {
        return invalid("a comment says something");
    }
    if c.body.len() > COMMENT_BODY_MAX_BYTES {
        return invalid("a comment fits in 16 KiB");
    }
    if let Some(p) = &c.patch_id
        && !(p.len() == 64 && p.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
    {
        return invalid("a patch id is 64 lowercase hexadecimal characters");
    }
    if let Some(p) = &c.path
        && (p.is_empty() || p.chars().count() > COMMENT_PATH_MAX_CHARS)
    {
        return invalid("a path is 1 to 1,024 characters");
    }
    match (c.line_from, c.line_to) {
        (None, None) => {}
        (Some(f), Some(t)) if f >= 1 && f <= t && c.path.is_some() => {}
        _ => return invalid("lines are positive, ordered, both given, and anchored to a path"),
    }
    if let Some(h) = &c.hidden {
        let _ = h;
        return invalid("a comment is written visible; hiding is a separate act");
    }
    Ok(())
}

pub fn check_decision(d: &DecisionRecord) -> Result<()> {
    if d.change_id.is_empty() || d.reviewer.is_empty() || d.revision_seq < 1 {
        return Err(StoreError::Invalid(
            "a decision has a proposal, a revision and a reviewer".to_owned(),
        ));
    }
    if d.verdict != "approve" && d.verdict != "request-changes" {
        return Err(StoreError::Invalid(
            "a decision is approve or request-changes".to_owned(),
        ));
    }
    if d.note
        .as_ref()
        .is_some_and(|n| n.len() > DECISION_NOTE_MAX_BYTES)
    {
        return Err(StoreError::Invalid("a note fits in 2 KiB".to_owned()));
    }
    Ok(())
}

pub fn check_hide(reason: &str) -> Result<()> {
    if reason.trim().is_empty() {
        return Err(StoreError::Invalid("hiding needs a reason".to_owned()));
    }
    Ok(())
}
