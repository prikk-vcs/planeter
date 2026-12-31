//! **Tests only** (this module exists in this crate's own tests and under the `test-support` feature, which only a `[dev-dependencies]` entry of another
//! crate enables; a production build does not see it: `cargo tree -e features -p planeter` shows the feature for the tests only).
//!
//! **The apparatus of the one-way door, proved before the door existed** (RFC 016 Amendment 3, package G1; package G2 then put migration 2 in the production
//! registry, and these stay: they prove the apparatus on a migration that has four statements and one that breaks a rule, and the registry that knows
//! version 1 only is what the older programs were). Here are the **test-only** registries, each of its own (`[baseline, …]`):
//!
//! * [`TestRegistry::PendingExclusive`]: migration 2, `test-exclusive`, declared `additive: false`, **four statements in the shape of a rebuild**
//!   (create a table, copy the rows, drop the old, rename the new), so that a kill has four places to land (`test_exclusive_after_create`,
//!   `…_after_copy`, `…_after_drop`, `…_after_rename`). It rebuilds `teams` (nothing references it) and adds a column `org_key` to it.
//! * [`TestRegistry::ViolatingExclusive`]: migration 2, `test-violating`, which leaves one row that points at nothing (a deferred foreign key), so
//!   that the check after the migration has something to refuse.
//!
//! **Which registry an open uses** is chosen by the test: for the thread, with [`use_test_registry`]; and for a **process** (the real binary, in a
//! **debug** build) by the variable `PLANETER_TEST_REGISTRY` (`pending-exclusive` or `violating-exclusive`). Neither exists in a release build.
//! The migrations stop at a named point two ways: [`set_test_migration_failpoint`] makes the thread's migration fail there (the rollback is then
//! observable), and `PLANETER_FAILPOINT=<point>=<file>` (the rewrite's hook, debug builds only) writes the file and stops for good, so that a test
//! can `SIGKILL` the process exactly there.
//!
//! **The helper that opens a version-1 file "as 0.17.0 would"** ([`version_one_file`], [`Snapshot`], [`open_with`]): a scratch file made from a dump's
//! text, brought to version 1 by the registry that knows version 1 only ([`TestRegistry::BaselineOnly`]), with a byte-for-byte snapshot of the file and of its `-wal`, so that "nothing was changed"
//! is a comparison and not a hope.

use std::cell::Cell;
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::baseline::{BASELINE, MARGIN};
use crate::migrate::{Footprint, Migration, Need, Report};
use crate::stores::OpenError;

/// The registries a test may name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestRegistry {
    /// `[baseline, test-exclusive]`: migration 2 is pending and exclusive.
    PendingExclusive,
    /// `[baseline, test-violating]`: migration 2 leaves a row that points at nothing.
    ViolatingExclusive,
    /// `[baseline]`: **a program that knows version 1 only** (what 0.15.0 and 0.16.0 were): the helper that makes a version-1 file, and the proof that such
    /// a program refuses a file of version 2.
    BaselineOnly,
}

thread_local! {
    static CHOSEN: Cell<Option<TestRegistry>> = const { Cell::new(None) };
    static STOP: Cell<Option<&'static str>> = const { Cell::new(None) };
}

/// This thread's opens use `registry` (`None`: the production registry again).
pub fn use_test_registry(registry: Option<TestRegistry>) {
    CHOSEN.with(|c| c.set(registry));
}

/// Every point at which migration 2 can be stopped (see `handle_keys`).
pub use crate::handle_keys::POINTS as MIGRATION_2_POINTS;

/// The test-only migrations of this thread, and migration 2, fail at `point` (`test_exclusive_after_create`, `test_exclusive_after_copy`, `test_exclusive_after_drop`,
/// `test_exclusive_after_rename`), or at none when `None`.
pub fn set_test_migration_failpoint(point: Option<&'static str>) {
    STOP.with(|c| c.set(point));
}

/// The registry this open uses when a test chose one (`None`: the production registry).
pub(crate) fn chosen() -> Option<&'static [Migration]> {
    let named = CHOSEN.with(Cell::get).or_else(from_environment);
    named.map(|r| match r {
        TestRegistry::PendingExclusive => PENDING_EXCLUSIVE,
        TestRegistry::ViolatingExclusive => VIOLATING_EXCLUSIVE,
        TestRegistry::BaselineOnly => BASELINE_ONLY,
    })
}

/// The process's choice: a **debug** build reads `PLANETER_TEST_REGISTRY` (the release build has no such code, and a build without this module has
/// no registry to name).
#[cfg(debug_assertions)]
fn from_environment() -> Option<TestRegistry> {
    match std::env::var("PLANETER_TEST_REGISTRY").ok()?.as_str() {
        "pending-exclusive" => Some(TestRegistry::PendingExclusive),
        "violating-exclusive" => Some(TestRegistry::ViolatingExclusive),
        "baseline-only" => Some(TestRegistry::BaselineOnly),
        _ => None,
    }
}

#[cfg(not(debug_assertions))]
fn from_environment() -> Option<TestRegistry> {
    None
}

pub(crate) const PENDING_EXCLUSIVE: &[Migration] = &[BASELINE, TEST_EXCLUSIVE];
pub(crate) const VIOLATING_EXCLUSIVE: &[Migration] = &[BASELINE, TEST_VIOLATING];
pub(crate) const BASELINE_ONLY: &[Migration] = &[BASELINE];

const TEST_EXCLUSIVE: Migration = Migration {
    version: 2,
    name: "test-exclusive",
    additive: false,
    needed: test_needed,
    run: test_exclusive,
};

const TEST_VIOLATING: Migration = Migration {
    version: 2,
    name: "test-violating",
    additive: false,
    needed: test_needed,
    run: test_violating,
};

/// Twice the file and its log, and the margin: the shape of a rebuild's room.
fn test_needed(_: &Connection, f: &Footprint) -> rusqlite::Result<Need> {
    Ok(Need {
        here: f
            .db_bytes
            .saturating_add(f.log_bytes)
            .saturating_mul(2)
            .saturating_add(MARGIN),
        temp: 0,
    })
}

/// A named stop: this thread's, then the process's (`PLANETER_FAILPOINT`, debug builds).
pub(crate) fn point(name: &str) -> rusqlite::Result<()> {
    if STOP.with(Cell::get) == Some(name) {
        return Err(rusqlite::Error::InvalidParameterName(format!(
            "failpoint {name}"
        )));
    }
    crate::auth::failpoint(name)
        .map_err(|e| rusqlite::Error::InvalidParameterName(format!("failpoint {name}: {e}")))
}

fn test_exclusive(conn: &Connection) -> rusqlite::Result<Report> {
    conn.execute_batch(
        "CREATE TABLE teams_rebuilt (team TEXT PRIMARY KEY, org TEXT NOT NULL, org_key TEXT NOT NULL DEFAULT '')",
    )?;
    point("test_exclusive_after_create")?;
    // (the keys are made in Rust, as migration 2's are: the engine has no SQL fold left)
    let rows: Vec<(String, String)> = conn
        .prepare("SELECT team, org FROM teams")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (team, org) in rows {
        conn.execute(
            "INSERT INTO teams_rebuilt (team, org, org_key) VALUES (?1, ?2, ?3)",
            rusqlite::params![team, org, org.to_ascii_lowercase()],
        )?;
    }
    point("test_exclusive_after_copy")?;
    conn.execute_batch("DROP TABLE teams")?;
    point("test_exclusive_after_drop")?;
    conn.execute_batch("ALTER TABLE teams_rebuilt RENAME TO teams")?;
    point("test_exclusive_after_rename")?;
    Ok(Report::default())
}

fn test_violating(conn: &Connection) -> rusqlite::Result<Report> {
    conn.execute_batch(
        "CREATE TABLE fk_parent (id INTEGER PRIMARY KEY);
         CREATE TABLE fk_child (p INTEGER REFERENCES fk_parent (id) DEFERRABLE INITIALLY DEFERRED);
         INSERT INTO fk_child (p) VALUES (7);",
    )?;
    Ok(Report::default())
}

// ------------------------------------------------------------------------------------------------------------------------ the helper

/// The bytes of the database file and of its write-ahead log (an absent log is empty), at one moment. Equality is byte-for-byte; [`Snapshot::digest`]
/// is a short, stable name for it to print.
#[derive(Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub file: Vec<u8>,
    pub log: Vec<u8>,
}

impl Snapshot {
    /// Read `db` and `db-wal`.
    pub fn of(db: &Path) -> Self {
        let mut wal = db.as_os_str().to_owned();
        wal.push("-wal");
        Self {
            file: std::fs::read(db).unwrap_or_default(),
            log: std::fs::read(PathBuf::from(wal)).unwrap_or_default(),
        }
    }

    /// `file <bytes> <fnv64 hex> / log <bytes> <fnv64 hex>`: FNV-1a over the bytes (not a security hash: a name to print; the comparison is the bytes).
    pub fn digest(&self) -> String {
        fn fnv(bytes: &[u8]) -> u64 {
            bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
                (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
            })
        }
        format!(
            "file {} B {:016x} / log {} B {:016x}",
            self.file.len(),
            fnv(&self.file),
            self.log.len(),
            fnv(&self.log)
        )
    }
}

impl std::fmt::Debug for Snapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.digest())
    }
}

/// A scratch file at **schema version 1**: made from `dump_text` (a corpus dump, or the stand-in fresh file), opened once by **a program that knows
/// version 1 only** (the baseline, additive: what 0.15.0 and 0.16.0 were), and **closed**, with the snapshot of what was left.
pub struct VersionOne {
    pub path: PathBuf,
    pub snapshot: Snapshot,
}

/// Make `dir/state.db` from `dump_text` and bring it to version 1 (`dir` exists). Foreign keys are off while the dump loads (a dump creates table by
/// table, a child before its parent).
pub fn version_one_file(dump_text: &str, dir: &Path) -> VersionOne {
    let path = dir.join("state.db");
    {
        let c = Connection::open(&path).expect("open the scratch file");
        c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys = OFF;")
            .expect("set the mode");
        c.execute_batch(dump_text).expect("load the dump");
    }
    use_test_registry(Some(TestRegistry::BaselineOnly));
    drop(crate::SqliteDb::open(&path).expect("the baseline brings the dump to version 1"));
    use_test_registry(None);
    // Leave no log behind that a later open would have to replay: a checkpoint that truncates it (the file is closed by the drop above).
    {
        let c = Connection::open(&path).expect("reopen");
        let _ = c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
    }
    let snapshot = Snapshot::of(&path);
    VersionOne { path, snapshot }
}

/// The migrations of the **production** registry, in order: `(version, name, additive)`. A test of the program holds that every one that is not
/// additive has the line the preview shows an operator (`planeter operator database upgrade`).
pub fn production_migrations() -> Vec<(u64, &'static str, bool)> {
    crate::baseline::REGISTRY
        .iter()
        .map(|m| (m.version, m.name, m.additive))
        .collect()
}

/// **The act, for a test of an old file:** bring the file at `path` to the current schema through the production registry (what `planeter operator
/// database upgrade --yes` does), so that the open that follows meets a file that is current. A file that is already current is left alone.
pub fn bring_to_current(path: &Path) {
    bring_to_current_reporting(path);
}

/// [`bring_to_current`], returning **what the act counted** for the accounts (the keys it gave, the tokens it identified, the old sign-ins it ended): the
/// numbers an open used to carry when it did this work itself. (`colliding_accounts` is the state read at an open, not the act's work: 0 here.)
pub fn bring_to_current_reporting(path: &Path) -> crate::AccountsMigration {
    crate::upgrade::act_reporting(path).expect("the act brings the old file to the current schema")
}

/// **The migrations' own need** for the pending migrations of the file at `path`, **without the rewrite's** (what the act asked for before A4, and what it
/// still asks for on a file that has no old sign-in values to rewrite): the greatest any pending migration of the production registry asks for.
pub fn migrations_own_need(path: &Path) -> u64 {
    let conn =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .expect("the file opens");
    let registry = crate::sqlite::registry_in_use();
    let done = crate::migrate::read_version(&conn, registry).expect("the record reads");
    let foot = crate::migrate::footprint(&conn, Some(path), false).expect("the footprint reads");
    crate::migrate::need_of(&conn, &foot, &registry[done..])
        .expect("the need reads")
        .here
}

/// Open `path` the way the program would **with `registry` named**, the room answered by `free`, the typed refusal returned. (This thread's choice
/// is restored when it returns.)
pub fn open_with(
    path: &Path,
    registry: Option<TestRegistry>,
    for_server: bool,
    free: &dyn Fn(&Path) -> Option<u64>,
) -> Result<crate::SqliteDb, OpenError> {
    let before = CHOSEN.with(Cell::get);
    use_test_registry(registry);
    let opened = crate::SqliteDb::open_probing(path, for_server, 5000, free);
    use_test_registry(before);
    opened
}
