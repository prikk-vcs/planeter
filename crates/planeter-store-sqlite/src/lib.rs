//! planeter's SQLite storage engine (RFC 016, Amendment 1 and its Correction 1).
//!
//! **This is the one crate of the workspace that names the SQLite driver**, and it holds every SQL statement, schema step and pragma.
//! It implements the interfaces of `planeter-store` (records and traits) and of `planeter-auth` (the account,
//! session, credential and event stores, and the account operations). `tools/boundary-check` keeps it so: the driver is named nowhere else,
//! and only the `planeter` binary lists this crate under `[dependencies]`.
#![forbid(unsafe_code)]

mod account_ops;
mod auth;
mod baseline;
mod change;
mod delivery;
mod events;
mod handle_keys;
mod ints;
mod key_events;
mod lease;
mod migrate;
mod recovery;
mod review;
mod revision;
#[cfg(test)]
mod session_behaviour;
mod sqlite;
mod stage;
mod stores;
#[cfg(feature = "test-support")]
pub mod testing;
mod upgrade;

pub use account_ops::SqliteAccountOps;
pub use auth::{
    AccountsMigration, RewriteEvent, SqliteAccountStore, SqliteCredentialStore, SqliteSessionStore,
};
#[cfg(feature = "test-support")]
pub use baseline::set_migration_failpoint;
pub use change::SqliteChangeStore;
pub use delivery::SqliteDeliveryStore;
pub use events::SqliteAccountEventStore;
pub use key_events::SqliteKeyEventStore;
pub use lease::SqliteLeaseRecords;
pub use migrate::{Migrated, Pending, Plan};
pub use recovery::SqliteRecoveries;
pub use review::SqliteReviewStore;
pub use revision::SqliteRevisions;
#[cfg(feature = "test-support")]
pub use sqlite::set_call_hook;
pub use sqlite::{SqliteDb, SqliteMembershipStore, SqliteRepositoryStore};
pub use stage::SqliteStageStore;
#[cfg(feature = "test-support")]
pub use stores::{AccountSetup, EventSetup, SessionSetup};
pub use stores::{OpenError, Part, Stores, Transport};
pub use upgrade::{Upgraded, preview, upgrade};
#[cfg(feature = "test-support")]
pub use upgrade::{preview_probing, upgrade_probing};
