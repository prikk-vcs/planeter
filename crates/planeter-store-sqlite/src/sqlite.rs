//! The SQLite backend (RFC 001 IQ-4; M1 pre-tag item 2): [`SqliteDb`] — one bundled-SQLite connection
//! behind a mutex, opened at the schema version this program knows (RFC 016 Amendment 2) — and the [`SqliteRepositoryStore`] /
//! [`SqliteMembershipStore`] implementations over it. Caller-invisible: they implement the traits of
//! `planeter-store`.
//!
//! Layering: this crate owns the connection and every table. **The open is the one place the schema is made** (`migrate`, `baseline`): the
//! stores apply none.
//!
//! Concurrency: a single process serializes access through the mutex (SQLite is not a multi-writer
//! database); WAL mode lets readers proceed during a write. A `busy_timeout` covers the rare lock wait.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::{Connection, OptionalExtension, params};

use crate::auth::{AccountsMigration, key_held_by_another};
use crate::baseline;
use crate::ints::{from_db, to_db};
use crate::key_events::insert as insert_key_event;
use crate::migrate::{self, Migrated, Opened};
use crate::stores::OpenError;
use planeter_core::creation::handle_key;
use planeter_store::store::Result;
use planeter_store::{
    KeyEvent, MembershipStore, OrgId, OrgRole, Owner, ProposalPolicy, RepoId, RepositoryRecord,
    RepositoryStore, Reservation, Role, StoreError, Subject, TeamId, UserId, Visibility,
};

/// A shared SQLite database handle (cheap to clone; one connection behind a mutex).
#[derive(Clone)]
pub struct SqliteDb {
    conn: Arc<Mutex<Connection>>,
    /// The database file, when there is one (an in-memory database has none).
    path: Option<PathBuf>,
    /// What the open found and did (the migration that brought the file up to date, if there was one; the state of the account handles).
    opened: Arc<Opened>,
}

/// The registry an open uses: **production's, always, unless a test chose another** (`testing`, the `test-support` feature: a thread's choice, or a
/// debug build's `PLANETER_TEST_REGISTRY`). A release build has no such code.
pub(crate) fn registry_in_use() -> &'static [migrate::Migration] {
    #[cfg(feature = "test-support")]
    if let Some(chosen) = crate::testing::chosen() {
        return chosen;
    }
    baseline::REGISTRY
}

/// How long a program waits for another's write lock before it says so ([`OpenError::Busy`]): the connection's busy timeout.
const BUSY_TIMEOUT_MS: u64 = 5000;

impl SqliteDb {
    /// Open (creating if absent) the database file at `path`, set WAL + busy timeout, and **bring the file to the schema version this program
    /// knows, or refuse** (RFC 016 Amendment 2: the stores apply no schema; this is the one open). A refusal is the error's own words; the
    /// typed form is [`Stores`](crate::Stores)'s [`OpenError`].
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::open_typed(path.as_ref(), false).map_err(|e| match e {
            OpenError::Database(e) => e,
            e => StoreError::Backend(e.to_string()),
        })
    }

    /// The typed open: `for_server` is the server's own (the only program that rewrites the file after a migration, so the only one whose
    /// migration asks for the rewrite's room too).
    pub(crate) fn open_typed(
        path: &Path,
        for_server: bool,
    ) -> std::result::Result<Self, OpenError> {
        Self::open_with(
            path,
            for_server,
            BUSY_TIMEOUT_MS,
            &migrate::free_space,
            registry_in_use(),
        )
    }

    /// **Tests only:** the open with the busy timeout in milliseconds, the answer to "how much room is free in this directory" and whether the caller
    /// is the server, chosen by the test; and the typed refusal.
    #[cfg(feature = "test-support")]
    pub fn open_probing(
        path: impl AsRef<Path>,
        for_server: bool,
        busy_ms: u64,
        free: &dyn Fn(&Path) -> Option<u64>,
    ) -> std::result::Result<Self, OpenError> {
        Self::open_with(path.as_ref(), for_server, busy_ms, free, registry_in_use())
    }

    pub(crate) fn open_with(
        path: &Path,
        for_server: bool,
        busy_ms: u64,
        free: migrate::FreeSpace<'_>,
        registry: &[migrate::Migration],
    ) -> std::result::Result<Self, OpenError> {
        let conn = Connection::open(path).map_err(open_error)?;
        Self::init(
            conn,
            Some(path.to_path_buf()),
            for_server,
            busy_ms,
            free,
            registry,
        )
    }

    /// **Tests only (unit):** an in-memory database made from a connection the test has already put old tables in: the one open runs over it.
    #[cfg(test)]
    pub(crate) fn open_over(conn: Connection) -> std::result::Result<Self, OpenError> {
        Self::init(
            conn,
            None,
            false,
            BUSY_TIMEOUT_MS,
            &migrate::free_space,
            registry_in_use(),
        )
    }

    /// The database file, or `None` for an in-memory database.
    pub(crate) fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// What the account step of the open found and did (counts only; see [`AccountsMigration`]).
    pub(crate) fn accounts_migration(&self) -> AccountsMigration {
        self.opened.accounts
    }

    /// The migration this open ran, when it brought a file that had tables up to date. (Public **only** with the `test-support` feature, for the race
    /// test; the crate's own callers read it through [`Stores`](crate::Stores).)
    #[cfg(feature = "test-support")]
    pub fn migrated(&self) -> Option<Migrated> {
        self.opened.migrated
    }

    /// The migration this open ran, when it brought a file that had tables up to date.
    #[cfg(not(feature = "test-support"))]
    pub(crate) fn migrated(&self) -> Option<Migrated> {
        self.opened.migrated
    }

    /// An in-memory database (tests/dev). State lives only as long as this handle.
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().map_err(backend)?;
        Self::init(
            conn,
            None,
            false,
            BUSY_TIMEOUT_MS,
            &migrate::free_space,
            baseline::REGISTRY,
        )
        .map_err(|e| match e {
            OpenError::Database(e) => e,
            e => StoreError::Backend(e.to_string()),
        })
    }

    /// A private in-memory database with **no table at all** (not even the schema version record, so that it adds no schema step of its own):
    /// the one that the stores a caller did not open are over ([`crate::Stores::open_core`]), so that every call of them fails at once.
    pub(crate) fn open_empty() -> Result<Self> {
        let conn = Connection::open_in_memory().map_err(backend)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            path: None,
            opened: Arc::new(Opened::default()),
        })
    }

    fn init(
        conn: Connection,
        path: Option<PathBuf>,
        for_server: bool,
        busy_ms: u64,
        free: migrate::FreeSpace<'_>,
        registry: &[migrate::Migration],
    ) -> std::result::Result<Self, OpenError> {
        // The wait comes first, so that no later statement of the open fails at once on another program's lock.
        conn.execute_batch(&format!("PRAGMA busy_timeout = {busy_ms};"))
            .map_err(open_error)?;
        // **The switch to the log mode of a file that is new** is the one statement of an open that SQLite may answer "busy" at once, whatever the
        // wait (it holds a read lock while it asks for the write lock the other program has: waiting would be a deadlock, so it does not wait). Two
        // programs that open one empty path at once meet it; the one that lost asks again, until the wait it was given has passed (RFC 016 Amendment 3,
        // G2.1: both end at version 2).
        let started = std::time::Instant::now();
        loop {
            match conn.execute_batch("PRAGMA journal_mode = WAL;") {
                Ok(()) => break,
                Err(e)
                    if matches!(
                        e.sqlite_error_code(),
                        Some(
                            rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
                        )
                    ) && started.elapsed() < std::time::Duration::from_millis(busy_ms) =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(e) => return Err(open_error(e)),
            }
        }
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(open_error)?;
        let mut opened = migrate::bring_up(
            &conn,
            &migrate::Settings {
                path: path.as_deref(),
                registry,
                free,
                // the server rewrites the file itself, right after the migrations (the act leaves the rewrite to the server's first start)
                rewrite_follows: for_server,
            },
        )?;
        // The state of the handles, **read** (never written) at every open: the start-up line and `operator account list --check` report it.
        if registry
            .first()
            .is_some_and(|m| m.name == baseline::BASELINE.name)
        {
            opened.accounts.colliding_accounts = crate::auth::colliding_accounts(&conn)
                .map_err(|e| OpenError::Database(StoreError::Backend(e.to_string())))?;
        }
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            path,
            opened: Arc::new(opened),
        })
    }

    /// Lock the connection. **Crate-private**; with the `test-support` feature (enabled by this crate's own tests and by the tests of other
    /// crates through [`crate::Stores::connection`], never by a production build) it is public, so that a test can read or change a row.
    ///
    /// **Every store of this crate reaches its connection through this one function**, so under `test-support` it is also where the **call hook**
    /// ([`crate::set_call_hook`]) is called: a test of the web server sees every store call and says on which thread it was made (RFC 016 D-6).
    #[cfg(feature = "test-support")]
    pub fn lock(&self) -> Result<MutexGuard<'_, Connection>> {
        if let Some(hook) = *CALL_HOOK.read().unwrap_or_else(|e| e.into_inner()) {
            hook();
        }
        self.lock_connection()
    }

    /// Lock the connection (crate-private without the `test-support` feature).
    #[cfg(not(feature = "test-support"))]
    pub(crate) fn lock(&self) -> Result<MutexGuard<'_, Connection>> {
        self.lock_connection()
    }

    /// The connection **without** the call hook: the test's own channel to a row ([`crate::Stores::connection`]), which is not a store call.
    #[cfg(feature = "test-support")]
    pub(crate) fn lock_unhooked(&self) -> Result<MutexGuard<'_, Connection>> {
        self.lock_connection()
    }

    fn lock_connection(&self) -> Result<MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| StoreError::Backend("sqlite connection lock poisoned".to_owned()))
    }
}

/// What is called at every store call (`test-support` only; see [`SqliteDb::lock`]).
#[cfg(feature = "test-support")]
pub(crate) static CALL_HOOK: std::sync::RwLock<Option<fn()>> = std::sync::RwLock::new(None);

/// **Tests only** (the `test-support` feature): call `hook` at every store call of this process, before the call takes the connection (`None`
/// takes the hook away). It lets a test of `planeter-web` fail a store call that is made on a thread that polls a request instead of on the
/// blocking pool through the door (RFC 016 D-6). The hook is called with no lock held and must not call a store.
#[cfg(feature = "test-support")]
pub fn set_call_hook(hook: Option<fn()>) {
    *CALL_HOOK.write().unwrap_or_else(|e| e.into_inner()) = hook;
}

/// Map any rusqlite error to a backend error.
pub fn backend(e: rusqlite::Error) -> StoreError {
    StoreError::Backend(e.to_string())
}

/// An error of the first calls of an open: another program's lock is `Busy` (the waiter that gave up), anything else is the database's own.
pub(crate) fn open_error(e: rusqlite::Error) -> OpenError {
    match e.sqlite_error_code() {
        Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked) => {
            OpenError::Busy
        }
        _ => OpenError::Database(backend(e)),
    }
}

pub(crate) const STORE_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS repositories (
    repo_id              TEXT PRIMARY KEY,
    owner_kind           TEXT NOT NULL,      -- 'user' | 'org'
    owner                TEXT NOT NULL,
    name                 TEXT NOT NULL,
    visibility           TEXT NOT NULL,      -- 'public' | 'internal' | 'private'
    created_at           INTEGER NOT NULL,
    prikk_format_version TEXT,
    path                 TEXT NOT NULL,
    proposals            TEXT NOT NULL DEFAULT 'members',   -- 'members' | 'any-authenticated' (RFC 005 D-9)
    UNIQUE (owner_kind, owner, name)
);
CREATE TABLE IF NOT EXISTS repo_grants (
    subject_kind TEXT NOT NULL,              -- 'user' | 'team'
    subject      TEXT NOT NULL,
    repo_id      TEXT NOT NULL,
    role         TEXT NOT NULL,              -- 'read' | 'write' | 'maintain' | 'admin'
    PRIMARY KEY (subject_kind, subject, repo_id)
);
CREATE TABLE IF NOT EXISTS teams (
    team TEXT PRIMARY KEY,
    org  TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS team_members (
    user TEXT NOT NULL,
    team TEXT NOT NULL,
    PRIMARY KEY (user, team)
);
CREATE TABLE IF NOT EXISTS org_roles (
    user TEXT NOT NULL,
    org  TEXT NOT NULL,
    role TEXT NOT NULL,                      -- 'member' | 'admin'
    PRIMARY KEY (user, org)
);
";

// -- encoding helpers (stable text forms; never Debug output) --

fn owner_parts(o: &Owner) -> (&'static str, &str) {
    match o {
        Owner::User(h) => ("user", h),
        Owner::Org(h) => ("org", h),
    }
}
fn owner_from(kind: &str, handle: String) -> Result<Owner> {
    match kind {
        "user" => Ok(Owner::User(handle)),
        "org" => Ok(Owner::Org(handle)),
        other => Err(StoreError::Backend(format!("bad owner_kind {other:?}"))),
    }
}
fn vis_str(v: Visibility) -> &'static str {
    match v {
        Visibility::Public => "public",
        Visibility::Internal => "internal",
        Visibility::Private => "private",
    }
}
fn vis_from(s: &str) -> Result<Visibility> {
    match s {
        "public" => Ok(Visibility::Public),
        "internal" => Ok(Visibility::Internal),
        "private" => Ok(Visibility::Private),
        other => Err(StoreError::Backend(format!("bad visibility {other:?}"))),
    }
}
fn proposals_from(s: &str) -> Result<ProposalPolicy> {
    ProposalPolicy::parse(s).map_err(|e| StoreError::Backend(e.to_string()))
}
fn role_str(r: Role) -> &'static str {
    match r {
        Role::Read => "read",
        Role::Write => "write",
        Role::Maintain => "maintain",
        Role::Admin => "admin",
    }
}
fn role_from(s: &str) -> Result<Role> {
    match s {
        "read" => Ok(Role::Read),
        "write" => Ok(Role::Write),
        "maintain" => Ok(Role::Maintain),
        "admin" => Ok(Role::Admin),
        other => Err(StoreError::Backend(format!("bad role {other:?}"))),
    }
}
fn org_role_str(r: OrgRole) -> &'static str {
    match r {
        OrgRole::Member => "member",
        OrgRole::Admin => "admin",
    }
}
fn org_role_from(s: &str) -> Result<OrgRole> {
    match s {
        "member" => Ok(OrgRole::Member),
        "admin" => Ok(OrgRole::Admin),
        other => Err(StoreError::Backend(format!("bad org role {other:?}"))),
    }
}

// ----------------------------------------------------------------------------
// RepositoryStore
// ----------------------------------------------------------------------------

/// [`RepositoryStore`] over SQLite.
#[derive(Clone)]
pub struct SqliteRepositoryStore {
    db: SqliteDb,
}

impl SqliteRepositoryStore {
    pub fn new(db: SqliteDb) -> Self {
        Self { db }
    }

    fn row_to_record(row: &rusqlite::Row<'_>) -> rusqlite::Result<RepoRow> {
        Ok((
            row.get(0)?,
            row.get(1)?,
            row.get(2)?,
            row.get(3)?,
            row.get(4)?,
            row.get(5)?,
            row.get(6)?,
            row.get(7)?,
            row.get(8)?,
        ))
    }

    fn decode(
        (repo_id, owner_kind, owner, name, visibility, created_at, fmt, path, proposals): RepoRow,
    ) -> Result<RepositoryRecord> {
        Ok(RepositoryRecord {
            repo_id: RepoId::new(repo_id),
            owner: owner_from(&owner_kind, owner)?,
            name,
            visibility: vis_from(&visibility)?,
            created_at: from_db(created_at)?,
            prikk_format_version: fmt,
            proposals: proposals_from(&proposals)?,
            path: PathBuf::from(path),
        })
    }
}

/// One `repositories` row, in column order: repo_id, owner_kind, owner, name, visibility,
/// created_at, prikk_format_version, path, proposals.
type RepoRow = (
    String,
    String,
    String,
    String,
    String,
    i64,
    Option<String>,
    String,
    String,
);

const SELECT_REPO: &str = "SELECT repo_id, owner_kind, owner, name, visibility, created_at, \
                           prikk_format_version, path, proposals FROM repositories";

/// Only the `ready` rows: a `creating` repository is invisible to every read by id, name or owner.
const READY: &str = "state = 'ready'";

/// What [`SqliteRepositoryStore::place`] found.
enum Placed {
    Done,
    IdTaken,
    NameTaken,
    AtLimit { owned: u64 },
}

impl SqliteRepositoryStore {
    /// Insert `record` in the state `creating` **in one transaction that takes the write lock first** (RFC 016 Amendment 1 R-2): the
    /// owner's limit (when there is one; counted as [`RepositoryStore::count_owned`] counts), a taken id and a taken `owner/name` (in either state)
    /// are looked at, and the row is written, with no other writer between, on any handle. The checks are explicit so that the answer names what
    /// is taken; a constraint failure of the insert itself (which no other writer can now cause) is read as the same answers.
    fn place(&self, record: RepositoryRecord, owner_limit: Option<u64>) -> Result<Placed> {
        let mut conn = self.db.lock()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(backend)?;
        let (kind, handle) = owner_parts(&record.owner);
        if let Some(limit) = owner_limit {
            let n: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM repositories WHERE owner_kind = ?1 AND owner = ?2",
                    params![kind, handle],
                    |r| r.get(0),
                )
                .map_err(backend)?;
            let owned = from_db(n)?;
            if owned >= limit {
                return Ok(Placed::AtLimit { owned });
            }
        }
        // Explicit conflict checks, so the answer names what is taken (a bare constraint failure would not).
        let by_id: Option<String> = tx
            .query_row(
                "SELECT repo_id FROM repositories WHERE repo_id = ?1",
                params![record.repo_id.as_str()],
                |r| r.get(0),
            )
            .optional()
            .map_err(backend)?;
        if by_id.is_some() {
            return Ok(Placed::IdTaken);
        }
        let by_name: Option<String> = tx
            .query_row(
                "SELECT repo_id FROM repositories WHERE owner_kind = ?1 AND owner = ?2 AND name = ?3",
                params![kind, handle, record.name],
                |r| r.get(0),
            )
            .optional()
            .map_err(backend)?;
        if by_name.is_some() {
            return Ok(Placed::NameTaken);
        }
        // The rule (I-3 widened): the owner's key is not held by another principal (an account, an organization, or an owner of another spelling or kind).
        // In production no path reaches this (an owner is an account); it is the shape the organization lifecycle and a second engine need. The existing
        // answer for a name that is taken is the one it gets.
        let key = handle_key(handle);
        if key_held_by_another(&tx, &key, kind, handle).map_err(backend)? {
            return Ok(Placed::NameTaken);
        }
        tx.execute(
            "INSERT INTO repositories (repo_id, owner_kind, owner, name, visibility, created_at, \
             prikk_format_version, path, proposals, state, owner_key) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'creating', ?10)",
            params![
                record.repo_id.as_str(),
                kind,
                handle,
                record.name,
                vis_str(record.visibility),
                to_db(record.created_at)?,
                record.prikk_format_version,
                record.path.to_string_lossy().into_owned(),
                record.proposals.as_str(),
                key,
            ],
        )
        .map_err(backend)?;
        tx.commit().map_err(backend)?;
        Ok(Placed::Done)
    }
}

impl RepositoryStore for SqliteRepositoryStore {
    fn get(&self, repo_id: &RepoId) -> Result<Option<RepositoryRecord>> {
        let conn = self.db.lock()?;
        let row = conn
            .query_row(
                &format!("{SELECT_REPO} WHERE repo_id = ?1 AND {READY}"),
                params![repo_id.as_str()],
                Self::row_to_record,
            )
            .optional()
            .map_err(backend)?;
        row.map(Self::decode).transpose()
    }

    fn resolve(&self, owner: &Owner, name: &str) -> Result<Option<RepoId>> {
        let conn = self.db.lock()?;
        let (kind, handle) = owner_parts(owner);
        let id: Option<String> = conn
            .query_row(
                "SELECT repo_id FROM repositories WHERE owner_kind = ?1 AND owner = ?2 AND name = ?3 \
                 AND state = 'ready'",
                params![kind, handle, name],
                |r| r.get(0),
            )
            .optional()
            .map_err(backend)?;
        Ok(id.map(RepoId::new))
    }

    fn delete(&self, repo_id: &RepoId) -> Result<()> {
        let conn = self.db.lock()?;
        let n = conn
            .execute(
                "DELETE FROM repositories WHERE repo_id = ?1",
                params![repo_id.as_str()],
            )
            .map_err(backend)?;
        if n == 0 {
            Err(StoreError::NotFound)
        } else {
            Ok(())
        }
    }

    fn reserve(&self, record: RepositoryRecord, owner_limit: Option<u64>) -> Result<Reservation> {
        Ok(match self.place(record, owner_limit)? {
            Placed::Done => Reservation::Reserved,
            Placed::IdTaken => Reservation::IdTaken,
            Placed::NameTaken => Reservation::NameTaken,
            Placed::AtLimit { owned } => Reservation::OwnerAtLimit { owned },
        })
    }

    fn mark_ready(&self, repo_id: &RepoId, key_events: &[KeyEvent]) -> Result<()> {
        let checked: Vec<KeyEvent> = key_events
            .iter()
            .map(KeyEvent::checked)
            .collect::<Result<_>>()?;
        if checked.iter().any(|e| &e.repo_id != repo_id) {
            return Err(StoreError::Invalid(
                "an event of another repository".to_owned(),
            ));
        }
        // One transaction: the repository becomes ready and its first events are written, or neither (RFC 016 Amendment 1 R-2). The row count of
        // the conditional update is the answer: a second call changes no row and writes no event.
        let mut conn = self.db.lock()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(backend)?;
        let n = tx
            .execute(
                "UPDATE repositories SET state = 'ready' WHERE repo_id = ?1 AND state = 'creating'",
                params![repo_id.as_str()],
            )
            .map_err(backend)?;
        if n != 1 {
            return Err(StoreError::NotFound);
        }
        for e in &checked {
            insert_key_event(&tx, e)?;
        }
        tx.commit().map_err(backend)?;
        Ok(())
    }

    fn creating(&self) -> Result<Vec<RepositoryRecord>> {
        let conn = self.db.lock()?;
        let mut stmt = conn
            .prepare(&format!(
                "{SELECT_REPO} WHERE state = 'creating' ORDER BY repo_id"
            ))
            .map_err(backend)?;
        let rows = stmt.query_map([], Self::row_to_record).map_err(backend)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(Self::decode(row.map_err(backend)?)?);
        }
        Ok(out)
    }

    fn known_ids(&self) -> Result<Vec<RepoId>> {
        let conn = self.db.lock()?;
        let mut stmt = conn
            .prepare("SELECT repo_id FROM repositories ORDER BY repo_id")
            .map_err(backend)?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(backend)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(RepoId::new(row.map_err(backend)?));
        }
        Ok(out)
    }

    fn count_owned(&self, owner: &Owner) -> Result<u64> {
        let conn = self.db.lock()?;
        let (kind, handle) = owner_parts(owner);
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM repositories WHERE owner_kind = ?1 AND owner = ?2",
                params![kind, handle],
                |r| r.get(0),
            )
            .map_err(backend)?;
        from_db(n)
    }
}

// ----------------------------------------------------------------------------
// MembershipStore
// ----------------------------------------------------------------------------

/// [`MembershipStore`] over SQLite, with the writer methods the tests use to set a world up.
#[derive(Clone)]
pub struct SqliteMembershipStore {
    db: SqliteDb,
}

impl SqliteMembershipStore {
    pub fn new(db: SqliteDb) -> Self {
        Self { db }
    }

    /// Grant `subject` at least the role on `repo_id` (raising it if a lower grant exists, never lowering): **one transaction that takes the write
    /// lock first** (RFC 016 Amendment 1 R-2), so the read of the stored role and the write of the greater are one step on any handle.
    pub fn grant_repo_role(&self, subject: Subject, repo_id: RepoId, role: Role) -> Result<()> {
        let mut conn = self.db.lock()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(backend)?;
        let (kind, id) = match &subject {
            Subject::User(u) => ("user", u.as_str().to_owned()),
            Subject::Team(t) => ("team", t.as_str().to_owned()),
        };
        let current: Option<String> = tx
            .query_row(
                "SELECT role FROM repo_grants WHERE subject_kind = ?1 AND subject = ?2 AND repo_id = ?3",
                params![kind, id, repo_id.as_str()],
                |r| r.get(0),
            )
            .optional()
            .map_err(backend)?;
        let effective = match current {
            Some(c) => role.max(role_from(&c)?),
            None => role,
        };
        tx.execute(
            "INSERT INTO repo_grants (subject_kind, subject, repo_id, role) VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT(subject_kind, subject, repo_id) DO UPDATE SET role = excluded.role",
            params![kind, id, repo_id.as_str(), role_str(effective)],
        )
        .map_err(backend)?;
        tx.commit().map_err(backend)?;
        Ok(())
    }

    /// Take away the direct grant of `subject` on `repo_id` (a no-op when there is none). A writer for tests, like the others here: the
    /// accounts' own operation (`AccountOps::revoke_role`) needs an account record, which a test world that only sets grants does not have.
    pub fn revoke_repo_role(&self, subject: Subject, repo_id: RepoId) -> Result<()> {
        let (kind, id) = match &subject {
            Subject::User(u) => ("user", u.as_str().to_owned()),
            Subject::Team(t) => ("team", t.as_str().to_owned()),
        };
        self.db
            .lock()?
            .execute(
                "DELETE FROM repo_grants WHERE subject_kind = ?1 AND subject = ?2 AND repo_id = ?3",
                params![kind, id, repo_id.as_str()],
            )
            .map_err(backend)?;
        Ok(())
    }

    /// **A team of an organization** (an upsert: a team moved to another organization takes that organization's key **in the same statement**). The
    /// rule (I-3 widened) is checked in the same transaction: an organization whose key another principal holds is refused with
    /// [`StoreError::Invalid`] (the store's "a value I refuse to keep"; no path of production reaches it: organizations have no lifecycle yet).
    pub fn create_team(&self, team: TeamId, org: OrgId) -> Result<()> {
        let mut conn = self.db.lock()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(backend)?;
        let key = handle_key(org.as_str());
        if key_held_by_another(&tx, &key, "org", org.as_str()).map_err(backend)? {
            return Err(handle_held());
        }
        tx.execute(
            "INSERT INTO teams (team, org, org_key) VALUES (?1, ?2, ?3) \
             ON CONFLICT(team) DO UPDATE SET org = excluded.org, org_key = excluded.org_key",
            params![team.as_str(), org.as_str(), key],
        )
        .map_err(backend)?;
        tx.commit().map_err(backend)?;
        Ok(())
    }

    pub fn add_team_member(&self, user: UserId, team: TeamId) -> Result<()> {
        self.db
            .lock()?
            .execute(
                "INSERT OR IGNORE INTO team_members (user, team) VALUES (?1, ?2)",
                params![user.as_str(), team.as_str()],
            )
            .map_err(backend)?;
        Ok(())
    }

    /// A user's role in an organization (an upsert of the role). The organization's key is stored with the row; the rule is checked as in
    /// [`SqliteMembershipStore::create_team`].
    pub fn set_org_role(&self, user: UserId, org: OrgId, role: OrgRole) -> Result<()> {
        let mut conn = self.db.lock()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(backend)?;
        let key = handle_key(org.as_str());
        if key_held_by_another(&tx, &key, "org", org.as_str()).map_err(backend)? {
            return Err(handle_held());
        }
        tx.execute(
            "INSERT INTO org_roles (user, org, role, org_key) VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT(user, org) DO UPDATE SET role = excluded.role",
            params![user.as_str(), org.as_str(), org_role_str(role), key],
        )
        .map_err(backend)?;
        tx.commit().map_err(backend)?;
        Ok(())
    }
}

/// The refusal of a writer of an organization when another principal holds the handle's key (a constant sentence: no value of the file in it).
fn handle_held() -> StoreError {
    StoreError::Invalid(
        "handle taken: another account, organization or repository owner holds this handle"
            .to_owned(),
    )
}

impl MembershipStore for SqliteMembershipStore {
    fn direct_repo_grants(&self, user: &UserId, repo_id: &RepoId) -> Result<Vec<Role>> {
        let conn = self.db.lock()?;
        let role: Option<String> = conn
            .query_row(
                "SELECT role FROM repo_grants WHERE subject_kind = 'user' AND subject = ?1 AND repo_id = ?2",
                params![user.as_str(), repo_id.as_str()],
                |r| r.get(0),
            )
            .optional()
            .map_err(backend)?;
        role.map(|r| role_from(&r))
            .transpose()
            .map(|o| o.into_iter().collect())
    }

    fn team_repo_grants(&self, user: &UserId, org: &OrgId, repo_id: &RepoId) -> Result<Vec<Role>> {
        let conn = self.db.lock()?;
        let mut stmt = conn
            .prepare(
                "SELECT g.role FROM repo_grants g \
                 JOIN team_members m ON m.team = g.subject AND g.subject_kind = 'team' \
                 JOIN teams t ON t.team = m.team \
                 WHERE m.user = ?1 AND t.org = ?2 AND g.repo_id = ?3",
            )
            .map_err(backend)?;
        let rows = stmt
            .query_map(
                params![user.as_str(), org.as_str(), repo_id.as_str()],
                |r| r.get::<_, String>(0),
            )
            .map_err(backend)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(role_from(&r.map_err(backend)?)?);
        }
        Ok(out)
    }

    fn org_role(&self, user: &UserId, org: &OrgId) -> Result<Option<OrgRole>> {
        let conn = self.db.lock()?;
        let role: Option<String> = conn
            .query_row(
                "SELECT role FROM org_roles WHERE user = ?1 AND org = ?2",
                params![user.as_str(), org.as_str()],
                |r| r.get(0),
            )
            .optional()
            .map_err(backend)?;
        role.map(|r| org_role_from(&r)).transpose()
    }

    fn grant_at_least(&self, user: UserId, repo_id: RepoId, role: Role) -> Result<()> {
        self.grant_repo_role(Subject::User(user), repo_id, role)
    }

    fn forget_repo(&self, repo_id: &RepoId) -> Result<()> {
        self.db
            .lock()?
            .execute(
                "DELETE FROM repo_grants WHERE repo_id = ?1",
                params![repo_id.as_str()],
            )
            .map_err(backend)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use planeter_store::Rule;

    fn record(id: &str, owner: Owner, name: &str) -> RepositoryRecord {
        RepositoryRecord {
            repo_id: RepoId::new(id),
            owner,
            name: name.to_owned(),
            visibility: Visibility::Private,
            created_at: 42,
            prikk_format_version: None,
            proposals: Default::default(),
            path: PathBuf::from(format!("/repos/{id}")),
        }
    }

    #[test]
    fn repository_store_invariants_hold_on_sqlite() {
        let s = SqliteRepositoryStore::new(SqliteDb::open_in_memory().unwrap());
        s.create(record("r1", Owner::User("alice".into()), "app"))
            .unwrap();
        let got = s.get(&RepoId::new("r1")).unwrap().unwrap();
        assert_eq!(got.name, "app");
        assert_eq!(got.created_at, 42);
        assert_eq!(
            s.resolve(&Owner::User("alice".into()), "app").unwrap(),
            Some(RepoId::new("r1"))
        );
        // Duplicate owner/name and duplicate id both conflict.
        // (`create` is the trait's provided method: reserve with no limit, then ready with no events; the rule named is the one broken.)
        assert!(matches!(
            s.create(record("r2", Owner::User("alice".into()), "app")),
            Err(StoreError::Conflict(Rule::RepositoryName))
        ));
        assert!(matches!(
            s.create(record("r1", Owner::User("bob".into()), "other")),
            Err(StoreError::Conflict(Rule::RepositoryId))
        ));
        // A name held by a record still being created is taken for `create` too, and what `create` made is ready (visible) at once.
        assert_eq!(
            s.reserve(record("r3", Owner::User("alice".into()), "next"), None)
                .unwrap(),
            Reservation::Reserved
        );
        assert!(matches!(
            s.create(record("r4", Owner::User("alice".into()), "next")),
            Err(StoreError::Conflict(Rule::RepositoryName))
        ));
        assert!(s.get(&RepoId::new("r3")).unwrap().is_none());
        assert!(s.get(&RepoId::new("r4")).unwrap().is_none());
        s.delete(&RepoId::new("r1")).unwrap();
        assert!(matches!(
            s.delete(&RepoId::new("r1")),
            Err(StoreError::NotFound)
        ));
    }

    #[test]
    fn membership_store_resolves_direct_team_and_org_grants() {
        let s = SqliteMembershipStore::new(SqliteDb::open_in_memory().unwrap());
        let user = UserId::new("bob");
        let repo = RepoId::new("r1");
        let org = OrgId::new("acme");
        s.grant_repo_role(Subject::User(user.clone()), repo.clone(), Role::Write)
            .unwrap();
        // Raising works, lowering does not.
        s.grant_repo_role(Subject::User(user.clone()), repo.clone(), Role::Read)
            .unwrap();
        assert_eq!(
            s.direct_repo_grants(&user, &repo).unwrap(),
            vec![Role::Write]
        );

        let team = TeamId::new("dev");
        s.create_team(team.clone(), org.clone()).unwrap();
        s.add_team_member(user.clone(), team.clone()).unwrap();
        s.grant_repo_role(Subject::Team(team), repo.clone(), Role::Maintain)
            .unwrap();
        assert_eq!(
            s.team_repo_grants(&user, &repo_org(&org), &repo).unwrap(),
            vec![Role::Maintain]
        );
        // A team in another org confers nothing.
        assert!(
            s.team_repo_grants(&user, &OrgId::new("other"), &repo)
                .unwrap()
                .is_empty()
        );

        assert_eq!(s.org_role(&user, &org).unwrap(), None);
        s.set_org_role(user.clone(), org.clone(), OrgRole::Admin)
            .unwrap();
        assert_eq!(s.org_role(&user, &org).unwrap(), Some(OrgRole::Admin));
    }

    fn repo_org(o: &OrgId) -> OrgId {
        o.clone()
    }

    #[test]
    fn state_persists_across_reopen() {
        let dir = std::env::temp_dir().join(format!("planeter-sqlite-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("store.db");
        {
            let s = SqliteRepositoryStore::new(SqliteDb::open(&path).unwrap());
            s.create(record("r1", Owner::User("alice".into()), "app"))
                .unwrap();
        }
        // Reopen: the record is still there, and the schema apply is idempotent.
        let s = SqliteRepositoryStore::new(SqliteDb::open(&path).unwrap());
        assert_eq!(s.get(&RepoId::new("r1")).unwrap().unwrap().name, "app");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
