//! **Tests only** (this module exists in this crate's own tests and under the `test-support` feature, which only a `[dev-dependencies]` entry of another
//! crate enables; a production build does not see it: `cargo tree -e features -p planeter` shows the feature for the tests only).
//!
//! **The apparatus of the one-way door, proved before the door exists** (RFC 016 Amendment 3, package G1). The production registry holds migration 1
//! and nothing else, so no program can meet an *exclusive* migration. Here are two **test-only** ones, each a registry of its own (`[baseline, …]`):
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
//! text, brought to version 1 by the production registry, with a byte-for-byte snapshot of the file and of its `-wal`, so that "nothing was changed"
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
}

thread_local! {
    static CHOSEN: Cell<Option<TestRegistry>> = const { Cell::new(None) };
    static STOP: Cell<Option<&'static str>> = const { Cell::new(None) };
}

/// This thread's opens use `registry` (`None`: the production registry again).
pub fn use_test_registry(registry: Option<TestRegistry>) {
    CHOSEN.with(|c| c.set(registry));
}

/// The test-only migrations of this thread fail at `point` (`test_exclusive_after_create`, `test_exclusive_after_copy`, `test_exclusive_after_drop`,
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
    })
}

/// The process's choice: a **debug** build reads `PLANETER_TEST_REGISTRY` (the release build has no such code, and a build without this module has
/// no registry to name).
#[cfg(debug_assertions)]
fn from_environment() -> Option<TestRegistry> {
    match std::env::var("PLANETER_TEST_REGISTRY").ok()?.as_str() {
        "pending-exclusive" => Some(TestRegistry::PendingExclusive),
        "violating-exclusive" => Some(TestRegistry::ViolatingExclusive),
        _ => None,
    }
}

#[cfg(not(debug_assertions))]
fn from_environment() -> Option<TestRegistry> {
    None
}

pub(crate) const PENDING_EXCLUSIVE: &[Migration] = &[BASELINE, TEST_EXCLUSIVE];
pub(crate) const VIOLATING_EXCLUSIVE: &[Migration] = &[BASELINE, TEST_VIOLATING];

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
fn point(name: &str) -> rusqlite::Result<()> {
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
    conn.execute_batch(
        "INSERT INTO teams_rebuilt (team, org, org_key) SELECT team, org, lower(org) FROM teams",
    )?;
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

/// A scratch file at **schema version 1**: made from `dump_text` (a corpus dump, or the stand-in fresh file), opened once by the **production**
/// registry (the baseline, additive), and **closed**, with the snapshot of what was left.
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
    use_test_registry(None);
    drop(crate::SqliteDb::open(&path).expect("the baseline brings the dump to version 1"));
    // Leave no log behind that a later open would have to replay: a checkpoint that truncates it (the file is closed by the drop above).
    {
        let c = Connection::open(&path).expect("reopen");
        let _ = c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
    }
    let snapshot = Snapshot::of(&path);
    VersionOne { path, snapshot }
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
