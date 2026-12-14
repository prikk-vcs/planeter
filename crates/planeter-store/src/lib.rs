#![deny(unsafe_code)] // not `forbid`: `space` asks the operating system for free room, with one `unsafe` call (IS-111)
//! `planeter-store` — planeter lower (persistence) layer. See RFC 001 (foundations).
//!
//! The repository/identity records planeter keeps above anonymous prikk ([`model`]), the storage
//! abstraction that persists them ([`store`]), and the
//! production **SQLite** backend (RFC 001 IQ-4), which since RFC 016 is the crate `planeter-store-sqlite`, behind the same traits.

pub mod change;
#[cfg(feature = "conformance")]
pub mod conformance;
pub mod delivery;
pub mod key_events;
pub mod lease;
pub mod membership;
pub mod model;
pub mod recovery;
pub mod review;
pub mod revision;
pub mod space;
pub mod stage;
pub mod store;

pub use change::{
    ChangeRecord, ChangeState, ChangeStore, ClaimOutcome, FailPoint, IntentRecord, IntentState,
    LeaveOutcome, NewRevision, RecordOutcome, RepoFlags, RevisionRecord, RevisionTarget, Usage,
    pack_ids, unpack_ids,
};
pub use delivery::{
    Advance, DeliveryRecord, DeliveryState, DeliveryStore, DeliveryUpdate, Start, StartRefusal,
    TransitionError, transition,
};
pub use key_events::{DETAIL_MAX_CHARS, KeyEvent, KeyEventStore, KeySource};
pub use lease::{HolderRecord, LeaseRecordStore};
pub use membership::{MembershipStore, OrgId, OrgRole, Role, Subject, TeamId, UserId};
pub use model::{
    Owner, ProposalPolicy, RepoId, RepositoryRecord, UnknownProposalPolicy, Visibility,
};
pub use recovery::{DETAIL_MAX_BYTES, RecoveryRecord, RecoveryStep, RecoveryStore};
pub use review::{
    CommentRecord, DecisionOutcome, DecisionRecord, HiddenRecord, ModerationEntry,
    ModerationOutcome, ReviewFailPoint, ReviewStore,
};
pub use revision::RevisionStore;
pub use stage::{Claim, Put, StageLimits, StageRecord, StageRefusal, StageState, StageStore};
pub use store::{RepositoryStore, Reservation, Rule, StoreError};
