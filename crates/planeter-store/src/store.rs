//! The [`RepositoryStore`] trait — persistence of repository records, behind an abstraction so the
//! backend is swappable (RFC 001 IQ-4: SQLite-first, PostgreSQL path; the concrete engine is deferred
//! behind this trait). The one implementation is the SQLite backend in `planeter-store-sqlite`.

use std::fmt;

use crate::key_events::KeyEvent;
use crate::model::{Owner, RepoId, RepositoryRecord};

/// The answer of [`RepositoryStore::reserve`]: **one flat enum** (RFC 016 Amendment 1 R-1). Of racing callers the loser of a name, of an id or of
/// the owner's last place is told so by one of these, never by a backend failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reservation {
    /// The name is reserved (the record is stored in the state `creating`).
    Reserved,
    /// A record with this `repo_id` exists, in either state (a collision of random ids).
    IdTaken,
    /// A record with this `owner/name` exists, in either state.
    NameTaken,
    /// The owner already holds `owned` records (ready and `creating`), which is the limit or more.
    OwnerAtLimit { owned: u64 },
}

/// A uniqueness rule that a write broke (RFC 016 Amendment 1 R-1): **named, never a value**. Every rule of the stores that can be broken by a caller
/// that raced another is here; the text of each is what the log said before there was an enum (the rules that said `duplicate:` still do).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Rule {
    /// A repository with this id exists (was `conflict: repo_id … already exists`).
    RepositoryId,
    /// A repository with this `owner/name` exists, ready or being created (was `conflict: … already exists`).
    RepositoryName,
    /// A proposal with this id exists.
    ChangeId,
    /// An intent with this id exists.
    IntentId,
    /// A recovery run with this id exists.
    RecoveryId,
    /// A step number of a recovery run is used.
    StepNumber,
    /// A comment with this id exists.
    CommentId,
    /// A comment row's own key is taken (the hide and unhide statements; cannot happen under their transaction).
    Comment,
    /// A decision row's own key is taken (cannot happen: a decision is written as an upsert).
    Decision,
    /// RFC 005 D-1: an identical artifact is one revision (was `duplicate: an identical artifact is one revision`).
    IdenticalArtifact,
    /// A revision's identity and its number in its proposal are unique (was `duplicate: a revision's identity and numbering are unique`).
    RevisionIdentity,
}

impl Rule {
    /// The word before the text in a log line: `duplicate` for the two rules that were `StoreError::Duplicate` (the variant this replaced), `conflict` for the rest.
    pub fn label(self) -> &'static str {
        match self {
            Rule::IdenticalArtifact | Rule::RevisionIdentity => "duplicate",
            _ => "conflict",
        }
    }
}

impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Rule::RepositoryId => "repository id already exists",
            Rule::RepositoryName => "repository owner/name already exists",
            Rule::ChangeId => "change id",
            Rule::IntentId => "intent id",
            Rule::RecoveryId => "recovery id",
            Rule::StepNumber => "step number",
            Rule::CommentId => "comment id",
            Rule::Comment => "comment",
            Rule::Decision => "decision",
            Rule::IdenticalArtifact => "an identical artifact is one revision",
            Rule::RevisionIdentity => "a revision's identity and numbering are unique",
        })
    }
}

/// A store failure (RFC 016 Amendment 1 R-1: **four** kinds; a racing caller that lost is told by the operation's own answer, or by
/// [`StoreError::Conflict`] with the rule it broke, never by [`StoreError::Backend`]).
#[derive(Debug)]
#[non_exhaustive]
pub enum StoreError {
    /// No record for the given key.
    NotFound,
    /// A uniqueness rule was broken (RFC 005 D-1: an identical artifact is one revision; one open intent per artifact; a taken id or name).
    Conflict(Rule),
    /// A value the store refuses to keep (a malformed id, a state it does not know, an illegal transition, an integer that does not fit).
    Invalid(String),
    /// A backend (I/O, database) failure.
    Backend(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Conflict(rule) => write!(f, "{}: {rule}", rule.label()),
            StoreError::NotFound => f.write_str("repository record not found"),
            StoreError::Backend(e) => write!(f, "store backend error: {e}"),
            StoreError::Invalid(what) => write!(f, "invalid: {what}"),
        }
    }
}

impl std::error::Error for StoreError {}

pub type Result<T> = std::result::Result<T, StoreError>;

/// Persistence of [`RepositoryRecord`]s. Implementations must be safe to share across threads (a forge
/// is concurrent) — hence the `Send + Sync` bound.
///
/// A record is `ready` or `creating` (RFC 004 part 7). Everything that reads a repository by id or name sees `ready`
/// records only; [`RepositoryStore::delete`] removes a record in either state.
pub trait RepositoryStore: Send + Sync {
    /// **For tests: a ready record in one call.** It is [`RepositoryStore::reserve`] with no limit, then [`RepositoryStore::mark_ready`] with no
    /// key events; a store implements neither more nor less for it. A taken `repo_id` is [`StoreError::Conflict`]`(`[`Rule::RepositoryId`]`)` and a
    /// taken `owner/name` (in either state) is `Conflict(`[`Rule::RepositoryName`]`)`. No server code calls it: a repository is made by the
    /// creation's own steps (reserve, the files, then ready with its key events).
    fn create(&self, record: RepositoryRecord) -> Result<()> {
        let repo_id = record.repo_id.clone();
        match self.reserve(record, None)? {
            Reservation::Reserved => self.mark_ready(&repo_id, &[]),
            Reservation::IdTaken => Err(StoreError::Conflict(Rule::RepositoryId)),
            Reservation::NameTaken => Err(StoreError::Conflict(Rule::RepositoryName)),
            // No limit was given, so the owner cannot be at one; a store that says so anyway has broken `reserve`'s contract.
            Reservation::OwnerAtLimit { .. } => Err(StoreError::Backend(
                "reserve with no limit answered OwnerAtLimit".to_owned(),
            )),
        }
    }

    /// Fetch a record by its stable id.
    fn get(&self, repo_id: &RepoId) -> Result<Option<RepositoryRecord>>;

    /// Resolve an `owner/name` (the URL identity) to a repository id.
    fn resolve(&self, owner: &Owner, name: &str) -> Result<Option<RepoId>>;

    /// Remove a record in either state (the caller removes the on-disk repository separately — **first**, so that a
    /// record never outlives its directory's absence while a directory outlives its record).
    fn delete(&self, repo_id: &RepoId) -> Result<()>;

    /// Reserve a name for a repository that is being created (RFC 004 part 7, T1): the record is stored in the state
    /// `creating`. A `creating` repository is **invisible**: [`RepositoryStore::get`] and [`RepositoryStore::resolve`]
    /// answer exactly as for an absent one, so no gate, route or listing can reach it.
    /// The name is taken from this moment (a second reservation or a [`RepositoryStore::create`] of the same
    /// `owner/name` is [`Reservation::NameTaken`], or fails [`StoreError::Conflict`] for `create`), checked before any byte of the repository is
    /// written.
    ///
    /// **The limit and the insert are one step** (RFC 016 Amendment 1 R-2): with `owner_limit` `Some(n)`, the records the owner holds (what
    /// [`RepositoryStore::count_owned`] counts: ready ones **and** the ones being created) are counted in the same transaction as the insert,
    /// and a reservation that would be the `n + 1`-th is [`Reservation::OwnerAtLimit`] and writes nothing. So of several callers racing for the
    /// owner's last place exactly one is [`Reservation::Reserved`], and of several callers reserving one name exactly one is, whatever
    /// handle each is on: no caller is told [`StoreError::Backend`] for having lost. `None` is no limit.
    fn reserve(&self, record: RepositoryRecord, owner_limit: Option<u64>) -> Result<Reservation>;

    /// The last step of a creation: `creating` → `ready`, **and the repository's first key events, in the same step** (RFC 016 Amendment 1
    /// R-2: a reader that sees the repository ready sees its events; one that does not see them does not see it ready). Fails
    /// [`StoreError::NotFound`] when no repository with this id is `creating` (a record that is already `ready`, or none), and then **no event
    /// is written**: a second call of it never makes a second set. `key_events` may be empty.
    fn mark_ready(&self, repo_id: &RepoId, key_events: &[KeyEvent]) -> Result<()>;

    /// Every record in the state `creating`, in repository-id order (the start-up sweep removes them: a creation that did not finish is
    /// removed whole).
    fn creating(&self) -> Result<Vec<RepositoryRecord>>;

    /// The ids of every record in either state, in repository-id order (the sweep removes a directory that is in neither; its callers use the set).
    fn known_ids(&self) -> Result<Vec<RepoId>>;

    /// How many repositories `owner` has: ready ones **and** the ones being created (a reservation holds its place, so
    /// two creations racing cannot both slip under a quota).
    fn count_owned(&self, owner: &Owner) -> Result<u64>;
}
