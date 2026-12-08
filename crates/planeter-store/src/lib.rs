#![deny(unsafe_code)] // not `forbid`: `space` asks the operating system for free room, with one `unsafe` call (IS-111)
//! `planeter-store` — planeter lower (persistence) layer. See RFC 001 (foundations).
//!
//! The repository/identity records planeter keeps above anonymous prikk ([`model`]), the storage
//! abstraction that persists them ([`store`]), an in-memory backend ([`memory`]) for tests/dev, and the
//! production **SQLite** backend ([`sqlite`], RFC 001 IQ-4) behind the same traits.

pub mod change;
pub mod delivery;
pub mod key_events;
pub mod lease;
pub mod membership;
pub mod memory;
pub mod model;
pub mod recovery;
pub mod review;
pub mod revision;
pub mod space;
pub mod sqlite;
pub mod stage;
pub mod store;

pub use change::{
    ChangeRecord, ChangeState, ChangeStore, ClaimOutcome, FailPoint, InMemoryChangeStore,
    IntentRecord, IntentState, RepoFlags, RevisionRecord, SqliteChangeStore, Usage, pack_ids,
    unpack_ids,
};
pub use delivery::{
    DELIVERY_SCHEMA, DeliveryRecord, DeliveryState, DeliveryStore, DeliveryUpdate,
    InMemoryDeliveryStore, SqliteDeliveryStore, StartRefusal, TransitionError, transition,
};
pub use key_events::{
    DETAIL_MAX_CHARS, InMemoryKeyEventStore, KEY_EVENT_SCHEMA, KeyEvent, KeyEventStore, KeySource,
    SqliteKeyEventStore,
};
pub use lease::{HolderRecord, InMemoryLeaseRecords, LeaseRecordStore, SqliteLeaseRecords};
pub use membership::{
    InMemoryMembershipStore, MembershipStore, OrgId, OrgRole, Role, Subject, TeamId, UserId,
};
pub use memory::InMemoryRepositoryStore;
pub use model::{
    Owner, ProposalPolicy, RepoId, RepositoryRecord, UnknownProposalPolicy, Visibility,
};
pub use recovery::{
    DETAIL_MAX_BYTES, InMemoryRecoveries, RecoveryRecord, RecoveryStep, RecoveryStore,
    SqliteRecoveries,
};
pub use review::{
    CommentRecord, DecisionRecord, HiddenRecord, InMemoryReviewStore, ModerationEntry,
    REVIEW_SCHEMA, ReviewFailPoint, ReviewStore, SqliteReviewStore,
};
pub use revision::{InMemoryRevisions, RevisionStore, SqliteRevisions};
pub use sqlite::{SqliteDb, SqliteMembershipStore, SqliteRepositoryStore};
pub use stage::{
    ClaimError, InMemoryStageStore, STAGE_SCHEMA, SqliteStageStore, StageLimits, StageRecord,
    StageRefusal, StageState, StageStore,
};
pub use store::{RepositoryStore, StoreError};
