//! **One way to open the store** (RFC 016 Amendment 1 §4): [`Stores`] holds every store of the server over one database, and
//! [`Stores::open`] / [`Stores::open_observing`] / [`Stores::open_in_memory`] are the only functions that make them. Nothing outside this crate
//! names an engine type.
//!
//! **The schema steps run in the order, and the number of times, that `main.rs` ran them before this struct existed** (a start with
//! every directory configured): the repository tables with the database, the lease records, the key records, the change records, the stage
//! records, the revision counters, the change records **a second time** (the server built that store twice: once for the key records and
//! once for the proposals), the recovery records, the review records, the delivery records, and then the account step **four times** (the
//! account store, the credential store, the account operations and the session store each ran it). They are kept as they were: the
//! schema-version release replaces them, not this one.

use std::path::Path;
use std::sync::Arc;

use planeter_auth::{AccountEventStore, AccountOps, AccountStore, CredentialStore, SessionStore};
use planeter_store::{
    ChangeStore, DeliveryStore, KeyEventStore, LeaseRecordStore, MembershipStore, RecoveryStore,
    RepositoryStore, ReviewStore, RevisionStore, StageStore, StoreError,
};

use crate::{
    AccountsMigration, RewriteEvent, SqliteAccountEventStore, SqliteAccountOps, SqliteAccountStore,
    SqliteChangeStore, SqliteCredentialStore, SqliteDb, SqliteDeliveryStore, SqliteKeyEventStore,
    SqliteLeaseRecords, SqliteMembershipStore, SqliteRecoveries, SqliteRepositoryStore,
    SqliteReviewStore, SqliteRevisions, SqliteSessionStore, SqliteStageStore,
};

/// Every store of the server, over one database.
#[derive(Clone)]
pub struct Stores {
    pub repositories: Arc<dyn RepositoryStore>,
    pub memberships: Arc<dyn MembershipStore>,
    pub revisions: Arc<dyn RevisionStore>,
    pub leases: Arc<dyn LeaseRecordStore>,
    pub recoveries: Arc<dyn RecoveryStore>,
    pub key_events: Arc<dyn KeyEventStore>,
    pub stages: Arc<dyn StageStore>,
    pub deliveries: Arc<dyn DeliveryStore>,
    pub changes: Arc<dyn ChangeStore>,
    pub reviews: Arc<dyn ReviewStore>,
    pub accounts: Arc<dyn AccountStore>,
    pub sessions: Arc<dyn SessionStore>,
    pub credentials: Arc<dyn CredentialStore>,
    pub account_events: Arc<dyn AccountEventStore>,
    pub account_ops: Arc<dyn AccountOps>,
    /// What the account step found and did at this open (counts only).
    pub accounts_migration: AccountsMigration,
    session_store: SqliteSessionStore,
    #[cfg_attr(not(feature = "test-support"), allow(dead_code))]
    db: SqliteDb,
}

/// The step of [`Stores::open`] that failed (the words the server's start-up line says after "cannot initialise").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    LeaseRecords,
    KeyRecords,
    ChangeRecords,
    StageRecords,
    RevisionCounters,
    RecoveryRecords,
    ReviewRecords,
    DeliveryRecords,
    AuthTables,
    AccountService,
    Sessions,
}

impl Step {
    /// What the step makes, as the start-up line names it: "the lease records", "auth tables", "sessions", …
    pub fn phrase(self) -> &'static str {
        match self {
            Step::LeaseRecords => "the lease records",
            Step::KeyRecords => "the key records",
            Step::ChangeRecords => "the change records",
            Step::StageRecords => "the stage records",
            Step::RevisionCounters => "the revision counters",
            Step::RecoveryRecords => "the recovery records",
            Step::ReviewRecords => "the review records",
            Step::DeliveryRecords => "the delivery records",
            Step::AuthTables => "auth tables",
            Step::AccountService => "the account service",
            Step::Sessions => "sessions",
        }
    }
}

/// Why the stores could not be made.
#[derive(Debug)]
pub enum OpenError {
    /// The database file could not be opened (or its first schema could not be applied).
    Database(StoreError),
    /// The first start's rewrite of the database file has too little room: nothing was changed (IS-111).
    NoRoomToRewrite {
        needed: u64,
        found: u64,
        place: String,
    },
    /// One of the schema steps failed; `message` is the failure's own text.
    Step { step: Step, message: String },
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::Database(e) => write!(f, "{e}"),
            OpenError::NoRoomToRewrite {
                needed,
                found,
                place,
            } => write!(
                f,
                "{}",
                planeter_auth::AuthError::NoRoomToRewrite {
                    needed: *needed,
                    found: *found,
                    place: place.clone(),
                }
            ),
            OpenError::Step { message, .. } => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for OpenError {}

fn step(step: Step) -> impl Fn(&dyn std::fmt::Display) -> OpenError {
    move |e| OpenError::Step {
        step,
        message: e.to_string(),
    }
}

impl Stores {
    /// Open (creating if absent) the database file at `path` and make every store over it. **Does not rewrite the file** (an operator command
    /// or a test): see [`open_observing`](Self::open_observing).
    pub fn open(path: impl AsRef<Path>) -> Result<Self, OpenError> {
        let db = SqliteDb::open(path).map_err(OpenError::Database)?;
        Self::over(db, None)
    }

    /// **The server's open.** As [`open`](Self::open), and the first start's rewrite of the database file (IS-111) is done here, once, when it
    /// is due: the room is checked first (a short disk is [`OpenError::NoRoomToRewrite`], nothing changed), and `observe` is told when the
    /// rewrite begins and ends.
    pub fn open_observing(
        path: impl AsRef<Path>,
        observe: &mut dyn FnMut(RewriteEvent),
    ) -> Result<Self, OpenError> {
        let db = SqliteDb::open(path).map_err(OpenError::Database)?;
        Self::over(db, Some(observe))
    }

    /// A private database that lives as long as the returned stores (tests). One database for all of them, so that foreign keys hold across
    /// stores. A test with racing callers or two handles uses [`open`](Self::open) on a temporary file.
    pub fn open_in_memory() -> Result<Self, OpenError> {
        let db = SqliteDb::open_in_memory().map_err(OpenError::Database)?;
        Self::over(db, None)
    }

    fn over(
        db: SqliteDb,
        observe: Option<&mut dyn FnMut(RewriteEvent)>,
    ) -> Result<Self, OpenError> {
        let repositories: Arc<dyn RepositoryStore> =
            Arc::new(SqliteRepositoryStore::new(db.clone()));
        let leases =
            SqliteLeaseRecords::new(db.clone()).map_err(|e| step(Step::LeaseRecords)(&e))?;
        let memberships: Arc<dyn MembershipStore> =
            Arc::new(SqliteMembershipStore::new(db.clone()));
        let key_events =
            SqliteKeyEventStore::new(db.clone()).map_err(|e| step(Step::KeyRecords)(&e))?;
        let changes =
            SqliteChangeStore::new(db.clone()).map_err(|e| step(Step::ChangeRecords)(&e))?;
        let stages = SqliteStageStore::new(db.clone()).map_err(|e| step(Step::StageRecords)(&e))?;
        let revisions =
            SqliteRevisions::new(db.clone()).map_err(|e| step(Step::RevisionCounters)(&e))?;
        // The server made its change store twice (for the key records, then for the proposals): both steps stay, in their places.
        SqliteChangeStore::new(db.clone()).map_err(|e| step(Step::ChangeRecords)(&e))?;
        let recoveries =
            SqliteRecoveries::new(db.clone()).map_err(|e| step(Step::RecoveryRecords)(&e))?;
        let reviews =
            SqliteReviewStore::new(db.clone()).map_err(|e| step(Step::ReviewRecords)(&e))?;
        let deliveries =
            SqliteDeliveryStore::new(db.clone()).map_err(|e| step(Step::DeliveryRecords)(&e))?;
        // The account store comes first of the four account steps and **alone**: it is the one that rewrites (and refuses a short disk), and
        // the credential store, which would drop the old table too, is not opened after a refusal.
        let accounts = match observe {
            Some(observe) => SqliteAccountStore::new_observing(db.clone(), observe),
            None => SqliteAccountStore::new(db.clone()),
        }
        .map_err(|e| match e {
            planeter_auth::AuthError::NoRoomToRewrite {
                needed,
                found,
                place,
            } => OpenError::NoRoomToRewrite {
                needed,
                found,
                place,
            },
            e => step(Step::AuthTables)(&e),
        })?;
        let credentials =
            SqliteCredentialStore::new(db.clone()).map_err(|e| step(Step::AuthTables)(&e))?;
        // (The operator's commands say a backend failure of this step by the database's own words, without the error's prefix.)
        let account_ops = SqliteAccountOps::new(db.clone()).map_err(|e| match e {
            planeter_auth::AccountError::Backend(message) => OpenError::Step {
                step: Step::AccountService,
                message,
            },
            e => step(Step::AccountService)(&e),
        })?;
        let session_store =
            SqliteSessionStore::new(db.clone()).map_err(|e| step(Step::Sessions)(&e))?;
        // Made without a step of its own: the account step above has applied the events schema (the server never had a store of its own for it).
        let account_events = SqliteAccountEventStore::over(db.clone());
        Ok(Self {
            repositories,
            memberships,
            revisions: Arc::new(revisions),
            leases: Arc::new(leases),
            recoveries: Arc::new(recoveries),
            key_events: Arc::new(key_events),
            stages: Arc::new(stages),
            deliveries: Arc::new(deliveries),
            changes: Arc::new(changes),
            reviews: Arc::new(reviews),
            accounts_migration: accounts.migration(),
            accounts: Arc::new(accounts),
            sessions: Arc::new(session_store.clone()),
            credentials: Arc::new(credentials),
            account_events: Arc::new(account_events),
            account_ops: Arc::new(account_ops),
            session_store,
            db,
        })
    }

    /// New sessions last `ttl_secs` seconds (`PLANETER_SESSION_HOURS`); sessions that exist keep the expiry they were stored with.
    #[must_use]
    pub fn with_session_ttl_secs(mut self, ttl_secs: u64) -> Self {
        self.session_store = self.session_store.with_ttl_secs(ttl_secs);
        self.sessions = Arc::new(self.session_store.clone());
        self
    }

    /// **Tests only** (the `test-support` feature, which only the tests of other crates enable): the credential store with its set-up
    /// methods (`add_token`, `add_ssh_key`, `add_deploy_key`), which are not part of the interface.
    #[cfg(feature = "test-support")]
    pub fn credential_setup(&self) -> SqliteCredentialStore {
        SqliteCredentialStore::new(self.db.clone()).expect("the credential tables exist")
    }

    /// **Tests only:** the membership store with its set-up methods (grants, teams, roles), which are not part of the interface.
    #[cfg(feature = "test-support")]
    pub fn membership_setup(&self) -> SqliteMembershipStore {
        SqliteMembershipStore::new(self.db.clone())
    }

    /// **Tests only** (the `test-support` feature, which only the tests of other crates enable): the connection, to read or change a row
    /// that no store operation reaches (a clock set back, a row planted). No production build sees it.
    #[cfg(feature = "test-support")]
    pub fn connection(&self) -> std::sync::MutexGuard<'_, rusqlite::Connection> {
        self.db
            .lock_unhooked()
            .expect("the connection lock is not poisoned")
    }
}
