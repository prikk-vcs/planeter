//! **One way to open the store** (RFC 016 Amendment 1 §4): [`Stores`] holds every store of the server over one database, and
//! [`Stores::open`], [`Stores::open_server`], [`Stores::open_core`], [`Stores::open_parts`] and [`Stores::open_in_memory`] are the only functions that make them. Nothing outside this crate
//! names an engine type.
//!
//! **Each caller makes the tables it made before this struct existed, and no others** (the file is as it was in every configuration). The
//! server's [`Stores::open_server`] and [`Stores::open_accounts_observing`] make what `main.rs` made, by what is configured ([`Transport`]); an operator command names the
//! [`Part`]s it used ([`Stores::open_parts`], [`Stores::open_core`] and [`Stores::add`]); [`Stores::open`] and [`Stores::open_in_memory`] make
//! them all (tests). A store that was not opened is over a private empty database and fails at once if it is called.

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

/// **Tests only** (the `test-support` feature): the names the tests of other crates give the stores that [`Stores`] hands them with their set-up
/// writers, so that no file outside the engine names one of the engine's own types (`Stores` is the one name; these are what it returns).
#[cfg(feature = "test-support")]
pub type AccountSetup = SqliteAccountStore;
/// See [`AccountSetup`]: the session store with `create_unchecked`.
#[cfg(feature = "test-support")]
pub type SessionSetup = SqliteSessionStore;
/// See [`AccountSetup`]: the account-event store with `record` and `all`.
#[cfg(feature = "test-support")]
pub type EventSetup = SqliteAccountEventStore;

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

/// One store that a caller opens **beyond the core** ([`Stores::open_core`]): opening it runs the schema step that the store's own constructor ran
/// before [`Stores`] existed, and makes its tables. A caller names the parts it used, and no others are made (RFC 016 D1, the fix: the file is as it
/// was in every configuration).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Leases,
    KeyRecords,
    Changes,
    Stages,
    Revisions,
    Recoveries,
    Reviews,
    Deliveries,
    /// The account store: **the one that rewrites** the database file when it is opened by [`Stores::open_accounts_observing`].
    Accounts,
    Credentials,
    AccountOps,
    Sessions,
    /// The account events' own schema step (an operator command's; the server's account step has applied it already).
    AccountEvents,
}

impl Part {
    fn step(self) -> Step {
        match self {
            Part::Leases => Step::LeaseRecords,
            Part::KeyRecords => Step::KeyRecords,
            Part::Changes => Step::ChangeRecords,
            Part::Stages => Step::StageRecords,
            Part::Revisions => Step::RevisionCounters,
            Part::Recoveries => Step::RecoveryRecords,
            Part::Reviews => Step::ReviewRecords,
            Part::Deliveries => Step::DeliveryRecords,
            Part::Accounts | Part::Credentials | Part::AccountEvents => Step::AuthTables,
            Part::AccountOps => Step::AccountService,
            Part::Sessions => Step::Sessions,
        }
    }
}

/// What the server has configured of its transport; it decides which of the transport's records the server makes (as `main.rs` did: the
/// revision counters with the export spool, and the change, recovery, review and delivery records of the proposals with the artifact store too).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    /// No export spool: no fetches, no proposals.
    Off,
    /// An export spool and no artifact store: fetches, no proposals.
    Spool,
    /// Both: fetches and proposals.
    SpoolAndArtifacts,
}

impl Stores {
    /// Open (creating if absent) the database file at `path` and make **every** store over it (tests, and anything that wants them all). **Does
    /// not rewrite the file**: see [`open_accounts_observing`](Self::open_accounts_observing). The server and the operator's commands do not call this: they open
    /// what they use ([`open_server`](Self::open_server), [`open_parts`](Self::open_parts)).
    pub fn open(path: impl AsRef<Path>) -> Result<Self, OpenError> {
        let mut stores = Self::open_core(path)?;
        stores.fill_records(Transport::SpoolAndArtifacts)?;
        stores.fill_accounts(None)?;
        Ok(stores)
    }

    /// **The server's open, first part:** the stores of its records (the leases, the keys, the changes, the stages and, by what is configured,
    /// the transport's: see [`Transport`]), in the order the server always made them. **The account stores are not opened here**: the server
    /// opens them where it always did, after the start-up sweep of the creations ([`open_accounts_observing`](Self::open_accounts_observing)).
    pub fn open_server(path: impl AsRef<Path>, transport: Transport) -> Result<Self, OpenError> {
        let mut stores = Self::open_core(path)?;
        stores.fill_records(transport)?;
        Ok(stores)
    }

    /// **The server's open, second part:** the four account steps, the account store first and alone, **and the first start's rewrite of the
    /// database file** (IS-111) done here, once, when it is due: the room is checked first (a short disk is [`OpenError::NoRoomToRewrite`],
    /// nothing changed), and `observe` is told when the rewrite begins and ends. (The server's start-up sweep of the creations runs before this,
    /// as it always did.)
    pub fn open_accounts_observing(
        &mut self,
        observe: &mut dyn FnMut(RewriteEvent),
    ) -> Result<(), OpenError> {
        self.fill_accounts(Some(observe))
    }

    /// A private database that lives as long as the returned stores (tests), with every store. One database for all of them, so that foreign
    /// keys hold across stores. A test with racing callers or two handles uses [`open`](Self::open) on a temporary file.
    pub fn open_in_memory() -> Result<Self, OpenError> {
        let db = SqliteDb::open_in_memory().map_err(OpenError::Database)?;
        let mut stores = Self::core(db)?;
        stores.fill_records(Transport::SpoolAndArtifacts)?;
        stores.fill_accounts(None)?;
        Ok(stores)
    }

    /// Open the database file and the stores named by `parts`, in that order, and **no others** (an operator command opens the stores it uses).
    pub fn open_parts(path: impl AsRef<Path>, parts: &[Part]) -> Result<Self, OpenError> {
        let mut stores = Self::open_core(path)?;
        for part in parts {
            stores.add(*part)?;
        }
        Ok(stores)
    }

    /// Open the database file (creating it if absent; its first schema, the repositories and the memberships, is applied) and **nothing else**.
    /// A store that was not opened is over a private empty database: any call of it fails at once ("no such table"), and none can read or
    /// write the real file. [`add`](Self::add) opens one more.
    pub fn open_core(path: impl AsRef<Path>) -> Result<Self, OpenError> {
        Self::core(SqliteDb::open(path).map_err(OpenError::Database)?)
    }

    /// Open one more store, now (its schema step runs now). A caller whose steps depend on what it finds (`planeter operator key add`)
    /// opens each at the place it always did.
    pub fn add(&mut self, part: Part) -> Result<(), OpenError> {
        self.add_with(part, None)
    }

    fn core(db: SqliteDb) -> Result<Self, OpenError> {
        let unopened = SqliteDb::open_empty().map_err(OpenError::Database)?;
        let session_store = SqliteSessionStore::attach(unopened.clone());
        Ok(Self {
            repositories: Arc::new(SqliteRepositoryStore::new(db.clone())),
            memberships: Arc::new(SqliteMembershipStore::new(db.clone())),
            revisions: Arc::new(SqliteRevisions::attach(unopened.clone())),
            leases: Arc::new(SqliteLeaseRecords::attach(unopened.clone())),
            recoveries: Arc::new(SqliteRecoveries::attach(unopened.clone())),
            key_events: Arc::new(SqliteKeyEventStore::attach(unopened.clone())),
            stages: Arc::new(SqliteStageStore::attach(unopened.clone())),
            deliveries: Arc::new(SqliteDeliveryStore::attach(unopened.clone())),
            changes: Arc::new(SqliteChangeStore::attach(unopened.clone())),
            reviews: Arc::new(SqliteReviewStore::attach(unopened.clone())),
            accounts: Arc::new(SqliteAccountStore::attach(unopened.clone())),
            sessions: Arc::new(session_store.clone()),
            credentials: Arc::new(SqliteCredentialStore::attach(unopened.clone())),
            account_events: Arc::new(SqliteAccountEventStore::over(unopened.clone())),
            account_ops: Arc::new(SqliteAccountOps::attach(unopened)),
            accounts_migration: AccountsMigration::default(),
            session_store,
            db,
        })
    }

    /// The records of a server with this `transport`, in the order `main.rs` made them (every step, and the number of times, as it ran them):
    /// the lease records, the key records, the change records, the stage records, then with a spool the revision counters, and with an artifact
    /// store too the change records **a second time** (the server built that store twice: for the key records and for the proposals) and the
    /// recovery, review and delivery records. They are kept as they were: the schema-version release replaces them, not this one.
    fn fill_records(&mut self, transport: Transport) -> Result<(), OpenError> {
        for part in [Part::Leases, Part::KeyRecords, Part::Changes, Part::Stages] {
            self.add(part)?;
        }
        if transport != Transport::Off {
            self.add(Part::Revisions)?;
        }
        if transport == Transport::SpoolAndArtifacts {
            for part in [
                Part::Changes,
                Part::Recoveries,
                Part::Reviews,
                Part::Deliveries,
            ] {
                self.add(part)?;
            }
        }
        Ok(())
    }

    /// The account step **four times** (the account store, the credential store, the account operations and the session store each ran it).
    /// The account store comes first and **alone**: it is the one that rewrites (and refuses a short disk), and the credential store, which
    /// would drop the old table too, is not opened after a refusal.
    fn fill_accounts(
        &mut self,
        observe: Option<&mut dyn FnMut(RewriteEvent)>,
    ) -> Result<(), OpenError> {
        self.add_with(Part::Accounts, observe)?;
        for part in [Part::Credentials, Part::AccountOps, Part::Sessions] {
            self.add(part)?;
        }
        // Made without a step of its own: the account step above has applied the events schema (the server never had a store of its own for it).
        self.account_events = Arc::new(SqliteAccountEventStore::over(self.db.clone()));
        Ok(())
    }

    fn add_with(
        &mut self,
        part: Part,
        observe: Option<&mut dyn FnMut(RewriteEvent)>,
    ) -> Result<(), OpenError> {
        let db = self.db.clone();
        let failed = |e: &dyn std::fmt::Display| step(part.step())(e);
        match part {
            Part::Leases => {
                self.leases = Arc::new(SqliteLeaseRecords::new(db).map_err(|e| failed(&e))?)
            }
            Part::KeyRecords => {
                self.key_events = Arc::new(SqliteKeyEventStore::new(db).map_err(|e| failed(&e))?);
            }
            Part::Changes => {
                self.changes = Arc::new(SqliteChangeStore::new(db).map_err(|e| failed(&e))?)
            }
            Part::Stages => {
                self.stages = Arc::new(SqliteStageStore::new(db).map_err(|e| failed(&e))?)
            }
            Part::Revisions => {
                self.revisions = Arc::new(SqliteRevisions::new(db).map_err(|e| failed(&e))?);
            }
            Part::Recoveries => {
                self.recoveries = Arc::new(SqliteRecoveries::new(db).map_err(|e| failed(&e))?);
            }
            Part::Reviews => {
                self.reviews = Arc::new(SqliteReviewStore::new(db).map_err(|e| failed(&e))?)
            }
            Part::Deliveries => {
                self.deliveries = Arc::new(SqliteDeliveryStore::new(db).map_err(|e| failed(&e))?);
            }
            Part::Accounts => {
                let accounts = match observe {
                    Some(observe) => SqliteAccountStore::new_observing(db, observe),
                    None => SqliteAccountStore::new(db),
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
                    e => failed(&e),
                })?;
                self.accounts_migration = accounts.migration();
                self.accounts = Arc::new(accounts);
            }
            Part::Credentials => {
                self.credentials =
                    Arc::new(SqliteCredentialStore::new(db).map_err(|e| failed(&e))?);
            }
            Part::AccountOps => {
                // (The operator's commands say a backend failure of this step by the database's own words, without the error's prefix.)
                let ops = SqliteAccountOps::new(db).map_err(|e| match e {
                    planeter_auth::AccountError::Backend(message) => OpenError::Step {
                        step: Step::AccountService,
                        message,
                    },
                    e => failed(&e),
                })?;
                self.account_ops = Arc::new(ops);
            }
            Part::Sessions => {
                let sessions = SqliteSessionStore::new(db).map_err(|e| failed(&e))?;
                self.session_store = sessions.clone();
                self.sessions = Arc::new(sessions);
            }
            Part::AccountEvents => {
                self.account_events =
                    Arc::new(SqliteAccountEventStore::new(db).map_err(|e| failed(&e))?);
            }
        }
        Ok(())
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

    /// **Tests only:** the account store with its set-up writers (`upsert`, `disable`, `enable`, `link_oidc`), which are not part of the interface.
    #[cfg(feature = "test-support")]
    pub fn account_setup(&self) -> AccountSetup {
        SqliteAccountStore::new(self.db.clone()).expect("the account tables exist")
    }

    /// **Tests only:** the session store with its test-only opener (`create_unchecked`), which is not part of the interface; it is the store
    /// the server's `sessions` is (the same lifetime, the same database).
    #[cfg(feature = "test-support")]
    pub fn session_setup(&self) -> SessionSetup {
        self.session_store.clone()
    }

    /// **Tests only:** the account-event store with its set-up writer (`record`) and its whole read (`all`), which are not part of the interface.
    #[cfg(feature = "test-support")]
    pub fn account_event_setup(&self) -> EventSetup {
        SqliteAccountEventStore::over(self.db.clone())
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
