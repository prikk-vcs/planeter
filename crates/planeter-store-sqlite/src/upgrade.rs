//! **The act of the upgrade, as the engine offers it** (RFC 016 Amendment 3, S-4 to S-6; package G1): [`preview`] says what a file needs and changes nothing,
//! [`upgrade`] runs every pending migration (the exclusive ones too) and is the **only** way an exclusive migration runs. The command
//! `planeter operator database upgrade [--yes]` is a thin caller of these two; **it holds the process lock** (the server stopped), which is not
//! this module's to take.
//!
//! * **`preview` writes nothing.** It opens the file read-write without creating it (a missing file is an error, never an empty database), sets
//!   only the busy timeout (no `journal_mode`, no `foreign_keys`: a pragma that could write is not set), and reads in a read transaction.
//! * **`upgrade`** opens as the server's open does (WAL, busy timeout, `foreign_keys = ON`), checks the room first (M-5), and runs each pending
//!   migration in order, each in one `BEGIN IMMEDIATE` transaction that records itself and is checked by `PRAGMA foreign_key_check` before its commit
//!   ([`crate::migrate::bring_up_exclusive`]). **It never switches `foreign_keys`.** A file that is current says so and is not written (M-7).

use std::path::Path;

use rusqlite::{Connection, OpenFlags};

use crate::migrate::{self, Migrated, Plan, Settings};
use crate::sqlite::registry_in_use;
use crate::stores::OpenError;

/// The wait for another program's write lock, as every open has it.
const BUSY_TIMEOUT_MS: u64 = 5000;

/// What [`upgrade`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upgraded {
    /// The file was current, at schema version `at`: nothing was written.
    NothingToDo { at: u64 },
    /// The file was brought up to date: the schema version it is at now and the seconds it took.
    Done(Migrated),
}

fn open_existing(path: &Path) -> Result<Connection, OpenError> {
    // No `SQLITE_OPEN_CREATE`: a path that is not a database is an error, never a new empty file.
    Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(crate::sqlite::open_error)
}

/// What the act would do on the file at `path`, and what it asks for. **Writes nothing.**
pub fn preview(path: &Path) -> Result<Plan, OpenError> {
    preview_with(path, &migrate::free_space)
}

/// The act on the file at `path`: every pending migration, in order (see the module). **The caller holds the process lock.**
pub fn upgrade(path: &Path) -> Result<Upgraded, OpenError> {
    upgrade_with(path, BUSY_TIMEOUT_MS, &migrate::free_space)
}

/// **Tests only:** [`preview`] with the answer to "how much room is free in this directory" chosen by the test.
#[cfg(feature = "test-support")]
pub fn preview_probing(
    path: &Path,
    free: &dyn Fn(&Path) -> Option<u64>,
) -> Result<Plan, OpenError> {
    preview_with(path, free)
}

/// **Tests only:** [`upgrade`] with the busy timeout in milliseconds and the room chosen by the test.
#[cfg(feature = "test-support")]
pub fn upgrade_probing(
    path: &Path,
    busy_ms: u64,
    free: &dyn Fn(&Path) -> Option<u64>,
) -> Result<Upgraded, OpenError> {
    upgrade_with(path, busy_ms, free)
}

fn preview_with(path: &Path, free: migrate::FreeSpace<'_>) -> Result<Plan, OpenError> {
    let conn = open_existing(path)?;
    conn.execute_batch(&format!("PRAGMA busy_timeout = {BUSY_TIMEOUT_MS};"))
        .map_err(crate::sqlite::open_error)?;
    migrate::plan(
        &conn,
        &Settings {
            path: Some(path),
            registry: registry_in_use(),
            free,
            // the act drops the old `sessions` table and leaves the marker: the rewrite follows at the server's first start, and the act asks for its room
            rewrite_follows: true,
        },
    )
}

fn upgrade_with(
    path: &Path,
    busy_ms: u64,
    free: migrate::FreeSpace<'_>,
) -> Result<Upgraded, OpenError> {
    act(path, busy_ms, free).map(|(done, _)| done)
}

/// The act, and what its migrations counted for the accounts (the counts the server's start-up line used to say; **tests** read them through
/// [`crate::testing::bring_to_current_reporting`]).
fn act(
    path: &Path,
    busy_ms: u64,
    free: migrate::FreeSpace<'_>,
) -> Result<(Upgraded, crate::AccountsMigration), OpenError> {
    let conn = open_existing(path)?;
    // The wait first, so that no later statement fails at once on another program's lock; then the modes every program's open sets.
    conn.execute_batch(&format!(
        "PRAGMA busy_timeout = {busy_ms};\nPRAGMA journal_mode = WAL;\nPRAGMA foreign_keys = ON;"
    ))
    .map_err(crate::sqlite::open_error)?;
    let opened = migrate::bring_up_exclusive(
        &conn,
        &Settings {
            path: Some(path),
            registry: registry_in_use(),
            free,
            // the act drops the old `sessions` table and leaves the marker: the rewrite follows at the server's first start, and the act asks for its room
            rewrite_follows: true,
        },
    )?;
    let accounts = opened.accounts;
    match opened.migrated {
        Some(m) => Ok((Upgraded::Done(m), accounts)),
        None => Ok((
            Upgraded::NothingToDo {
                at: migrate::read_version(&conn, registry_in_use())? as u64,
            },
            accounts,
        )),
    }
}

/// **Tests only:** the act, with the counts it made for the accounts (keys given, tokens identified, sign-ins ended).
#[cfg(feature = "test-support")]
pub(crate) fn act_reporting(path: &Path) -> Result<crate::AccountsMigration, OpenError> {
    act(path, BUSY_TIMEOUT_MS, &migrate::free_space).map(|(_, accounts)| accounts)
}
