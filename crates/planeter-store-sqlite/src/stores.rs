//! **One way to open the store** (RFC 016 Amendment 1 §4): [`Stores`] holds every store of the server over one database, and
//! [`Stores::open`], [`Stores::open_server`], [`Stores::open_core`], [`Stores::open_parts`] and [`Stores::open_in_memory`] are the only functions that make them. Nothing outside this crate
//! names an engine type.
//!
//! **One open** (RFC 016 Amendment 2): every function that opens the database file **brings it to the schema version this program knows, or
//! refuses** ([`OpenError`]), whichever program calls it and whichever stores it names; the stores apply no schema. A [`Part`] names only which
//! stores to build over the file; a store that was not built is over a private empty database and fails at once if it is called.

use std::path::Path;
use std::sync::Arc;

use planeter_auth::{AccountEventStore, AccountOps, AccountStore, CredentialStore, SessionStore};
use planeter_store::{
    ChangeStore, DeliveryStore, KeyEventStore, LeaseRecordStore, MembershipStore, RecoveryStore,
    RepositoryStore, ReviewStore, RevisionStore, StageStore, StoreError,
};

use crate::migrate::Migrated;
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
    /// What the open of the file found and did for the accounts (counts only): the work of a migration that ran **at this open**, and the state of
    /// the handles (`colliding_accounts`), which is read at every open.
    pub accounts_migration: AccountsMigration,
    /// **The migration this open ran**, when it brought a file that had tables up to date (never for a fresh file, and never when nothing was
    /// pending): what the server's "brought up to date" line says.
    pub migrated: Option<Migrated>,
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

/// Why the stores could not be made. **Typed, so that the server and the operator's commands both say it in their own words** (the engine's
/// `Display` below is a plain English fallback: the words a person reads are the catalog's).
#[derive(Debug)]
pub enum OpenError {
    /// The database file could not be opened (or a statement of the open failed).
    Database(StoreError),
    /// The first start's rewrite of the database file has too little room: nothing was changed (IS-111).
    NoRoomToRewrite {
        needed: u64,
        found: u64,
        place: String,
    },
    /// **M-3:** the file is at a schema version above this program's (or the record names one it does not know). `applied_by` is the version of the
    /// program that applied the greatest one (a string of letters, digits and `.` `-` `+`, at most 40 characters). Nothing was changed.
    TooNew {
        found: u64,
        known: u64,
        applied_by: String,
    },
    /// **M-5:** bringing the file up to date needs `needed` bytes of free room in `place` and `free` is there. Nothing was changed.
    NoRoom {
        needed: u64,
        free: u64,
        place: String,
    },
    /// **M-9 (RFC 016 Amendment 3, S-4):** the file has a pending migration that is not additive: an older program could not open the file after it, so
    /// **no program's open runs it**; the act `planeter operator database upgrade --yes` does. `pending` are the numbers of every migration still to
    /// run, in order. **Nothing was changed.**
    NeedsUpgrade { pending: Vec<u64> },
    /// **M-2:** another program holds the database's write lock and did not let go within the wait. Nothing was changed.
    Busy,
    /// **M-1:** the record of schema versions is not of the form this program writes (a table of another shape, a gap, a name it does not know for a
    /// version it knows, a value that is not of the form). Never repaired, never printed. Nothing was changed.
    Damaged,
    /// A migration could not be completed: **the whole of it was rolled back** (the file is as it was). `detail` is the engine's own text, for a log;
    /// the program's words are the `Display`'s.
    MigrationFailed {
        version: u64,
        name: &'static str,
        detail: String,
    },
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
            OpenError::TooNew {
                found,
                known,
                applied_by,
            } => write!(
                f,
                "this database was made by planeter {applied_by} (schema version {found}); this planeter knows schema version {known}. Nothing was changed."
            ),
            OpenError::NoRoom {
                needed,
                free,
                place,
            } => write!(
                f,
                "bringing the database up to date needs {needed} bytes of free room in {place}; {free} bytes are free. Nothing was changed."
            ),
            OpenError::NeedsUpgrade { .. } => f.write_str(
                "this database needs an upgrade that an older planeter cannot undo. Take a copy of it first, then run: planeter operator database upgrade --yes. Nothing was changed.",
            ),
            OpenError::Busy => f.write_str(
                "another program is bringing this database up to date. Try again in a moment. Nothing was changed.",
            ),
            OpenError::Damaged => f.write_str(
                "the database's record of its schema versions (the table schema_migrations) is damaged or was changed by hand, so this planeter cannot tell which schema version the database is at. Nothing was changed.",
            ),
            OpenError::MigrationFailed { version, name, .. } => write!(
                f,
                "bringing the database up to date failed at migration {version} ({name}), and all of that migration was undone. Nothing was changed."
            ),
        }
    }
}

impl std::error::Error for OpenError {}

/// One store that a caller builds **beyond the core** ([`Stores::open_core`]). **It makes no table** (the open has made the whole schema): a caller names
/// the parts it uses, and no others are built (a store that was not built fails at once if it is called).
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
    /// Open (creating if absent) the database file at `path`, **bring it to the schema version this program knows, or refuse**, and build **every**
    /// store over it (tests, and anything that wants them all). **Does not rewrite the file**: see
    /// [`open_accounts_observing`](Self::open_accounts_observing). The server and the operator's commands do not call this: they build what they
    /// use ([`open_server`](Self::open_server), [`open_parts`](Self::open_parts)).
    pub fn open(path: impl AsRef<Path>) -> Result<Self, OpenError> {
        let mut stores = Self::open_core(path)?;
        stores.fill_records(Transport::SpoolAndArtifacts)?;
        stores.fill_accounts(None)?;
        Ok(stores)
    }

    /// **The server's open, first part:** the file brought to the schema version (**the server is the program whose migration asks for the room of the
    /// rewrite that follows it**, so that a short disk is refused before the old `sessions` table is dropped) and the stores of its records (the leases,
    /// the keys, the changes, the stages and, by what is configured, the transport's: see [`Transport`]). **The account stores are not built here**: the
    /// server builds them where it always did, after the start-up sweep of the creations ([`open_accounts_observing`](Self::open_accounts_observing)).
    pub fn open_server(path: impl AsRef<Path>, transport: Transport) -> Result<Self, OpenError> {
        let mut stores = Self::core(SqliteDb::open_typed(path.as_ref(), true)?)?;
        stores.fill_records(transport)?;
        Ok(stores)
    }

    /// **The server's open, second part:** the account stores, the account store first and alone, **and the first start's rewrite of the database
    /// file** (IS-111) done here, once, when it is due: the room is checked first (a short disk is [`OpenError::NoRoomToRewrite`], nothing changed),
    /// and `observe` is told when the rewrite begins and ends. (The server's start-up sweep of the creations runs before this, as it always did.)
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

    /// Open the database file and build the stores named by `parts`, in that order, and **no others** (an operator command builds the stores it uses).
    pub fn open_parts(path: impl AsRef<Path>, parts: &[Part]) -> Result<Self, OpenError> {
        let mut stores = Self::open_core(path)?;
        for part in parts {
            stores.add(*part)?;
        }
        Ok(stores)
    }

    /// Open the database file (creating it if absent), **bring it to the schema version this program knows, or refuse**, and build **nothing
    /// else**. A store that was not built is over a private empty database: any call of it fails at once ("no such table"), and none can read
    /// or write the real file. [`add`](Self::add) builds one more.
    pub fn open_core(path: impl AsRef<Path>) -> Result<Self, OpenError> {
        Self::core(SqliteDb::open_typed(path.as_ref(), false)?)
    }

    /// Build one more store over the file, now. It makes no table (the open made them all).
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
            accounts_migration: db.accounts_migration(),
            migrated: db.migrated(),
            session_store,
            db,
        })
    }

    /// The records of a server with this `transport`: the lease records, the key records, the change records, the stage records, then with a spool
    /// the revision counters, and with an artifact store too the recovery, review and delivery records.
    fn fill_records(&mut self, transport: Transport) -> Result<(), OpenError> {
        for part in [Part::Leases, Part::KeyRecords, Part::Changes, Part::Stages] {
            self.add(part)?;
        }
        if transport != Transport::Off {
            self.add(Part::Revisions)?;
        }
        if transport == Transport::SpoolAndArtifacts {
            for part in [Part::Recoveries, Part::Reviews, Part::Deliveries] {
                self.add(part)?;
            }
        }
        Ok(())
    }

    /// The account stores, the account store first and alone: it is the one that rewrites (and refuses a short disk), and the credential store is
    /// not built after a refusal.
    fn fill_accounts(
        &mut self,
        observe: Option<&mut dyn FnMut(RewriteEvent)>,
    ) -> Result<(), OpenError> {
        self.add_with(Part::Accounts, observe)?;
        for part in [Part::Credentials, Part::AccountOps, Part::Sessions] {
            self.add(part)?;
        }
        self.account_events = Arc::new(SqliteAccountEventStore::over(self.db.clone()));
        Ok(())
    }

    fn add_with(
        &mut self,
        part: Part,
        observe: Option<&mut dyn FnMut(RewriteEvent)>,
    ) -> Result<(), OpenError> {
        let db = self.db.clone();
        // None of these makes a table: a constructor's only failure is a store call that could not be made (kept as the engine's own text).
        let failed =
            |e: &dyn std::fmt::Display| OpenError::Database(StoreError::Backend(e.to_string()));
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
                // (The operator's commands say a backend failure by the database's own words, without the error's prefix.)
                let ops = SqliteAccountOps::new(db).map_err(|e| match e {
                    planeter_auth::AccountError::Backend(message) => {
                        OpenError::Database(StoreError::Backend(message))
                    }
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
