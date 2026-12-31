//! **The schema version of the file, and the one open** (RFC 016 Amendment 2, §1 to §4; the contract M-1 to M-9).
//!
//! The version of a file is the greatest `version` of its table `schema_migrations`, or 0 when the table is absent or empty (`PRAGMA user_version` is
//! not used). Every program that opens the file calls [`bring_up`] once, through [`crate::SqliteDb`]'s open, and the file comes out **at the version
//! this program knows, or the open is refused**; the stores no longer apply schema.
//!
//! * **M-1** the record is *validated* every time it is read (shape, no gap, the names this program knows, values of the form it writes): a record that
//!   is not is [`OpenError::Damaged`], never repaired and never printed.
//! * **M-2** the version is read **without the write lock**; a current file never takes it. Pending migrations run in order, **each in one
//!   `BEGIN IMMEDIATE` transaction that reads the version again inside it and writes its own row**. A program that cannot get the lock within the
//!   connection's busy timeout is [`OpenError::Busy`], never the raw error.
//! * **M-3** a file above this program's version is [`OpenError::TooNew`], **before any write**.
//! * **M-4** an error leaves the file as it was (one transaction); each migration is also written to be safe to run again.
//! * **M-5** each migration declares the room it needs ([`Migration::needed`], a function of the file); it is checked **before the first write**.
//! * **M-6** a released migration is never edited: a test pins the hash of each one's SQL text (`baseline::sql_text`).
//! * **M-7** an open of a complete, current file **writes nothing**: the version is read, nothing else is done.
//! * **M-9** each migration says whether it is *additive*; [`bring_up`] **refuses to run one declared exclusive**, before any write, with the typed
//!   [`OpenError::NeedsUpgrade`] (the numbers of what is pending). **The only way to run one is [`bring_up_exclusive`]**, which the command
//!   `planeter operator database upgrade --yes` calls (RFC 016 Amendment 3, S-4 to S-6): each pending migration in order, each in one
//!   `BEGIN IMMEDIATE` transaction that records itself, the room first, and `PRAGMA foreign_key_check` before the commit. **No program ever
//!   switches `PRAGMA foreign_keys`** (SQLite ignores it inside a transaction).

use std::path::Path;
use std::time::Instant;

use rusqlite::types::Value;
use rusqlite::{Connection, ErrorCode, Transaction, TransactionBehavior};

use planeter_store::StoreError;

use crate::auth::AccountsMigration;
use crate::stores::OpenError;

/// The program's version: what `applied_by` records.
pub(crate) const PROGRAM: &str = env!("CARGO_PKG_VERSION");

/// A file that was brought up to date by this open (never for a fresh file, and never when nothing was pending).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Migrated {
    /// The schema version the file is at now.
    pub to: u64,
    /// How long the migration took, in whole seconds.
    pub seconds: u64,
}

/// What a migration reports to its caller (the counts the server's start-up lines say; nothing else leaves a migration).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Report {
    pub accounts: AccountsMigration,
}

/// What an open found and did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Opened {
    pub migrated: Option<Migrated>,
    pub accounts: AccountsMigration,
}

/// What a migration may ask about the file before it declares the room it needs (all read before the first write).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Footprint {
    pub db_bytes: u64,
    pub log_bytes: u64,
    /// The file's page size (what a changed page costs in the log).
    pub page_size: u64,
    /// The file has a table of its own (it is not a fresh file).
    pub has_tables: bool,
    /// The old `sessions` table or the marker of an unfinished rewrite is there.
    pub rewrite_due: bool,
    /// A rewrite of the file follows the migrations (RFC 016 Amendment 3, A4): the caller is the server, which rewrites it itself right after, or the
    /// act, which drops the old `sessions` table and leaves the marker for the server's first start. Whoever drops the table asks for the rewrite's room.
    pub rewrite_follows: bool,
}

/// The free room a migration needs. `here` in the file's own directory; `temp`, when more than 0, in SQLite's temporary directory if that is
/// another filesystem (what `VACUUM` of the server's rewrite writes there).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Need {
    pub here: u64,
    pub temp: u64,
}

/// One migration of the registry.
pub(crate) struct Migration {
    pub version: u64,
    /// `[A-Za-z0-9._+-]{1,40}`: it is written to the record and read back by [`bring_up`].
    pub name: &'static str,
    /// Safe while an older program has the file open (M-9).
    pub additive: bool,
    /// The room it needs, as a function of the file (M-5).
    pub needed: fn(&Connection, &Footprint) -> rusqlite::Result<Need>,
    /// The work. It runs inside the runner's transaction and **must not begin or end one**.
    pub run: fn(&Connection) -> rusqlite::Result<Report>,
}

/// The answer to "how much room is free in this directory" (`None`: it cannot be asked, and the room is taken to be there). A test fakes it.
pub(crate) type FreeSpace<'a> = &'a dyn Fn(&Path) -> Option<u64>;

/// The real one.
pub(crate) fn free_space(path: &Path) -> Option<u64> {
    planeter_store::space::free_bytes(path).ok()
}

/// Everything [`bring_up`] is told that is not the connection.
pub(crate) struct Settings<'a> {
    /// The file (`None`: an in-memory database, which has no room to ask about).
    pub path: Option<&'a Path>,
    pub registry: &'a [Migration],
    pub free: FreeSpace<'a>,
    /// See [`Footprint::rewrite_follows`].
    pub rewrite_follows: bool,
}

// ---------------------------------------------------------------------------------------------------------------- the record (M-1)

/// The table. `version INTEGER PRIMARY KEY` is the rowid, so the greatest version is a read of its end.
pub(crate) const RECORD_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS schema_migrations (
    version    INTEGER PRIMARY KEY,
    name       TEXT NOT NULL,
    applied_at INTEGER NOT NULL,
    applied_by TEXT NOT NULL
);
";

/// `[A-Za-z0-9.+-]{1,40}` (and `_` too when `underscore`): the forms of `applied_by` (a version string) and of `name`.
fn plain(text: &str, underscore: bool) -> bool {
    !text.is_empty()
        && text.len() <= 40
        && text.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(b, b'.' | b'-' | b'+')
                || (underscore && b == b'_')
        })
}

/// A row of the record, validated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub version: u64,
    pub name: String,
    pub applied_by: String,
}

/// What the record says: the rows, valid in form, without a gap, from version 1.
#[derive(Debug, Default)]
pub(crate) struct Record {
    pub rows: Vec<Row>,
}

impl Record {
    pub fn version(&self) -> u64 {
        self.rows.len() as u64
    }
}

/// The three shapes the file's own answer to "is there a table `schema_migrations`" can take.
fn record_exists(conn: &Connection) -> rusqlite::Result<Result<bool, ()>> {
    let kind: Option<String> = conn
        .query_row(
            "SELECT type FROM sqlite_master WHERE name = 'schema_migrations'",
            [],
            |r| r.get(0),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            e => Err(e),
        })?;
    Ok(match kind.as_deref() {
        None => Ok(false),
        Some("table") => Ok(true),
        Some(_) => Err(()), // an index, a view or a trigger of that name: not ours
    })
}

/// The exact shape of the table: `PRAGMA table_info` in column order.
fn shape_is_ours(conn: &Connection) -> rusqlite::Result<bool> {
    let mut stmt = conn.prepare("PRAGMA table_info(schema_migrations)")?;
    let found = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?.to_ascii_uppercase(),
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(5)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let ours = [
        ("version", "INTEGER", 0, 1),
        ("name", "TEXT", 1, 0),
        ("applied_at", "INTEGER", 1, 0),
        ("applied_by", "TEXT", 1, 0),
    ];
    Ok(found.len() == ours.len()
        && found
            .iter()
            .zip(ours)
            .all(|(f, o)| f.0 == o.0 && f.1 == o.1 && f.2 == o.2 && f.3 == o.3))
}

/// Read and **validate** the record inside the caller's read (or write) transaction. `Ok(Err(()))` is a record that is damaged.
fn read_record(conn: &Connection) -> rusqlite::Result<Result<Record, ()>> {
    match record_exists(conn)? {
        Err(()) => return Ok(Err(())),
        Ok(false) => return Ok(Ok(Record::default())),
        Ok(true) => {}
    }
    if !shape_is_ours(conn)? {
        return Ok(Err(()));
    }
    let mut stmt = conn.prepare(
        "SELECT version, name, applied_at, applied_by FROM schema_migrations ORDER BY version",
    )?;
    let raw = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, Value>(0)?,
                r.get::<_, Value>(1)?,
                r.get::<_, Value>(2)?,
                r.get::<_, Value>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut rows = Vec::with_capacity(raw.len());
    for (version, name, at, by) in raw {
        let (Value::Integer(version), Value::Text(name), Value::Integer(at), Value::Text(by)) =
            (version, name, at, by)
        else {
            return Ok(Err(()));
        };
        if version < 1 || at < 1 || !plain(&name, true) || !plain(&by, false) {
            return Ok(Err(()));
        }
        // No gap, from 1: the n-th row is version n.
        if version as u64 != rows.len() as u64 + 1 {
            return Ok(Err(()));
        }
        rows.push(Row {
            version: version as u64,
            name,
            applied_by: by,
        });
    }
    Ok(Ok(Record { rows }))
}

/// What the record means for this program: how many of the registry's migrations are done, or why the open is refused (nothing is written).
fn judge(record: &Record, registry: &[Migration]) -> Result<usize, OpenError> {
    let known = registry.last().map_or(0, |m| m.version);
    // A name that is not this program's for a version it knows is a damaged record (never repaired).
    for row in &record.rows {
        if let Some(m) = registry.iter().find(|m| m.version == row.version)
            && m.name != row.name
        {
            return Err(OpenError::Damaged);
        }
    }
    let found = record.version();
    if found > known {
        let by = record
            .rows
            .last()
            .map(|r| r.applied_by.clone())
            .unwrap_or_default();
        return Err(OpenError::TooNew {
            found,
            known,
            applied_by: by,
        });
    }
    Ok(found as usize)
}

fn busy_or(e: rusqlite::Error) -> OpenError {
    match e.sqlite_error_code() {
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => OpenError::Busy,
        _ => OpenError::Database(StoreError::Backend(e.to_string())),
    }
}

/// The version of the file, read in a read transaction (no write lock), validated.
pub(crate) fn read_version(conn: &Connection, registry: &[Migration]) -> Result<usize, OpenError> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Deferred).map_err(busy_or)?;
    let record = read_record(&tx).map_err(busy_or)?;
    drop(tx);
    judge(&record.map_err(|()| OpenError::Damaged)?, registry)
}

// ------------------------------------------------------------------------------------------------------------------------ the open

fn file_len(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |m| m.len())
}

fn log_path(path: &Path) -> std::path::PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push("-wal");
    std::path::PathBuf::from(s)
}

fn table_exists(conn: &Connection, name: &str) -> rusqlite::Result<bool> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [name],
        |r| r.get::<_, i64>(0),
    )? > 0)
}

pub(crate) fn footprint(
    conn: &Connection,
    path: Option<&Path>,
    rewrite_follows: bool,
) -> rusqlite::Result<Footprint> {
    let has_tables = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name <> 'schema_migrations'",
        [],
        |r| r.get::<_, i64>(0),
    )? > 0;
    Ok(Footprint {
        page_size: conn
            .query_row("PRAGMA page_size", [], |r| r.get::<_, i64>(0))
            .ok()
            .and_then(|n| u64::try_from(n).ok())
            .unwrap_or(4096),
        db_bytes: path.map_or(0, file_len),
        log_bytes: path.map_or(0, |p| file_len(&log_path(p))),
        has_tables,
        rewrite_due: table_exists(conn, "sessions")? || table_exists(conn, "pending_rewrite")?,
        rewrite_follows,
    })
}

/// Is there room for `need` in the directory of `path`? `Err((needed, found, place))` when there is not. A filesystem that cannot be asked is taken
/// to have room.
pub(crate) fn verify_room(
    path: &Path,
    need: Need,
    free: FreeSpace<'_>,
) -> Result<(), (u64, u64, String)> {
    let here = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    if need.here > 0
        && let Some(found) = free(here)
        && found < need.here
    {
        return Err((need.here, found, here.display().to_string()));
    }
    if need.temp > 0
        && let Some(temp) = crate::auth::sqlite_temp_dir()
        && !planeter_store::space::same_filesystem(here, &temp).unwrap_or(true)
        && let Some(found) = free(&temp)
        && found < need.temp
    {
        return Err((need.temp, found, temp.display().to_string()));
    }
    Ok(())
}

/// How [`run_pending`] treats the migrations: the open runs only additive ones; the act runs every one and checks the foreign keys after each.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Open,
    Act,
}

/// The room the pending migrations need, asked before the first write (M-5). `Ok(())` when there is room, or when it cannot be asked.
fn room_for(
    conn: &Connection,
    s: &Settings<'_>,
    foot: &Footprint,
    pending: &[Migration],
) -> Result<(), OpenError> {
    let Some(path) = s.path else {
        return Ok(());
    };
    if !foot.has_tables {
        return Ok(());
    }
    let need = need_of(conn, foot, pending)?;
    verify_room(path, need, s.free).map_err(|(needed, free, place)| OpenError::NoRoom {
        needed,
        free,
        place,
    })
}

/// The room the act or the open asks for before its first write (what the preview prints and what [`room_for`] checks): **the migrations' own, plus,
/// when the old sign-in values are still to be rewritten, the rewrite's** (RFC 016 Amendment 3, A4; IS-158).
///
/// *The migrations' own* is the greatest any pending migration asks for. *The rewrite's* is **not folded into that maximum and not simply added to
/// it**: the migrations commit first, and what they wrote stays in the file and its log (new tables, new pages; none of it is freed for the rewrite),
/// so the rewrite then asks, at the server's first start, `rewrite_need` of the file *as the migrations leave it* (`at most` the file and its log
/// **plus** their own need), out of what the migrations left free. So the room that must be there **now** is `W + rewrite_need(file + W, log)`, where
/// `W` is the migrations' own figure: after the migrations `W` less is free, and the rewrite's check is made against the larger file. Measured
/// (`tools/rewrite-look`, `roomy`): the migrations took 0 MiB more of a tmpfs beyond the file; the rewrite took 2.00 times the file as extra room,
/// within the sixteenth the check adds. The figure of the server's own first-start check is unchanged (`auth::check_room`).
pub(crate) fn need_of(
    conn: &Connection,
    foot: &Footprint,
    pending: &[Migration],
) -> Result<Need, OpenError> {
    let mut need = Need::default();
    for m in pending {
        let n = (m.needed)(conn, foot).map_err(busy_or)?;
        need = Need {
            here: need.here.max(n.here),
            temp: need.temp.max(n.temp),
        };
    }
    if foot.rewrite_follows && foot.rewrite_due {
        let rewrite =
            crate::auth::rewrite_need(foot.db_bytes.saturating_add(need.here), foot.log_bytes);
        need = Need {
            here: need.here.saturating_add(rewrite.here),
            temp: need.temp.max(rewrite.temp),
        };
    }
    Ok(need)
}

/// **One migration inside the caller's transaction:** the record's table, the work, the check of the foreign keys (the act's way), the record's row.
fn apply(tx: &Transaction<'_>, m: &Migration, way: Way) -> Result<Report, OpenError> {
    let failed = |e: rusqlite::Error| match e.sqlite_error_code() {
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => OpenError::Busy,
        _ => OpenError::MigrationFailed {
            version: m.version,
            name: m.name,
            detail: e.to_string(),
        },
    };
    tx.execute_batch(RECORD_SCHEMA).map_err(failed)?;
    let report = (m.run)(tx).map_err(failed)?;
    if way == Way::Act {
        // A rebuild that leaves a row pointing at nothing is not committed (G1): the check reads the whole file, inside the transaction.
        foreign_keys_hold(tx).map_err(failed)?;
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_secs().max(1));
    tx.execute(
        "INSERT INTO schema_migrations (version, name, applied_at, applied_by) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![m.version as i64, m.name, now as i64, PROGRAM],
    )
    .map_err(failed)?;
    Ok(report)
}

/// What a migration's report adds to what the open says: a report that counts nothing does not take away what an earlier migration counted.
fn note(opened: &mut Opened, report: Report) {
    if report.accounts != AccountsMigration::default() {
        opened.accounts = report.accounts;
    }
}

/// Run `pending`, in order, each in its own transaction (M-2, M-4). `Ok(Opened)` with `migrated` set only for a file that had tables.
fn run_pending(
    conn: &Connection,
    s: &Settings<'_>,
    foot: &Footprint,
    pending: &[Migration],
    way: Way,
) -> Result<Opened, OpenError> {
    let started = Instant::now();
    let mut opened = Opened::default();
    let mut ran = false;
    for m in pending {
        // M-2: the write lock first, then the version again inside it, then the work and the row, in one transaction.
        let tx =
            Transaction::new_unchecked(conn, TransactionBehavior::Immediate).map_err(busy_or)?;
        let record = read_record(&tx)
            .map_err(busy_or)?
            .map_err(|()| OpenError::Damaged)?;
        let now_done = judge(&record, s.registry)?;
        if now_done as u64 >= m.version {
            continue; // another program did it while this one waited; the transaction ends empty
        }
        let report = apply(&tx, m, way)?;
        tx.commit().map_err(|e| match e.sqlite_error_code() {
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => OpenError::Busy,
            _ => OpenError::MigrationFailed {
                version: m.version,
                name: m.name,
                detail: e.to_string(),
            },
        })?;
        ran = true;
        note(&mut opened, report);
        opened.migrated = Some(Migrated {
            to: m.version,
            seconds: 0,
        });
    }
    if let Some(m) = opened.migrated.as_mut() {
        m.seconds = started.elapsed().as_secs();
    }
    // "Brought up to date" is said by an open of a file that had tables (a fresh file is made, not migrated); the act always says what it did.
    if !(ran && (foot.has_tables || way == Way::Act)) {
        opened.migrated = None;
    }
    Ok(opened)
}

/// **A file with no table at all takes every migration at its open, the exclusive ones too, in one transaction** (RFC 016 Amendment 3, G2.1): no older
/// program can hold a file that did not exist, so nothing is undone, and the room is not asked (as it never was for a fresh file). **One path:** the same
/// registry and the same functions as the act's, so that a fresh file and a migrated one are the same file (the golden of version 2 is the fingerprint
/// of both). The write lock is taken first and **the file is looked at again inside it**: another program may have made it meanwhile (then this one
/// finds it done, or, if what is left is exclusive and the file now has tables, refuses as any open does).
fn run_fresh(conn: &Connection, s: &Settings<'_>) -> Result<Opened, OpenError> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate).map_err(busy_or)?;
    let record = read_record(&tx)
        .map_err(busy_or)?
        .map_err(|()| OpenError::Damaged)?;
    let done = judge(&record, s.registry)?;
    let pending = &s.registry[done..];
    if pending.is_empty() {
        return Ok(Opened::default()); // another program made the file while this one waited
    }
    let still_fresh = !footprint(&tx, s.path, s.rewrite_follows)
        .map_err(busy_or)?
        .has_tables;
    if !still_fresh && pending.iter().any(|m| !m.additive) {
        return Err(OpenError::NeedsUpgrade {
            pending: pending.iter().map(|m| m.version).collect(),
        });
    }
    let mut opened = Opened::default();
    for m in pending {
        note(&mut opened, apply(&tx, m, Way::Open)?);
    }
    tx.commit().map_err(busy_or)?;
    Ok(opened) // `migrated` stays `None`: a fresh file is made, not brought up to date
}

/// `PRAGMA foreign_key_check` is empty, or the error that names the first row (the table and the rowid; no value of the row).
fn foreign_keys_hold(conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare("PRAGMA foreign_key_check")?;
    let mut rows = stmt.query([])?;
    if let Some(row) = rows.next()? {
        let table: String = row.get(0)?;
        let rowid: Option<i64> = row.get(1)?;
        return Err(rusqlite::Error::InvalidParameterName(format!(
            "a foreign key does not hold after the migration (first: table {table}, rowid {})",
            rowid.map_or_else(|| "none".to_owned(), |r| r.to_string())
        )));
    }
    Ok(())
}

/// Bring the file behind `conn` to the version the registry knows, or refuse (see the module). `Ok(None)`: nothing was migrated by this program
/// (the file was current, was fresh, or another program did the work while this one waited). **A pending migration that is not additive is
/// refused here, before any write** ([`OpenError::NeedsUpgrade`]): the way to run it is [`bring_up_exclusive`].
pub(crate) fn bring_up(conn: &Connection, s: &Settings<'_>) -> Result<Opened, OpenError> {
    let done = read_version(conn, s.registry)?;
    let pending = &s.registry[done..];
    if pending.is_empty() {
        return Ok(Opened::default()); // M-7: nothing is written, nothing is said
    }
    let foot = footprint(conn, s.path, s.rewrite_follows).map_err(busy_or)?;
    // M-9: the gate. Before any write: a migration declared exclusive is not run on a file that has tables (the act's is the only way); **a file with
    // no table at all takes everything, in one transaction** (G2.1).
    if pending.iter().any(|m| !m.additive) {
        if foot.has_tables {
            return Err(OpenError::NeedsUpgrade {
                pending: pending.iter().map(|m| m.version).collect(),
            });
        }
        return run_fresh(conn, s);
    }
    room_for(conn, s, &foot, pending)?; // M-5: the room, before the first write.
    run_pending(conn, s, &foot, pending, Way::Open)
}

/// **The act** (RFC 016 Amendment 3, S-4): every pending migration, additive or not, in order, each in one transaction that takes the write lock
/// first and records itself in the same transaction; the room first (M-5); `PRAGMA foreign_key_check` after each and before its commit. `Ok` with
/// `migrated: None` and nothing written when nothing is pending (M-7). **Never switches `PRAGMA foreign_keys`.**
pub(crate) fn bring_up_exclusive(conn: &Connection, s: &Settings<'_>) -> Result<Opened, OpenError> {
    let done = read_version(conn, s.registry)?;
    let pending = &s.registry[done..];
    if pending.is_empty() {
        return Ok(Opened::default());
    }
    let foot = footprint(conn, s.path, s.rewrite_follows).map_err(busy_or)?;
    room_for(conn, s, &foot, pending)?;
    run_pending(conn, s, &foot, pending, Way::Act)
}

/// One pending migration, as the preview names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    pub version: u64,
    pub name: &'static str,
    /// Safe while an older program has the file open (M-9); a migration that is not is why the open refuses.
    pub additive: bool,
}

/// What the act would do and ask for, read without a write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The schema version of the file now.
    pub from: u64,
    /// The pending migrations, in the order they would run (empty: nothing to do).
    pub pending: Vec<Pending>,
    /// The sizes of the database file and of its log, in bytes.
    pub db_bytes: u64,
    pub log_bytes: u64,
    /// The room the act asks for in the file's own directory (and where), and what is free there (`None`: it cannot be asked).
    pub needed: u64,
    pub free: Option<u64>,
    pub place: String,
}

/// What the act would do on this file: **read only** (a read transaction; nothing is written).
pub(crate) fn plan(conn: &Connection, s: &Settings<'_>) -> Result<Plan, OpenError> {
    let done = read_version(conn, s.registry)?;
    let pending = &s.registry[done..];
    let foot = footprint(conn, s.path, s.rewrite_follows).map_err(busy_or)?;
    let need = if pending.is_empty() || !foot.has_tables {
        Need::default()
    } else {
        need_of(conn, &foot, pending)?
    };
    let here = s
        .path
        .and_then(Path::parent)
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    Ok(Plan {
        from: done as u64,
        pending: pending
            .iter()
            .map(|m| Pending {
                version: m.version,
                name: m.name,
                additive: m.additive,
            })
            .collect(),
        db_bytes: foot.db_bytes,
        log_bytes: foot.log_bytes,
        needed: need.here,
        free: if s.path.is_some() {
            (s.free)(here)
        } else {
            None
        },
        place: here.display().to_string(),
    })
}

// ----------------------------------------------------------------------------------------------------------------------- the tests

#[cfg(test)]
mod tests {
    use super::*;

    fn conn() -> Connection {
        Connection::open_in_memory().unwrap()
    }

    fn nothing(_: &Connection) -> rusqlite::Result<Report> {
        Ok(Report::default())
    }

    fn no_room_needed(_: &Connection, _: &Footprint) -> rusqlite::Result<Need> {
        Ok(Need::default())
    }

    fn registry(additive: bool) -> Vec<Migration> {
        vec![Migration {
            version: 1,
            name: "one",
            additive,
            needed: no_room_needed,
            run: nothing,
        }]
    }

    fn settings<'a>(registry: &'a [Migration]) -> Settings<'a> {
        Settings {
            path: None,
            registry,
            free: &|_| None,
            rewrite_follows: false,
        }
    }

    #[test]
    fn a_record_that_is_not_of_the_form_is_damaged_and_a_name_is_checked() {
        let reg = registry(true);
        let c = conn();
        bring_up(&c, &settings(&reg)).unwrap();
        // the hostile `applied_by` and the long one
        for bad in ["a\u{1b}[2J", "x y", "", &"9".repeat(41)] {
            c.execute("UPDATE schema_migrations SET applied_by = ?1", [bad])
                .unwrap();
            assert!(
                matches!(read_version(&c, &reg), Err(OpenError::Damaged)),
                "{bad:?}"
            );
        }
        c.execute(
            "UPDATE schema_migrations SET applied_by = '0.15.0', name = 'other'",
            [],
        )
        .unwrap();
        assert!(matches!(read_version(&c, &reg), Err(OpenError::Damaged)));
        c.execute(
            "UPDATE schema_migrations SET name = 'one', applied_at = 0",
            [],
        )
        .unwrap();
        assert!(matches!(read_version(&c, &reg), Err(OpenError::Damaged)));
        c.execute("UPDATE schema_migrations SET applied_at = 5", [])
            .unwrap();
        assert_eq!(read_version(&c, &reg).unwrap(), 1);
    }

    #[test]
    fn the_runner_refuses_a_migration_declared_exclusive_before_it_writes_anything() {
        // M-9: the declaration has a reader.
        let reg = registry(false);
        // A file **with a table** (a file with none is made fresh, with every migration, at once: the next test).
        let c = conn();
        c.execute_batch("CREATE TABLE already_here (x INTEGER)")
            .unwrap();
        let e = bring_up(&c, &settings(&reg)).unwrap_err();
        assert!(
            matches!(&e, OpenError::NeedsUpgrade { pending } if pending == &[1]),
            "the typed refusal, with the pending numbers: {e:?}"
        );
        let tables: i64 = c
            .query_row("SELECT COUNT(*) FROM sqlite_master", [], |r| r.get(0))
            .unwrap();
        assert_eq!(tables, 1, "nothing was written, not even the record");
    }

    /// **A file with no table at all runs every migration at the open, exclusive ones too** (RFC 016 Amendment 3, G2.1): there is nothing to rebuild and
    /// nobody to refuse, the room is not asked, and the result is recorded.
    #[test]
    fn a_file_with_no_table_takes_every_migration_at_the_open_exclusive_too() {
        let reg = registry(false);
        let c = conn();
        let s = settings(&reg);
        let opened = bring_up(&c, &s).unwrap();
        assert!(
            opened.migrated.is_none(),
            "a fresh file is made, not brought up to date"
        );
        assert_eq!(read_version(&c, &reg).unwrap(), 1);
        // and a second open finds it done
        assert!(bring_up(&c, &s).unwrap().migrated.is_none());
    }

    fn make_dangling(c: &Connection) -> rusqlite::Result<Report> {
        c.execute_batch(
            "CREATE TABLE parent (id INTEGER PRIMARY KEY);
             CREATE TABLE child (p INTEGER REFERENCES parent (id) DEFERRABLE INITIALLY DEFERRED);
             INSERT INTO child (p) VALUES (7);",
        )?;
        Ok(Report::default())
    }

    fn foreign_keys(c: &Connection) -> i64 {
        c.query_row("PRAGMA foreign_keys", [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn the_act_checks_the_foreign_keys_before_it_commits_and_never_switches_the_pragma() {
        let one = |run: fn(&Connection) -> rusqlite::Result<Report>| {
            vec![Migration {
                version: 1,
                name: "rebuild",
                additive: false,
                needed: no_room_needed,
                run,
            }]
        };
        // a violation: refused, the tables are gone with the transaction, the pragma is as it was
        let bad = one(make_dangling);
        let c = conn();
        c.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        let e = bring_up_exclusive(&c, &settings(&bad)).unwrap_err();
        assert!(
            matches!(&e, OpenError::MigrationFailed { version: 1, detail, .. } if detail.contains("foreign key")),
            "{e:?}"
        );
        assert_eq!(foreign_keys(&c), 1, "the pragma is on after a refusal");
        let left: i64 = c
            .query_row("SELECT COUNT(*) FROM sqlite_master", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            left, 0,
            "nothing of the migration, not even the record, was kept"
        );
        // no violation: runs, and the pragma is still on
        let good = one(nothing);
        assert!(
            bring_up_exclusive(&c, &settings(&good))
                .unwrap()
                .migrated
                .is_some()
        );
        assert_eq!(foreign_keys(&c), 1, "the pragma is on after a success");
        // and the open's gate does not run it, whatever the pragma
        let c2 = conn();
        c2.execute_batch("CREATE TABLE already_here (x INTEGER)")
            .unwrap();
        assert!(matches!(
            bring_up(&c2, &settings(&good)),
            Err(OpenError::NeedsUpgrade { .. })
        ));
    }

    /// **No code of this module switches `PRAGMA foreign_keys`** (SQLite ignores it inside a transaction, so a migration that needed it is a different
    /// design): the text before the tests names the pragma nowhere in code, only `foreign_key_check`.
    #[test]
    fn the_runner_has_no_statement_that_sets_foreign_keys() {
        let source = include_str!("migrate.rs");
        let code = &source[..source.find("#[cfg(test)]\nmod tests").unwrap()];
        for line in code.lines().filter(|l| !l.trim_start().starts_with("//")) {
            assert!(
                !line.to_ascii_lowercase().contains("pragma foreign_keys"),
                "{line}"
            );
        }
    }

    #[test]
    fn a_failure_inside_a_migration_leaves_nothing_and_the_next_open_completes() {
        fn half(c: &Connection) -> rusqlite::Result<Report> {
            c.execute_batch("CREATE TABLE half (a INTEGER)")?;
            c.execute_batch("THIS IS NOT SQL")?;
            Ok(Report::default())
        }
        let bad = vec![Migration {
            version: 1,
            name: "one",
            additive: true,
            needed: no_room_needed,
            run: half,
        }];
        let c = conn();
        let e = bring_up(&c, &settings(&bad)).unwrap_err();
        assert!(
            matches!(e, OpenError::MigrationFailed { version: 1, .. }),
            "{e:?}"
        );
        let tables: i64 = c
            .query_row("SELECT COUNT(*) FROM sqlite_master", [], |r| r.get(0))
            .unwrap();
        assert_eq!(tables, 0, "the half-made table and the record are gone");
        let good = registry(true);
        assert!(bring_up(&c, &settings(&good)).is_ok());
        assert_eq!(read_version(&c, &good).unwrap(), 1);
    }

    #[test]
    fn a_current_file_is_not_written_and_a_newer_one_is_refused_naming_its_program() {
        let reg = registry(true);
        let c = conn();
        bring_up(&c, &settings(&reg)).unwrap();
        c.execute(
            "INSERT INTO schema_migrations VALUES (2, 'later', 7, '9.9.9-rc1+x')",
            [],
        )
        .unwrap();
        match bring_up(&c, &settings(&reg)) {
            Err(OpenError::TooNew {
                found,
                known,
                applied_by,
            }) => assert_eq!((found, known, applied_by.as_str()), (2, 1, "9.9.9-rc1+x")),
            other => panic!("{other:?}"),
        }
        c.execute("DELETE FROM schema_migrations WHERE version = 1", [])
            .unwrap();
        assert!(
            matches!(bring_up(&c, &settings(&reg)), Err(OpenError::Damaged)),
            "a gap"
        );
    }
}
