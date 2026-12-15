//! SQLite [`AccountStore`] and [`CredentialStore`] (M1 pre-tag item 2) over `planeter-store`'s shared
//! [`SqliteDb`]. This crate applies its own tables to the shared database (idempotent), so the lower
//! store never learns the auth schema. The traits are `planeter-auth`'s.
//!
//! Secrets are stored only as hashes/fingerprints (never a plaintext token or password); a [`Scope`] is
//! stored as its access class, an optional newline-joined repository list (`NULL` = all), and an
//! optional expiry.

use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

use planeter_core::{RepoScope, Scope, ScopeAccess};
use planeter_store::{RepoId, UserId};

use planeter_auth::credential::{
    CredentialStore, DeployKeyRecord, LEGACY_TOKEN_NAME, NewToken, SshKeyRecord, TOKENS_MAX,
    TokenError, TokenListing, TokenRecord, check_new_token, random_token_id, touch_due,
};
use planeter_auth::hashing::{PasswordHash, TokenHash};
use planeter_auth::identity::{Account, AccountStore, AuthError, DisabledState, Result};
use planeter_auth::proof::SignInProof;
use planeter_auth::session::{
    SESSIONS_PER_ACCOUNT_MAX, SESSIONS_PURGE_BATCH, Session, SessionId, SessionListing,
    SessionStore, random_handle, random_token, tokens_match,
};

use crate::events::EVENTS_SCHEMA;
use crate::ints::{sql_i64, sql_limit, sql_opt_i64, sql_opt_u64, sql_u64, sql_usize};
use crate::sqlite::SqliteDb;

const AUTH_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS accounts (
    user          TEXT PRIMARY KEY,
    display_name  TEXT NOT NULL,
    email         TEXT,
    password_hash TEXT
);
CREATE TABLE IF NOT EXISTS tokens (
    hash       TEXT PRIMARY KEY,
    user       TEXT NOT NULL,
    access     TEXT NOT NULL,          -- 'read-only' | 'write' | 'full'
    repos      TEXT,                   -- NULL = all; else newline-joined repo ids
    expires_at INTEGER
);
CREATE TABLE IF NOT EXISTS ssh_keys (
    fingerprint TEXT PRIMARY KEY,
    user        TEXT NOT NULL,
    access      TEXT NOT NULL,
    repos       TEXT,
    expires_at  INTEGER
);
CREATE TABLE IF NOT EXISTS oidc_links (
    issuer  TEXT NOT NULL,
    subject TEXT NOT NULL,
    user    TEXT NOT NULL,
    PRIMARY KEY (issuer, subject)
);
-- Browser sessions (RFC 014 Amendment 2, A). The cookie's value is never stored: `id_hash` is sha256_hex of it. `handle` is public (it names the
-- session on a person's pages) and is not derived from the id. The table of 0.11.0 and before, `sessions`, held the cookie values themselves
-- and is dropped at the first start (see `prepare`); this one has another name so that a plain id can never be taken for a hash.
CREATE TABLE IF NOT EXISTS login_sessions (
    id_hash      TEXT PRIMARY KEY,
    handle       TEXT NOT NULL UNIQUE,
    user         TEXT NOT NULL,
    created_at   INTEGER NOT NULL,
    expires_at   INTEGER NOT NULL,
    last_used_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS login_sessions_user ON login_sessions (user, created_at);
CREATE INDEX IF NOT EXISTS login_sessions_expires ON login_sessions (expires_at);
CREATE TABLE IF NOT EXISTS deploy_keys (
    fingerprint TEXT PRIMARY KEY,
    registrant  TEXT NOT NULL,
    repo_id     TEXT NOT NULL,
    write       INTEGER NOT NULL
);
";

/// A backend failure, as the account interfaces carry it (the one mapper of this crate).
pub(crate) fn be(e: impl std::fmt::Display) -> AuthError {
    AuthError::Backend(e.to_string())
}

/// What the start-up migration of the account tables found and did (RFC 014 T3). **Counts only**: no handle, no token, no id.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AccountsMigration {
    /// Accounts that had no `handle_key` and were given one now (0 on every start after the first).
    pub handles_keyed: usize,
    /// Tokens that had no public id and were given one now (0 on every start after the first).
    pub tokens_identified: usize,
    /// Accounts whose handle is the same as another account's when case is ignored (the state, not the work of this start).
    /// Nobody is renamed and the start does not fail: these accounts are left out of the unique index, and `planeter operator account
    /// list --check` (a later handoff) reports them.
    pub colliding_accounts: usize,
    /// **Live** sign-ins of the old `sessions` table (the cookies' own values: `expires_at` after now) that ended with it at this start (0 on
    /// every start after the first, and when only expired rows were there: those were nobody's sign-in any more). **A count only**: no id,
    /// no handle, no name.
    pub old_sign_ins_ended: usize,
}

/// Run `work` on the shared connection inside one `BEGIN IMMEDIATE` transaction: it commits when `work` returns `Ok` and **rolls back
/// when it returns `Err`**, so a refused act changes nothing (and leaves no event). A writer waits at most the connection's busy timeout
/// (5 s) for another process's write to finish.
pub(crate) fn immediate<T>(
    db: &SqliteDb,
    work: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<T>,
) -> Result<T> {
    let conn = db.lock().map_err(be)?;
    // `rusqlite`'s own transaction: it rolls back on every way out that did not commit, a `COMMIT` that failed included (IS-120 a).
    let tx = Transaction::new_unchecked(&conn, TransactionBehavior::Immediate).map_err(be)?;
    let value = work(&tx).map_err(be)?;
    tx.commit().map_err(be)?;
    Ok(value)
}

/// Apply the auth schema and migrate an older database to it, **idempotently** (a second call does nothing and changes nothing):
/// the new columns, the public id and name of every older token, the case-insensitive key of every handle and the unique indexes that
/// hold both rules in the database. Nothing existing is renamed, removed or rewritten; a token's hash and secret are untouched.
/// **The one exception is the old `sessions` table** (the cookies' own values in plain text): it is dropped, in this transaction, and the
/// sessions are in `login_sessions` from now on. Everybody signs in once more; the count of rows removed is reported, never an id.
///
/// **The rewrite of the file belongs to one caller** (IS-111): `rewrite` is `Some` only for [`SqliteAccountStore::new_observing`], the
/// server's own start. Every other constructor still drops `sessions` and writes the marker (in the transaction), and **does not rewrite**:
/// a marker with no rewrite is normal for anything but the server (a test, an operator command), and the server's next start finishes it,
/// once, announced. So one start of the server rewrites at most once, however many stores it opens.
pub(crate) fn prepare(
    db: &SqliteDb,
    rewrite: Option<&mut dyn FnMut(RewriteEvent)>,
) -> Result<AccountsMigration> {
    // Before anything is written: is there a rewrite to do, and is there room for it? (IS-111: a short disk changes nothing.)
    if rewrite.is_some() && rewrite_is_due(db)? {
        check_room(db)?;
    }
    let (report, marker_stands) = prepare_in_one_transaction(db)?;
    if marker_stands && let Some(observe) = rewrite {
        erase_the_old_session_ids(db, observe)?;
    }
    Ok(report)
}

/// What the rewrite of the file tells whoever started it (the server says each as a line; sizes in bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RewriteEvent {
    /// The rewrite begins; `database_bytes` and `log_bytes` are the sizes of the file and of its `-wal` now.
    Begin { database_bytes: u64, log_bytes: u64 },
    /// It ended, after `seconds`. `finished` is false when the log could not be emptied now (another program was reading): the old values
    /// may still be in the log, the marker stays, and the next start finishes it.
    End {
        before_bytes: u64,
        after_bytes: u64,
        seconds: u64,
        finished: bool,
    },
}

/// The marker of an unfinished rewrite: a table that exists from the moment `sessions` is dropped until the rewrite and the truncating
/// checkpoint have both succeeded. It holds nothing; its presence is the marker.
const REWRITE_MARKER: &str = "pending_rewrite";

fn table_exists(conn: &rusqlite::Connection, name: &str) -> rusqlite::Result<bool> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        params![name],
        |r| r.get::<_, i64>(0),
    )? > 0)
}

/// Whether this start has to rewrite the file: the old `sessions` table is still there, or an earlier rewrite did not finish. Reads only.
fn rewrite_is_due(db: &SqliteDb) -> Result<bool> {
    let conn = db.lock().map_err(be)?;
    Ok(table_exists(&conn, "sessions").map_err(be)?
        || table_exists(&conn, REWRITE_MARKER).map_err(be)?)
}

fn file_len(path: &std::path::Path) -> u64 {
    std::fs::metadata(path).map_or(0, |m| m.len())
}

fn log_path(path: &std::path::Path) -> std::path::PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push("-wal");
    std::path::PathBuf::from(s)
}

/// The directory SQLite puts a temporary file in on Unix: `SQLITE_TMPDIR`, `TMPDIR`, then the first of `/var/tmp`, `/usr/tmp`, `/tmp` that is a
/// directory. `VACUUM` writes its whole copy of the database there (this build keeps temporary files on disk: `SQLITE_TEMP_STORE` is not set,
/// so the default, a file, holds; `PRAGMA temp_store` is not changed).
fn sqlite_temp_dir() -> Option<std::path::PathBuf> {
    ["SQLITE_TMPDIR", "TMPDIR"]
        .iter()
        .filter_map(std::env::var_os)
        .map(std::path::PathBuf::from)
        .chain(["/var/tmp", "/usr/tmp", "/tmp"].map(std::path::PathBuf::from))
        .find(|p| p.is_dir())
}

/// The room the rewrite needs, checked **before the drop** and before a retry. SQLite's own words: `VACUUM` "may require as much as twice
/// the size of the original database file in free disk space", so the database's filesystem must have **twice (the file plus its log), and a
/// sixteenth more** (measured: a little over twice the file); and
/// where the temporary directory is another filesystem, that one must have the size of the database. A filesystem that cannot be asked is
/// taken to have room (the rewrite then fails as it always could, and the marker makes the next start try again).
fn check_room(db: &SqliteDb) -> Result<()> {
    let Some(path) = db.path() else {
        return Ok(());
    };
    let database = file_len(path);
    // What the look measured on the real server (a 200 MiB file took 404 MiB more, 2.02 times): twice the file **and its log**, and a
    // sixteenth more, so that the first sentence of a refusal is true.
    let base = database.saturating_add(file_len(&log_path(path)));
    let needed = base.saturating_mul(2).saturating_add(base / 16);
    let here = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => std::path::Path::new("."),
    };
    if let Ok(found) = planeter_store::space::free_bytes(here)
        && found < needed
    {
        return Err(AuthError::NoRoomToRewrite {
            needed,
            found,
            place: here.display().to_string(),
        });
    }
    if let Some(temp) = sqlite_temp_dir()
        && !planeter_store::space::same_filesystem(here, &temp).unwrap_or(true)
        && let Ok(found) = planeter_store::space::free_bytes(&temp)
        && found < database
    {
        return Err(AuthError::NoRoomToRewrite {
            needed: database,
            found,
            place: temp.display().to_string(),
        });
    }
    Ok(())
}

/// A named stop of the rewrite, for the looks that kill or fail the real server (a **debug build** reads `PLANETER_FAILPOINT=<point>=<file>`
/// as the delivery engine's hook does: it writes the file and then stops there for good, so that the process can be killed exactly there;
/// a point whose name ends in `_error` makes the step fail instead). The release build has no such code (ENF-2 greps for the name).
#[cfg(debug_assertions)]
fn failpoint(point: &str) -> Result<()> {
    if let Ok(spec) = std::env::var("PLANETER_FAILPOINT")
        && let Some((name, file)) = spec.split_once('=')
        && name == point
    {
        let _ = std::fs::write(file, point);
        if point.ends_with("_error") {
            return Err(be(format!("failpoint {point}")));
        }
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }
    Ok(())
}

#[cfg(not(debug_assertions))]
fn failpoint(_point: &str) -> Result<()> {
    Ok(())
}

/// **The old table's ids must not be left in the file.** `DROP TABLE` frees the pages of `sessions` but does not erase them (nor the pages of
/// rows a logout deleted earlier, which are on the free list with their text), and in WAL mode the log still holds earlier versions of
/// pages. `VACUUM` rewrites the database without the free pages, and a truncating checkpoint empties the log: after both, no cookie value of
/// the old scheme is in any file. Once (it runs only at the start that dropped the table), outside the transaction (`VACUUM` cannot run in
/// one), at start-up before anything is served; its time grows with the size of the database. A checkpoint that cannot complete because
/// another process is reading is not an error: the log is emptied at the next checkpoint.
fn erase_the_old_session_ids(db: &SqliteDb, observe: &mut dyn FnMut(RewriteEvent)) -> Result<()> {
    let sizes = || {
        db.path()
            .map_or((0, 0), |p| (file_len(p), file_len(&log_path(p))))
    };
    let (before_bytes, log_bytes) = sizes();
    observe(RewriteEvent::Begin {
        database_bytes: before_bytes,
        log_bytes,
    });
    let started = std::time::Instant::now();
    failpoint("rewrite_begin")?;
    let conn = db.lock().map_err(be)?;
    failpoint("rewrite_vacuum_error")?;
    conn.execute_batch("VACUUM").map_err(be)?;
    failpoint("rewrite_after_vacuum")?;
    // The log is emptied too: a reader (an operator command beside the server) may hold it for a moment, so ask a few times. The marker is
    // cleared only when this succeeded; otherwise the next start finishes it.
    let mut finished = false;
    for attempt in 0..5 {
        let busy = conn
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| {
                r.get::<_, i64>(0)
            })
            .map_err(be)?;
        if busy == 0 {
            finished = true;
            break;
        }
        if attempt < 4 {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
    if finished {
        conn.execute_batch("DROP TABLE IF EXISTS pending_rewrite")
            .map_err(be)?;
    }
    observe(RewriteEvent::End {
        before_bytes,
        after_bytes: sizes().0,
        seconds: started.elapsed().as_secs(),
        finished,
    });
    Ok(())
}

fn prepare_in_one_transaction(db: &SqliteDb) -> Result<(AccountsMigration, bool)> {
    db.apply_schema(AUTH_SCHEMA).map_err(be)?;
    db.apply_schema(EVENTS_SCHEMA).map_err(be)?;
    for (table, column, declaration) in [
        ("accounts", "created_at", "INTEGER"),
        ("accounts", "disabled_at", "INTEGER"),
        ("accounts", "disabled_reason", "TEXT"),
        ("accounts", "password_changed_at", "INTEGER"),
        ("accounts", "handle_key", "TEXT"),
        ("accounts", "handle_collides", "INTEGER NOT NULL DEFAULT 0"),
        ("tokens", "id", "TEXT"),
        ("tokens", "name", "TEXT"),
        ("tokens", "created_at", "INTEGER"),
        ("tokens", "last_used_at", "INTEGER"),
    ] {
        db.ensure_column(table, column, declaration).map_err(be)?;
    }
    immediate(db, |conn| {
        // Every account has a key: its handle in ASCII lowercase (SQLite's `lower` folds ASCII only, as `handle_key` does).
        let handles_keyed = conn.execute(
            "UPDATE accounts SET handle_key = lower(user) WHERE handle_key IS NULL",
            [],
        )?;
        // Which accounts share a key with another. Recomputed every start from the data (it is state, and costs one pass).
        conn.execute(
            "UPDATE accounts SET handle_collides = \
               CASE WHEN (SELECT COUNT(*) FROM accounts a2 WHERE a2.handle_key = accounts.handle_key) > 1 THEN 1 ELSE 0 END",
            [],
        )?;
        let colliding_accounts = sql_usize(conn.query_row(
            "SELECT COUNT(*) FROM accounts WHERE handle_collides = 1",
            [],
            |r| r.get::<_, i64>(0),
        )?)?;
        // The database holds the rule: unique among every account that does not collide. A colliding pair is left out of the index (it
        // could not be built with it), which is why the creation of a new account also asks the table, not only the index.
        conn.execute_batch(
            "CREATE UNIQUE INDEX IF NOT EXISTS accounts_handle_key ON accounts (handle_key) WHERE handle_collides = 0",
        )?;
        // Every token has a public id and a name, assigned once, in this transaction.
        let missing: Vec<i64> = {
            let mut stmt =
                conn.prepare("SELECT rowid FROM tokens WHERE id IS NULL ORDER BY rowid")?;
            stmt.query_map([], |r| r.get(0))?
                .collect::<std::result::Result<_, _>>()?
        };
        for rowid in &missing {
            conn.execute(
                "UPDATE tokens SET id = ?1 WHERE rowid = ?2",
                params![random_token_id(), rowid],
            )?;
        }
        let tokens_identified = missing.len();
        conn.execute(
            "UPDATE tokens SET name = ?1 WHERE name IS NULL",
            params![LEGACY_TOKEN_NAME],
        )?;
        conn.execute_batch("CREATE UNIQUE INDEX IF NOT EXISTS tokens_id ON tokens (id)")?;
        // The clean cut of the sessions: the table that held plain ids goes, with its rows; a second start finds none.
        let old_exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'sessions'",
            [],
            |r| r.get(0),
        )?;
        let old_table_existed = old_exists > 0;
        let old_sign_ins_ended = if old_table_existed {
            // The people who were signed in: the rows that were still valid (the old table never removed an expired one).
            let now = sql_i64(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs()),
            )?;
            let n: i64 = conn.query_row(
                "SELECT COUNT(*) FROM sessions WHERE expires_at > ?1",
                params![now],
                |r| r.get(0),
            )?;
            conn.execute_batch("DROP TABLE sessions")?;
            // The marker, in the same transaction: the file still holds the old values until the rewrite has finished, and a start that finds
            // the marker finishes it (a failed or killed rewrite is not forgotten).
            conn.execute_batch("CREATE TABLE IF NOT EXISTS pending_rewrite (reason TEXT)")?;
            sql_usize(n)?
        } else {
            0
        };
        Ok((
            AccountsMigration {
                handles_keyed,
                tokens_identified,
                colliding_accounts,
                old_sign_ins_ended,
            },
            // a rewrite is due when this start dropped the table, or an earlier one left its marker
            table_exists(conn, REWRITE_MARKER)?,
        ))
    })
}

/// Whether a handle is taken, **compared case-insensitively** (RFC 014 D-2): by an account (colliding ones included), by an organization
/// (a role, a team) or by the owner of a repository. The caller holds the transaction.
pub(crate) fn handle_taken(conn: &rusqlite::Connection, key: &str) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM accounts WHERE handle_key = ?1) \
             OR EXISTS (SELECT 1 FROM org_roles WHERE lower(org) = ?1) \
             OR EXISTS (SELECT 1 FROM teams WHERE lower(org) = ?1) \
             OR EXISTS (SELECT 1 FROM repositories WHERE lower(owner) = ?1)",
        params![key],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n != 0)
}

fn access_str(a: ScopeAccess) -> &'static str {
    match a {
        ScopeAccess::ReadOnly => "read-only",
        ScopeAccess::Write => "write",
        ScopeAccess::Full => "full",
    }
}
fn access_from(s: &str) -> Result<ScopeAccess> {
    match s {
        "read-only" => Ok(ScopeAccess::ReadOnly),
        "write" => Ok(ScopeAccess::Write),
        "full" => Ok(ScopeAccess::Full),
        other => Err(AuthError::Backend(format!("bad scope access {other:?}"))),
    }
}
fn scope_cols(s: &Scope) -> rusqlite::Result<(&'static str, Option<String>, Option<i64>)> {
    let repos = match &s.repos {
        RepoScope::All => None,
        RepoScope::Only(ids) => Some(
            ids.iter()
                .map(|r| r.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        ),
    };
    let exp = sql_opt_i64(s.expires_at)?;
    Ok((access_str(s.access), repos, exp))
}
fn scope_from(access: String, repos: Option<String>, exp: Option<i64>) -> Result<Scope> {
    Ok(Scope {
        access: access_from(&access)?,
        repos: match repos {
            None => RepoScope::All,
            Some(joined) => RepoScope::Only(
                joined
                    .split('\n')
                    .filter(|s| !s.is_empty())
                    .map(RepoId::new)
                    .collect(),
            ),
        },
        expires_at: sql_opt_u64(exp).map_err(be)?,
    })
}

/// Insert a new token on an open connection **inside the caller's transaction**: the cap of [`TOKENS_MAX`] unexpired tokens per account
/// (`Err(TooMany)`), a fresh public id (a clash with the unique index only draws again). Returns the id. The rules of [`check_new_token`]
/// are the caller's to have applied.
pub(crate) fn insert_new_token(
    conn: &rusqlite::Connection,
    new: &NewToken,
    now: u64,
) -> rusqlite::Result<std::result::Result<String, TokenError>> {
    let (access, repos, exp) = scope_cols(&new.scope)?;
    let now_i = sql_i64(now)?;
    let live: i64 = conn.query_row(
        "SELECT COUNT(*) FROM tokens WHERE user = ?1 AND (expires_at IS NULL OR expires_at > ?2)",
        params![new.user.as_str(), now_i],
        |r| r.get(0),
    )?;
    if usize::try_from(live).unwrap_or(usize::MAX) >= TOKENS_MAX {
        return Ok(Err(TokenError::TooMany));
    }
    // The name is unique among the account's unexpired tokens, checked in this transaction (no index, no migration: tokens that already share a
    // name stay as they are). It is what makes a request sent twice harmless: the second one finds the first one's token.
    let same: i64 = conn.query_row(
        "SELECT COUNT(*) FROM tokens WHERE user = ?1 AND name = ?2 AND (expires_at IS NULL OR expires_at > ?3)",
        params![new.user.as_str(), new.name, now_i],
        |r| r.get(0),
    )?;
    if same > 0 {
        return Ok(Err(TokenError::NameTaken));
    }
    for _ in 0..8 {
        let id = random_token_id();
        let done = conn.execute(
            "INSERT OR IGNORE INTO tokens (hash, user, access, repos, expires_at, id, name, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![new.hash.0, new.user.as_str(), access, repos, exp, id, new.name, now_i],
        )?;
        if done == 1 {
            return Ok(Ok(id));
        }
    }
    Ok(Err(TokenError::Backend("no free token id".to_owned())))
}

/// [`AccountStore`] over SQLite.
#[derive(Clone)]
pub struct SqliteAccountStore {
    db: SqliteDb,
    migration: AccountsMigration,
}

impl SqliteAccountStore {
    /// Open over `db`: apply the schema and migrate an older database (idempotent; see [`AccountsMigration`]).
    /// Does **not** rewrite the database file (see [`new_observing`](Self::new_observing)): where the old `sessions` table is dropped, the
    /// marker of the rewrite is left for the server's next start.
    pub fn new(db: SqliteDb) -> Result<Self> {
        let migration = prepare(&db, None)?;
        Ok(Self { db, migration })
    }

    /// **The server's constructor.** Like [`new`](Self::new), and it is the one that rewrites the database file once (IS-111) when the old
    /// `sessions` table was dropped now or an earlier rewrite left its marker: the room is checked first (a short disk is
    /// [`AuthError::NoRoomToRewrite`], nothing changed), and `observe` is told when the rewrite begins and ends, so that the server can say it.
    pub fn new_observing(db: SqliteDb, observe: &mut dyn FnMut(RewriteEvent)) -> Result<Self> {
        let migration = prepare(&db, Some(observe))?;
        Ok(Self { db, migration })
    }

    /// **Without its schema step**: the store a caller has not opened ([`crate::Stores::open_core`]): over a private empty database, so that
    /// every call of it fails at once ("no such table") and none can read or write the real file.
    pub(crate) fn attach(db: SqliteDb) -> Self {
        Self {
            db,
            migration: AccountsMigration::default(),
        }
    }

    /// What the migration at construction found and did.
    pub fn migration(&self) -> AccountsMigration {
        self.migration
    }
}

impl AccountStore for SqliteAccountStore {
    fn get(&self, user: &UserId) -> Result<Option<Account>> {
        let conn = self.db.lock().map_err(be)?;
        conn.query_row(
            "SELECT user, display_name, email, password_hash, created_at, disabled_at, disabled_reason, password_changed_at \
             FROM accounts WHERE user = ?1",
            params![user.as_str()],
            |r| {
                let secs = sql_opt_u64;
                let disabled_at = secs(r.get::<_, Option<i64>>(5)?)?;
                Ok(Account {
                    user: UserId::new(r.get::<_, String>(0)?),
                    display_name: r.get(1)?,
                    email: r.get(2)?,
                    password: r.get::<_, Option<String>>(3)?.map(PasswordHash),
                    created_at: secs(r.get::<_, Option<i64>>(4)?)?,
                    disabled: disabled_at.map(|at| DisabledState {
                        at,
                        reason: r.get::<_, Option<String>>(6).ok().flatten().unwrap_or_default(),
                    }),
                    password_changed_at: secs(r.get::<_, Option<i64>>(7)?)?,
                })
            },
        )
        .optional()
        .map_err(be)
    }

    fn upsert(&self, account: Account) -> Result<()> {
        // The legacy write: it never refuses a handle (existing tests and hand-seeded data), but keeps the case-insensitive key and the
        // collision mark true. It does not touch the state columns (disabled, created, password changed).
        let key = planeter_core::creation::handle_key(account.user.as_str());
        immediate(&self.db, |conn| {
            // Another account with the same key (a different handle): both are marked colliding *before* the row is written, so the
            // unique index (which leaves colliding accounts out) never refuses the write.
            let others: i64 = conn.query_row(
                "SELECT COUNT(*) FROM accounts WHERE handle_key = ?1 AND user != ?2",
                params![key, account.user.as_str()],
                |r| r.get(0),
            )?;
            if others > 0 {
                conn.execute(
                    "UPDATE accounts SET handle_collides = 1 WHERE handle_key = ?1",
                    params![key],
                )?;
            }
            conn.execute(
                "INSERT INTO accounts (user, display_name, email, password_hash, handle_key, handle_collides) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6) \
                 ON CONFLICT(user) DO UPDATE SET display_name = excluded.display_name, \
                 email = excluded.email, password_hash = excluded.password_hash",
                params![
                    account.user.as_str(),
                    account.display_name,
                    account.email,
                    account.password.map(|p| p.0),
                    key,
                    i64::from(others > 0),
                ],
            )?;
            Ok(())
        })
    }

    fn disable(&self, user: &UserId, reason: &str, at: u64) -> Result<bool> {
        let reason = planeter_auth::text::escape_display(reason, 200);
        immediate(&self.db, |conn| {
            let changed = conn.execute(
                "UPDATE accounts SET disabled_at = ?2, disabled_reason = ?3 WHERE user = ?1 AND disabled_at IS NULL",
                params![user.as_str(), sql_i64(at)?, reason],
            )?;
            if changed > 0 {
                // The same transaction: there is no moment at which the account is disabled and a session of it still lives.
                conn.execute(
                    "DELETE FROM login_sessions WHERE user = ?1",
                    params![user.as_str()],
                )?;
            }
            Ok(changed > 0)
        })
    }

    fn enable(&self, user: &UserId) -> Result<bool> {
        immediate(&self.db, |conn| {
            let changed = conn.execute(
                "UPDATE accounts SET disabled_at = NULL, disabled_reason = NULL WHERE user = ?1 AND disabled_at IS NOT NULL",
                params![user.as_str()],
            )?;
            if changed > 0 {
                // No sign-in comes back with the account, one that slipped past the disable included (IS-117).
                conn.execute(
                    "DELETE FROM login_sessions WHERE user = ?1",
                    params![user.as_str()],
                )?;
            }
            Ok(changed > 0)
        })
    }

    fn set_password_hash(
        &self,
        user: &UserId,
        old: &PasswordHash,
        new: PasswordHash,
    ) -> Result<bool> {
        let changed = self
            .db
            .lock()
            .map_err(be)?
            .execute(
                "UPDATE accounts SET password_hash = ?3 WHERE user = ?1 AND password_hash = ?2",
                params![user.as_str(), old.0, new.0],
            )
            .map_err(be)?;
        Ok(changed > 0)
    }

    fn link_oidc(&self, issuer: &str, subject: &str, user: UserId) -> Result<()> {
        self.db
            .lock()
            .map_err(be)?
            .execute(
                "INSERT INTO oidc_links (issuer, subject, user) VALUES (?1, ?2, ?3) \
                 ON CONFLICT(issuer, subject) DO UPDATE SET user = excluded.user",
                params![issuer, subject, user.as_str()],
            )
            .map_err(be)?;
        Ok(())
    }

    fn lookup_oidc(&self, issuer: &str, subject: &str) -> Result<Option<UserId>> {
        let conn = self.db.lock().map_err(be)?;
        conn.query_row(
            "SELECT user FROM oidc_links WHERE issuer = ?1 AND subject = ?2",
            params![issuer, subject],
            |r| Ok(UserId::new(r.get::<_, String>(0)?)),
        )
        .optional()
        .map_err(be)
    }
}

/// [`CredentialStore`] over SQLite, with the writer methods the tests use to set a world up.
#[derive(Clone)]
pub struct SqliteCredentialStore {
    db: SqliteDb,
}

impl SqliteCredentialStore {
    pub fn new(db: SqliteDb) -> Result<Self> {
        prepare(&db, None)?;
        Ok(Self { db })
    }

    /// **Without its schema step**: the store a caller has not opened ([`crate::Stores::open_core`]): over a private empty database, so that
    /// every call of it fails at once ("no such table") and none can read or write the real file.
    pub(crate) fn attach(db: SqliteDb) -> Self {
        Self { db }
    }

    /// Store a token record as it is (a fixture, a migration): an empty `id` is given a fresh one and an empty `name` the placeholder.
    /// **No rule of a new token is applied here**; [`create_token`](Self::create_token) is the door for a token a person asks for.
    pub fn add_token(&self, record: TokenRecord) -> Result<()> {
        let (access, repos, exp) = scope_cols(&record.scope).map_err(be)?;
        let id = if record.id.is_empty() {
            random_token_id()
        } else {
            record.id.clone()
        };
        let name = if record.name.is_empty() {
            LEGACY_TOKEN_NAME.to_owned()
        } else {
            record.name.clone()
        };
        let (created, used) = (
            sql_opt_i64(record.created_at).map_err(be)?,
            sql_opt_i64(record.last_used_at).map_err(be)?,
        );
        self.db
            .lock()
            .map_err(be)?
            .execute(
                "INSERT INTO tokens (hash, user, access, repos, expires_at, id, name, created_at, last_used_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) \
                 ON CONFLICT(hash) DO UPDATE SET user = excluded.user, access = excluded.access, \
                 repos = excluded.repos, expires_at = excluded.expires_at",
                params![
                    record.hash.0,
                    record.user.as_str(),
                    access,
                    repos,
                    exp,
                    id,
                    name,
                    created,
                    used
                ],
            )
            .map_err(be)?;
        Ok(())
    }

    /// Make a token a person asked for (RFC 014 D-8), **in one transaction**: the rules of [`check_new_token`] (a name of 1 to 60
    /// display-safe characters; an expiry that is present, in the future and at most 365 days away), at most [`TOKENS_MAX`] tokens that
    /// have not expired per account, a fresh public id. A refusal changes nothing.
    pub fn create_token(
        &self,
        new: NewToken,
        now: u64,
    ) -> std::result::Result<TokenRecord, TokenError> {
        check_new_token(&new, now)?;
        let refused = std::cell::Cell::new(None);
        let made = immediate(&self.db, |conn| match insert_new_token(conn, &new, now)? {
            Ok(id) => Ok(Some(id)),
            Err(e) => {
                refused.set(Some(e));
                Ok(None)
            }
        })
        .map_err(|e| TokenError::Backend(e.to_string()))?;
        if let Some(e) = refused.take() {
            return Err(e);
        }
        let id = made.ok_or_else(|| TokenError::Backend("no free token id".to_owned()))?;
        Ok(TokenRecord {
            hash: new.hash,
            user: new.user,
            scope: new.scope,
            id,
            name: new.name,
            created_at: Some(now),
            last_used_at: None,
        })
    }

    pub fn add_ssh_key(&self, record: SshKeyRecord) -> Result<()> {
        let (access, repos, exp) = scope_cols(&record.scope).map_err(be)?;
        self.db
            .lock()
            .map_err(be)?
            .execute(
                "INSERT INTO ssh_keys (fingerprint, user, access, repos, expires_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5) \
                 ON CONFLICT(fingerprint) DO UPDATE SET user = excluded.user, access = excluded.access, \
                 repos = excluded.repos, expires_at = excluded.expires_at",
                params![record.fingerprint, record.user.as_str(), access, repos, exp],
            )
            .map_err(be)?;
        Ok(())
    }

    pub fn add_deploy_key(&self, record: DeployKeyRecord) -> Result<()> {
        self.db
            .lock()
            .map_err(be)?
            .execute(
                "INSERT INTO deploy_keys (fingerprint, registrant, repo_id, write) VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT(fingerprint) DO UPDATE SET registrant = excluded.registrant, \
                 repo_id = excluded.repo_id, write = excluded.write",
                params![
                    record.fingerprint,
                    record.registrant.as_str(),
                    record.repo.as_str(),
                    i64::from(record.write)
                ],
            )
            .map_err(be)?;
        Ok(())
    }
}

impl CredentialStore for SqliteCredentialStore {
    fn find_token(&self, hash: &TokenHash) -> Result<Option<TokenRecord>> {
        let conn = self.db.lock().map_err(be)?;
        type Row = (
            String,
            String,
            String,
            Option<String>,
            Option<i64>,
            Option<String>,
            Option<String>,
            Option<i64>,
            Option<i64>,
        );
        let row: Option<Row> = conn
            .query_row(
                "SELECT hash, user, access, repos, expires_at, id, name, created_at, last_used_at FROM tokens WHERE hash = ?1",
                params![hash.0],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                    ))
                },
            )
            .optional()
            .map_err(be)?;
        row.map(|(h, user, access, repos, exp, id, name, created, used)| {
            Ok(TokenRecord {
                hash: TokenHash(h),
                user: UserId::new(user),
                scope: scope_from(access, repos, exp)?,
                id: id.unwrap_or_default(),
                name: name.unwrap_or_default(),
                created_at: sql_opt_u64(created).map_err(be)?,
                last_used_at: sql_opt_u64(used).map_err(be)?,
            })
        })
        .transpose()
    }

    fn list_tokens(&self, user: &UserId) -> Result<Vec<TokenListing>> {
        token_listing(&self.db, user, None)
    }

    fn list_live_tokens(&self, user: &UserId, now: u64) -> Result<Vec<TokenListing>> {
        token_listing(&self.db, user, Some(sql_i64(now).map_err(be)?))
    }

    fn revoke_token(&self, user: &UserId, id: &str) -> Result<bool> {
        // By id **and** user, in the statement itself: another person's id matches nothing.
        let n = self
            .db
            .lock()
            .map_err(be)?
            .execute(
                "DELETE FROM tokens WHERE id = ?1 AND user = ?2",
                params![id, user.as_str()],
            )
            .map_err(be)?;
        Ok(n > 0)
    }

    fn touch_token(&self, hash: &TokenHash, now: u64) -> Result<bool> {
        let conn = self.db.lock().map_err(be)?;
        // Compare before writing: a read is not a write on every request.
        let last: Option<Option<i64>> = conn
            .query_row(
                "SELECT last_used_at FROM tokens WHERE hash = ?1",
                params![hash.0],
                |r| r.get(0),
            )
            .optional()
            .map_err(be)?;
        let Some(last) = last else { return Ok(false) };
        if !touch_due(sql_opt_u64(last).map_err(be)?, now) {
            return Ok(false);
        }
        conn.execute(
            "UPDATE tokens SET last_used_at = ?2 WHERE hash = ?1",
            params![hash.0, sql_i64(now).map_err(be)?],
        )
        .map_err(be)?;
        Ok(true)
    }

    fn find_ssh_key(&self, fingerprint: &str) -> Result<Option<SshKeyRecord>> {
        let conn = self.db.lock().map_err(be)?;
        let row = conn
            .query_row(
                "SELECT fingerprint, user, access, repos, expires_at FROM ssh_keys WHERE fingerprint = ?1",
                params![fingerprint],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, Option<i64>>(4)?,
                    ))
                },
            )
            .optional()
            .map_err(be)?;
        row.map(|(fp, user, access, repos, exp)| {
            Ok(SshKeyRecord {
                fingerprint: fp,
                user: UserId::new(user),
                scope: scope_from(access, repos, exp)?,
            })
        })
        .transpose()
    }

    fn find_deploy_key(&self, fingerprint: &str) -> Result<Option<DeployKeyRecord>> {
        let conn = self.db.lock().map_err(be)?;
        conn.query_row(
            "SELECT fingerprint, registrant, repo_id, write FROM deploy_keys WHERE fingerprint = ?1",
            params![fingerprint],
            |r| {
                Ok(DeployKeyRecord {
                    fingerprint: r.get(0)?,
                    registrant: UserId::new(r.get::<_, String>(1)?),
                    repo: RepoId::new(r.get::<_, String>(2)?),
                    write: r.get::<_, i64>(3)? != 0,
                })
            },
        )
        .optional()
        .map_err(be)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use planeter_auth::Authenticator;
    use planeter_auth::hashing::{
        Argon2idHasher, PasswordHasher as _, Sha256TokenHasher, TokenHasher as _,
    };
    use planeter_core::Principal;
    use std::sync::Arc;

    /// IS-120 (a): a `COMMIT` that fails leaves no transaction open on the shared connection (the next write would otherwise fail, and
    /// every one after it). A deferred foreign key is checked at `COMMIT`, so it fails there and nowhere earlier.
    #[test]
    fn a_failed_commit_leaves_no_transaction_open() {
        let db = SqliteDb::open_in_memory().unwrap();
        db.lock()
            .unwrap()
            .execute_batch(
                "PRAGMA foreign_keys = ON;
                 CREATE TABLE parent (id INTEGER PRIMARY KEY);
                 CREATE TABLE child (p INTEGER REFERENCES parent (id) DEFERRABLE INITIALLY DEFERRED);",
            )
            .unwrap();
        let failed = immediate(&db, |conn| {
            conn.execute("INSERT INTO child VALUES (7)", []).map(|_| ())
        });
        assert!(failed.is_err(), "the COMMIT was to fail: {failed:?}");
        immediate(&db, |conn| {
            conn.execute("INSERT INTO parent VALUES (1)", [])
                .map(|_| ())
        })
        .expect("the next transaction works");
        let conn = db.lock().unwrap();
        assert!(conn.is_autocommit());
        let children: i64 = conn
            .query_row("SELECT COUNT(*) FROM child", [], |r| r.get(0))
            .unwrap();
        assert_eq!(children, 0, "the failed write is gone");
    }

    #[test]
    fn accounts_and_credentials_round_trip_on_sqlite() {
        let db = SqliteDb::open_in_memory().unwrap();
        let accounts = SqliteAccountStore::new(db.clone()).unwrap();
        let creds = SqliteCredentialStore::new(db).unwrap();

        accounts
            .upsert(Account {
                created_at: None,
                disabled: None,
                password_changed_at: None,
                user: UserId::new("alice"),
                display_name: "Alice".into(),
                email: Some("a@example".into()),
                password: Some(Argon2idHasher.hash("pw")),
            })
            .unwrap();
        let a = accounts.get(&UserId::new("alice")).unwrap().unwrap();
        assert_eq!(a.display_name, "Alice");
        assert!(a.password.is_some());
        assert!(accounts.get(&UserId::new("ghost")).unwrap().is_none());

        let scope = Scope {
            access: ScopeAccess::Write,
            repos: RepoScope::Only(vec![RepoId::new("r1"), RepoId::new("r2")]),
            expires_at: Some(2000),
        };
        creds
            .add_token(TokenRecord {
                id: String::new(),
                name: String::new(),
                created_at: None,
                last_used_at: None,
                hash: Sha256TokenHasher.hash("tok"),
                user: UserId::new("alice"),
                scope: scope.clone(),
            })
            .unwrap();
        let t = creds
            .find_token(&Sha256TokenHasher.hash("tok"))
            .unwrap()
            .unwrap();
        assert_eq!(t.user, UserId::new("alice"));
        assert_eq!(t.scope, scope); // access + repo list + expiry survive the round trip
        assert!(
            creds
                .find_token(&TokenHash("nope".into()))
                .unwrap()
                .is_none()
        );

        creds
            .add_ssh_key(SshKeyRecord {
                fingerprint: "SHA256:x".into(),
                user: UserId::new("alice"),
                scope: Scope {
                    access: ScopeAccess::Full,
                    repos: RepoScope::All,
                    expires_at: None,
                },
            })
            .unwrap();
        let k = creds.find_ssh_key("SHA256:x").unwrap().unwrap();
        assert_eq!(k.scope.repos, RepoScope::All);

        creds
            .add_deploy_key(DeployKeyRecord {
                fingerprint: "SHA256:d".into(),
                registrant: UserId::new("alice"),
                repo: RepoId::new("r1"),
                write: true,
            })
            .unwrap();
        let d = creds.find_deploy_key("SHA256:d").unwrap().unwrap();
        assert!(d.write);
        assert_eq!(d.repo, RepoId::new("r1"));
    }

    #[test]
    fn authenticator_works_over_sqlite_with_production_hashers() {
        let db = SqliteDb::open_in_memory().unwrap();
        let accounts = Arc::new(SqliteAccountStore::new(db.clone()).unwrap());
        let creds = Arc::new(SqliteCredentialStore::new(db).unwrap());
        accounts
            .upsert(Account {
                created_at: None,
                disabled: None,
                password_changed_at: None,
                user: UserId::new("bob"),
                display_name: "Bob".into(),
                email: None,
                password: Some(Argon2idHasher.hash("hunter2")),
            })
            .unwrap();
        let tok = planeter_auth::hashing::mint_token();
        creds
            .add_token(TokenRecord {
                id: String::new(),
                name: String::new(),
                created_at: None,
                last_used_at: None,
                hash: Sha256TokenHasher.hash(&tok),
                user: UserId::new("bob"),
                scope: Scope {
                    access: ScopeAccess::ReadOnly,
                    repos: RepoScope::All,
                    expires_at: None,
                },
            })
            .unwrap();
        let auth = Authenticator::new(
            accounts,
            creds,
            Arc::new(Argon2idHasher),
            Arc::new(Sha256TokenHasher),
        );
        assert_eq!(
            auth.authenticate_password("bob", "hunter2").unwrap(),
            Principal::User(UserId::new("bob"))
        );
        assert!(auth.authenticate_password("bob", "wrong").is_err());
        assert!(matches!(
            auth.authenticate_token(&tok).unwrap(),
            Principal::MachineAsUser { .. }
        ));
        assert!(auth.authenticate_token("plt_forged").is_err());
    }
}

/// [`SessionStore`] over SQLite.
#[derive(Clone)]
pub struct SqliteSessionStore {
    db: SqliteDb,
    ttl: Option<u64>,
}

impl SqliteSessionStore {
    pub fn new(db: SqliteDb) -> Result<Self> {
        prepare(&db, None)?;
        Ok(Self { db, ttl: None })
    }

    /// **Without its schema step**: the store a caller has not opened ([`crate::Stores::open_core`]): over a private empty database, so that
    /// every call of it fails at once ("no such table") and none can read or write the real file.
    pub(crate) fn attach(db: SqliteDb) -> Self {
        Self { db, ttl: None }
    }

    /// **Tests only** (the `test-support` feature): open a session for `user` **without asking anything about the account**: what
    /// `SessionStore::create` was. The server signs a person in with `create_for` and nothing else; this is not part of the interface.
    #[cfg(feature = "test-support")]
    pub fn create_unchecked(
        &self,
        user: UserId,
        now_unix: u64,
        expires_at: u64,
    ) -> Result<Session> {
        self.open_session(user, now_unix, expires_at, |_| Ok(true))?
            .ok_or_else(|| be("no session was opened"))
    }

    /// New sessions last `ttl_secs` seconds (`PLANETER_SESSION_HOURS`); sessions that exist keep the expiry they were stored with.
    #[must_use]
    pub fn with_ttl_secs(mut self, ttl_secs: u64) -> Self {
        self.ttl = Some(ttl_secs);
        self
    }
}

impl SqliteSessionStore {
    /// Open a session for `user` in one `immediate` transaction, **if `allowed` says so inside it**: `None`, and nothing written, when
    /// it does not.
    fn open_session(
        &self,
        user: UserId,
        now_unix: u64,
        expires_at: u64,
        allowed: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<bool>,
    ) -> Result<Option<Session>> {
        let id = SessionId(random_token());
        let hash = id.hash();
        let now = sql_i64(now_unix).map_err(be)?;
        let exp = sql_i64(expires_at).map_err(be)?;
        let handle = immediate(&self.db, |conn| {
            if !allowed(conn)? {
                return Ok(None);
            }
            // The tidying, in this transaction: a bounded number of the rows that expired (an index on `expires_at` finds them).
            conn.execute(
                "DELETE FROM login_sessions WHERE rowid IN \
                   (SELECT rowid FROM login_sessions WHERE expires_at <= ?1 LIMIT ?2)",
                params![now, sql_limit(SESSIONS_PURGE_BATCH)?],
            )?;
            // The bound, in the same transaction: with this one the account would have more than the most, so the oldest live ones end.
            let live: i64 = conn.query_row(
                "SELECT COUNT(*) FROM login_sessions WHERE user = ?1 AND expires_at > ?2",
                params![user.as_str(), now],
                |r| r.get(0),
            )?;
            let most = sql_limit(SESSIONS_PER_ACCOUNT_MAX)?;
            if live >= most {
                conn.execute(
                    "DELETE FROM login_sessions WHERE rowid IN \
                       (SELECT rowid FROM login_sessions WHERE user = ?1 AND expires_at > ?2 \
                        ORDER BY created_at ASC, rowid ASC LIMIT ?3)",
                    params![user.as_str(), now, live + 1 - most],
                )?;
            }
            // A handle that clashes with another (it would take a collision of 128 random bits) only draws again.
            for _ in 0..8 {
                let handle = random_handle();
                let done = conn.execute(
                    "INSERT OR IGNORE INTO login_sessions (id_hash, handle, user, created_at, expires_at, last_used_at) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?4)",
                    params![hash, handle, user.as_str(), now, exp],
                )?;
                if done == 1 {
                    return Ok(Some(Some(handle)));
                }
            }
            Ok(Some(None))
        })?;
        let Some(handle) = handle else {
            return Ok(None);
        };
        let handle = handle.ok_or_else(|| be("no free session handle"))?;
        Ok(Some(Session {
            id,
            handle,
            user,
            created_at: now_unix,
            expires_at,
            last_used_at: now_unix,
        }))
    }
}

impl SessionStore for SqliteSessionStore {
    fn create(&self, user: UserId, now_unix: u64, expires_at: u64) -> Result<Session> {
        self.open_session(user, now_unix, expires_at, |_| Ok(true))?
            .ok_or_else(|| be("no session was opened"))
    }

    fn create_for(
        &self,
        proof: &SignInProof,
        now_unix: u64,
        expires_at: u64,
    ) -> Result<Option<Session>> {
        let user = proof.user().clone();
        self.open_session(user, now_unix, expires_at, |conn| {
            // In the transaction that inserts the session: what was verified is still so, or there is no session.
            let row: Option<(Option<i64>, Option<String>)> = conn
                .query_row(
                    "SELECT disabled_at, password_hash FROM accounts WHERE user = ?1",
                    params![proof.user().as_str()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            Ok(match (row, proof) {
                (Some((None, stored)), SignInProof::Password(p)) => {
                    stored.as_deref() == Some(p.verified_hash().0.as_str())
                }
                (Some((None, _)), SignInProof::Provider(_)) => true,
                // disabled, or gone
                _ => false,
            })
        })
    }

    fn get(&self, id: &SessionId, now_unix: u64) -> Result<Option<Session>> {
        // The row is found by the hash of what the cookie carried: what the file holds cannot be presented. The stored hash is then compared
        // with the computed one in constant time, as a token's is (the index lookup is on a hash of the caller's own value, so it says
        // nothing about any other row; the comparison is belt-and-braces).
        let hash = id.hash();
        let conn = self.db.lock().map_err(be)?;
        let row = conn
            .query_row(
                "SELECT id_hash, handle, user, created_at, expires_at, last_used_at FROM login_sessions \
                 WHERE id_hash = ?1 AND expires_at > ?2",
                params![hash, sql_i64(now_unix).map_err(be)?],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, i64>(3)?,
                        r.get::<_, i64>(4)?,
                        r.get::<_, i64>(5)?,
                    ))
                },
            )
            .optional()
            .map_err(be)?;
        let Some((stored, handle, user, created, expires, last)) = row else {
            return Ok(None);
        };
        if !tokens_match(&stored, &hash) {
            return Ok(None);
        }
        let mut last_used_at = sql_u64(last).map_err(be)?;
        // Compare before writing: a read is not a write on every request. Once an hour at most, and a failure to write is not a failed
        // request (the session is valid; only its time is a little old).
        if touch_due(Some(last_used_at), now_unix)
            && conn
                .execute(
                    "UPDATE login_sessions SET last_used_at = ?2 WHERE id_hash = ?1",
                    params![hash, sql_i64(now_unix).map_err(be)?],
                )
                .is_ok()
        {
            last_used_at = now_unix;
        }
        Ok(Some(Session {
            id: id.clone(),
            handle,
            user: UserId::new(user),
            created_at: sql_u64(created).map_err(be)?,
            expires_at: sql_u64(expires).map_err(be)?,
            last_used_at,
        }))
    }

    fn delete(&self, id: &SessionId) -> Result<()> {
        self.db
            .lock()
            .map_err(be)?
            .execute(
                "DELETE FROM login_sessions WHERE id_hash = ?1",
                params![id.hash()],
            )
            .map_err(be)?;
        Ok(())
    }

    fn list(&self, user: &UserId, now_unix: u64) -> Result<Vec<SessionListing>> {
        let conn = self.db.lock().map_err(be)?;
        let mut stmt = conn
            .prepare(
                "SELECT handle, created_at, expires_at, last_used_at FROM login_sessions \
                 WHERE user = ?1 AND expires_at > ?2 ORDER BY created_at DESC, rowid DESC LIMIT ?3",
            )
            .map_err(be)?;
        stmt.query_map(
            params![
                user.as_str(),
                sql_i64(now_unix).map_err(be)?,
                sql_limit(SESSIONS_PER_ACCOUNT_MAX).map_err(be)?
            ],
            |r| {
                Ok(SessionListing {
                    handle: r.get(0)?,
                    created_at: sql_u64(r.get(1)?)?,
                    expires_at: sql_u64(r.get(2)?)?,
                    last_used_at: sql_u64(r.get(3)?)?,
                })
            },
        )
        .map_err(be)?
        .collect::<std::result::Result<_, _>>()
        .map_err(be)
    }

    fn delete_by_handle(&self, user: &UserId, handle: &str) -> Result<bool> {
        // Scoped to the user in the statement itself: another account's handle matches no row, as an unknown one does.
        let n = self
            .db
            .lock()
            .map_err(be)?
            .execute(
                "DELETE FROM login_sessions WHERE user = ?1 AND handle = ?2",
                params![user.as_str(), handle],
            )
            .map_err(be)?;
        Ok(n > 0)
    }

    fn delete_others(&self, user: &UserId, keep_id_hash: &str) -> Result<usize> {
        self.db
            .lock()
            .map_err(be)?
            .execute(
                "DELETE FROM login_sessions WHERE user = ?1 AND id_hash <> ?2",
                params![user.as_str(), keep_id_hash],
            )
            .map_err(be)
    }

    fn ttl_secs(&self) -> u64 {
        self.ttl.unwrap_or(planeter_auth::session::SESSION_TTL_SECS)
    }
}

#[cfg(test)]
mod session_tests {
    use super::*;

    #[test]
    fn sqlite_sessions_round_trip_and_expire() {
        let s = SqliteSessionStore::new(SqliteDb::open_in_memory().unwrap()).unwrap();
        let sess = s.create(UserId::new("bob"), 10, 20).unwrap();
        assert_eq!(
            s.get(&sess.id, 15).unwrap().unwrap().user,
            UserId::new("bob")
        );
        assert!(s.get(&sess.id, 20).unwrap().is_none());
        s.delete(&sess.id).unwrap();
        assert!(s.get(&sess.id, 15).unwrap().is_none());
    }

    fn store() -> (SqliteSessionStore, SqliteDb) {
        let db = SqliteDb::open_in_memory().unwrap();
        (SqliteSessionStore::new(db.clone()).unwrap(), db)
    }

    fn count(db: &SqliteDb, sql: &str) -> i64 {
        db.lock().unwrap().query_row(sql, [], |r| r.get(0)).unwrap()
    }

    crate::session_behaviour::store_behaviour_tests!(behaviour, store().0);

    #[test]
    fn the_default_lifetime_of_a_new_store_is_seven_days_and_a_set_one_wins() {
        // (The two constants and their agreement are checked beside them, in `planeter-auth`'s `session.rs`.)
        assert_eq!(store().0.ttl_secs(), 7 * 24 * 3600);
        assert_eq!(store().0.with_ttl_secs(3600).ttl_secs(), 3600);
    }

    #[test]
    fn the_table_holds_the_hash_of_the_cookie_and_the_cookie_is_nowhere_in_it() {
        let (s, db) = store();
        let a = s.create(UserId::new("alice"), 100, 1_000_000).unwrap();
        let conn = db.lock().unwrap();
        let (hash, handle): (String, String) = conn
            .query_row("SELECT id_hash, handle FROM login_sessions", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(hash, planeter_auth::hashing::sha256_hex(a.id.0.as_bytes()));
        assert_ne!(hash, a.id.0);
        assert_eq!(handle, a.handle);
        // No value of any column, read as text, contains the id: nothing a cookie could carry is in the file.
        let all: String = conn
            .query_row(
                "SELECT id_hash || '|' || handle || '|' || user || '|' || created_at || '|' || expires_at || '|' || last_used_at \
                 FROM login_sessions",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(!all.contains(&a.id.0), "{all}");
        // And the old table's name is not there to be mistaken for this one.
        let old: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name = 'sessions'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(old, 0);
    }

    #[test]
    fn a_read_inside_the_hour_is_not_a_write() {
        let (s, db) = store();
        db.lock()
            .unwrap()
            .execute_batch(
                "CREATE TABLE writes (n INTEGER); \
                 CREATE TRIGGER count_writes AFTER UPDATE ON login_sessions BEGIN INSERT INTO writes VALUES (1); END;",
            )
            .unwrap();
        let a = s.create(UserId::new("alice"), 10_000, 1_000_000).unwrap();
        for t in [10_001, 10_500, 13_000, 13_599] {
            s.get(&a.id, t).unwrap().unwrap();
        }
        assert_eq!(count(&db, "SELECT COUNT(*) FROM writes"), 0);
        s.get(&a.id, 13_600).unwrap().unwrap();
        assert_eq!(count(&db, "SELECT COUNT(*) FROM writes"), 1);
        s.get(&a.id, 13_601).unwrap().unwrap();
        assert_eq!(count(&db, "SELECT COUNT(*) FROM writes"), 1);
    }

    #[test]
    fn creating_removes_a_bounded_number_of_expired_rows_and_never_a_live_one() {
        let (s, db) = store();
        {
            let conn = db.lock().unwrap();
            for i in 0..150 {
                conn.execute(
                    "INSERT INTO login_sessions VALUES (?1, ?2, 'carol', 1, 50, 1)",
                    params![format!("h{i}"), format!("handle{i}")],
                )
                .unwrap();
            }
        }
        let live = s.create(UserId::new("bob"), 10, 1_000_000).unwrap();
        // Dropped 100 of the 150 that expired (at 50) when a sign-in at 100 comes: not before.
        assert_eq!(
            count(
                &db,
                "SELECT COUNT(*) FROM login_sessions WHERE expires_at <= 50"
            ),
            150
        );
        let next = s.create(UserId::new("bob"), 100, 1_000_000).unwrap();
        assert_eq!(
            count(
                &db,
                "SELECT COUNT(*) FROM login_sessions WHERE expires_at <= 50"
            ),
            50
        );
        let third = s.create(UserId::new("bob"), 101, 1_000_000).unwrap();
        assert_eq!(
            count(
                &db,
                "SELECT COUNT(*) FROM login_sessions WHERE expires_at <= 50"
            ),
            0
        );
        for x in [&live, &next, &third] {
            assert!(s.get(&x.id, 102).unwrap().is_some());
        }
    }

    #[test]
    fn the_bound_holds_in_the_table_after_many_sign_ins() {
        let (s, db) = store();
        for i in 0..(u64::try_from(SESSIONS_PER_ACCOUNT_MAX).unwrap() * 2 + 3) {
            s.create(UserId::new("alice"), 100 + i, 1_000_000).unwrap();
            s.create(UserId::new("bob"), 100 + i, 1_000_000).unwrap();
        }
        for who in ["alice", "bob"] {
            let n: i64 = db
                .lock()
                .unwrap()
                .query_row(
                    "SELECT COUNT(*) FROM login_sessions WHERE user = ?1",
                    params![who],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, i64::try_from(SESSIONS_PER_ACCOUNT_MAX).unwrap(), "{who}");
        }
    }

    #[test]
    fn the_old_table_is_dropped_once_with_its_live_sign_ins_counted_and_a_second_start_does_nothing()
     {
        let db = SqliteDb::open_in_memory().unwrap();
        db.lock()
            .unwrap()
            .execute_batch(
                "CREATE TABLE sessions (id TEXT PRIMARY KEY, user TEXT NOT NULL, created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL); \
                 INSERT INTO sessions VALUES ('plain-id-1', 'alice', 10, 4000000000), ('plain-id-2', 'alice', 11, 4000000000), ('plain-id-3', 'bob', 12, 5);",
            )
            .unwrap();
        let first = SqliteAccountStore::new(db.clone()).unwrap();
        // Three rows, two of them live: the line counts the people who were signed in, not the rows.
        assert_eq!(first.migration().old_sign_ins_ended, 2);
        assert_eq!(
            count(
                &db,
                "SELECT COUNT(*) FROM sqlite_master WHERE name = 'sessions'"
            ),
            0
        );
        assert_eq!(
            count(
                &db,
                "SELECT COUNT(*) FROM sqlite_master WHERE name = 'login_sessions'"
            ),
            1
        );
        assert_eq!(count(&db, "SELECT COUNT(*) FROM login_sessions"), 0);
        // The same file opened again, by every store: nothing to do and nothing to say.
        assert_eq!(
            SqliteAccountStore::new(db.clone())
                .unwrap()
                .migration()
                .old_sign_ins_ended,
            0
        );
        let s = SqliteSessionStore::new(db.clone()).unwrap();
        // The old ids are not sessions, in whatever form.
        for id in ["plain-id-1", "plain-id-2", "plain-id-3"] {
            assert!(s.get(&SessionId(id.into()), 20).unwrap().is_none());
        }
        let a = s.create(UserId::new("alice"), 30, 1_000).unwrap();
        assert!(s.get(&a.id, 31).unwrap().is_some());
    }

    #[test]
    fn a_database_with_only_expired_old_sign_ins_drops_the_table_and_counts_nobody() {
        let db = SqliteDb::open_in_memory().unwrap();
        db.lock()
            .unwrap()
            .execute_batch(
                "CREATE TABLE sessions (id TEXT PRIMARY KEY, user TEXT NOT NULL, created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL); \
                 INSERT INTO sessions VALUES ('plain-id-1', 'alice', 10, 100), ('plain-id-2', 'bob', 11, 5);",
            )
            .unwrap();
        let first = SqliteAccountStore::new(db.clone()).unwrap();
        assert_eq!(
            first.migration().old_sign_ins_ended,
            0,
            "nobody was signed in: the line says nothing"
        );
        assert_eq!(
            count(
                &db,
                "SELECT COUNT(*) FROM sqlite_master WHERE name = 'sessions'"
            ),
            0,
            "the table is dropped all the same"
        );
    }

    #[test]
    fn a_database_that_never_had_the_old_table_says_nothing_to_remove() {
        let db = SqliteDb::open_in_memory().unwrap();
        assert_eq!(
            SqliteAccountStore::new(db)
                .unwrap()
                .migration()
                .old_sign_ins_ended,
            0
        );
    }
}

/// The tokens of `user`, newest first, at most [`TOKENS_MAX`]; with `live_at`, only those that have not expired at that time (the bound then
/// counts live tokens only). No hash, no secret.
fn token_listing(db: &SqliteDb, user: &UserId, live_at: Option<i64>) -> Result<Vec<TokenListing>> {
    let conn = db.lock().map_err(be)?;
    let mut stmt = conn
        .prepare(
            "SELECT id, name, access, repos, expires_at, created_at, last_used_at FROM tokens WHERE user = ?1 \
             AND (?3 IS NULL OR expires_at IS NULL OR expires_at > ?3) \
             ORDER BY COALESCE(created_at, 0) DESC, rowid DESC LIMIT ?2",
        )
        .map_err(be)?;
    let rows = stmt
        .query_map(
            params![user.as_str(), sql_limit(TOKENS_MAX).map_err(be)?, live_at],
            |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<i64>>(4)?,
                    r.get::<_, Option<i64>>(5)?,
                    r.get::<_, Option<i64>>(6)?,
                ))
            },
        )
        .map_err(be)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(be)?;
    rows.into_iter()
        .map(|(id, name, access, repos, exp, created, used)| {
            Ok(TokenListing {
                id: id.unwrap_or_default(),
                name: name.unwrap_or_default(),
                scope: scope_from(access, repos, exp)?,
                created_at: sql_opt_u64(created).map_err(be)?,
                last_used_at: sql_opt_u64(used).map_err(be)?,
            })
        })
        .collect()
}
