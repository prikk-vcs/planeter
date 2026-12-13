#![deny(unsafe_code)] // not `forbid`: `space` asks the operating system for free room, with one `unsafe` call (IS-111)
//! `planeter-store` — planeter lower (persistence) layer. See RFC 001 (foundations).
//!
//! The repository/identity records planeter keeps above anonymous prikk ([`model`]), the storage
//! abstraction that persists them ([`store`]), an in-memory backend ([`memory`]) for tests/dev, and the
//! production **SQLite** backend (RFC 001 IQ-4), which since RFC 016 is the crate `planeter-store-sqlite`, behind the same traits.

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
pub mod stage;
pub mod store;

pub use change::{
    ChangeRecord, ChangeState, ChangeStore, ClaimOutcome, FailPoint, InMemoryChangeStore,
    IntentRecord, IntentState, RepoFlags, RevisionRecord, Usage, pack_ids, unpack_ids,
};
pub use delivery::{
    DeliveryRecord, DeliveryState, DeliveryStore, DeliveryUpdate, InMemoryDeliveryStore,
    StartRefusal, TransitionError, transition,
};
pub use key_events::{DETAIL_MAX_CHARS, InMemoryKeyEventStore, KeyEvent, KeyEventStore, KeySource};
pub use lease::{HolderRecord, InMemoryLeaseRecords, LeaseRecordStore};
pub use membership::{
    InMemoryMembershipStore, MembershipStore, OrgId, OrgRole, Role, Subject, TeamId, UserId,
};
pub use memory::InMemoryRepositoryStore;
pub use model::{
    Owner, ProposalPolicy, RepoId, RepositoryRecord, UnknownProposalPolicy, Visibility,
};
pub use recovery::{
    DETAIL_MAX_BYTES, InMemoryRecoveries, RecoveryRecord, RecoveryStep, RecoveryStore,
};
pub use review::{
    CommentRecord, DecisionRecord, HiddenRecord, InMemoryReviewStore, ModerationEntry,
    ReviewFailPoint, ReviewStore,
};
pub use revision::{InMemoryRevisions, RevisionStore};
pub use stage::{
    ClaimError, InMemoryStageStore, StageLimits, StageRecord, StageRefusal, StageState, StageStore,
};
pub use store::{RepositoryStore, StoreError};
