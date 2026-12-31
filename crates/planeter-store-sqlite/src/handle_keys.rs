//! **Migration 2, `handle_keys_and_account_log`: the first change of the file that an older program cannot undo** (RFC 016 Amendment 3, S-1 to S-6;
//! package G2). **Exclusive** (M-9): no program's open runs it on a file that has tables; `planeter operator database upgrade --yes` does
//! ([`crate::migrate::bring_up_exclusive`]); a file with no table at all (a fresh one) takes it at its open, with migration 1, in one transaction
//! (an older program cannot hold a file that did not exist; nothing is undone).
//!
//! **What it does, in one transaction (the runner's), in this order:**
//!
//! 1. **Three rebuilds** (the standard rebuild: new table, rows copied, old dropped, new renamed, index made): `org_roles.org_key`, `teams.org_key`
//!    and `repositories.owner_key`, each `TEXT NOT NULL` with **no `DEFAULT`** (a writer that forgets the key fails loudly; it does not store a lie),
//!    **the column last**, every old column, primary key and `UNIQUE (owner_kind, owner, name)` unchanged, and one **non-unique** index on each key
//!    (`org_roles_org_key`, `teams_org_key`, `repositories_owner_key`). Each row keeps its `rowid` (the order of insertion, which the queries
//!    name). **The keys are made in Rust, row by row, while copying** ([`fold`]): SQL has no function for it and `lower()` is the thing being removed.
//! 2. **The two triggers** `account_events_no_update` and `account_events_no_delete`: the engine holds what the interface already promises
//!    (I-6): the account log is append-only.
//! 3. **The checks inside it:** the row count of each of the three tables is the same after the copy as before (a difference fails the migration and
//!    it is undone). The runner then ends with `PRAGMA foreign_key_check` (the act, G1). `PRAGMA integrity_check` is **not** run here (it reads the
//!    whole file); the corpus run does it after.
//!
//! **M-10 (the rebuild rule): a migration that rebuilds a table that has a trigger drops and recreates that trigger in the same transaction.** None of
//! the three tables has one (and no table references them: no foreign key, no view), which `tests/handle_keys.rs` shows by listing every trigger of
//! a fresh file and of every migrated file and failing on any difference, so that the next rebuild cannot lose one.
//!
//! **Frozen (M-6): a released migration is never edited.** The SQL text below is pinned by a hash (`frozen`); a changed word fails it with *"write
//! migration 3"*. **The migration owns its fold:** [`fold`] is a frozen copy of what `planeter_core::creation::handle_key` is today
//! (`to_ascii_lowercase`); a test holds the two equal on every handle of every file of the corpus and on a list of awkward ones, and **if
//! `handle_key` ever changes that test fails and says to write migration 3 to recompute**, never to edit this one.
//!
//! **The room (M-5), an honest bound and not the size of the file:** `needed = 2 × (the bytes of the rows of the three tables) + 64 pages + the
//! log`. The rows are copied once (the new tables, with the key added) and every page written is written to the log whole, so the rows count twice;
//! 64 pages cover what is not a row (the three new tables and their indexes at one page each, the pages of `sqlite_master` that change, the free list);
//! the log is added because it cannot shrink until a checkpoint. **A 5 GiB file whose three tables hold a few kilobytes asks for a few hundred
//! kilobytes**, not 5 GiB. A fresh file asks for nothing.

use rusqlite::{Connection, params};

use crate::migrate::{Footprint, Migration, Need, Report};

/// The record's name for this migration (the golden's: `corpus-v2/fingerprints/schema-version-2.json` has it in `schema_migrations`).
pub(crate) const NAME: &str = "handle_keys_and_account_log";

/// **The fold of this migration, frozen** (see the module): the ASCII lower-case form, as `planeter_core::creation::handle_key` is today. A copy on
/// purpose: a released migration must not call live code that may change later.
fn fold(handle: &str) -> String {
    handle.to_ascii_lowercase()
}

/// What `needed` adds beyond the rows, in pages (see the module).
const MARGIN_PAGES: u64 = 64;
/// What a row costs beyond its columns' bytes in a table's page (the cell's header, the row's number, the pointer to it).
const ROW_OVERHEAD: u64 = 16;

// ---- the statements, in the order they run (the text the hash pins) -------------------------------------------------------------------------

const CREATE_ORG_ROLES: &str = "CREATE TABLE org_roles_v2 (
    user TEXT NOT NULL,
    org  TEXT NOT NULL,
    role TEXT NOT NULL,
    org_key TEXT NOT NULL,
    PRIMARY KEY (user, org)
)";
const READ_ORG_ROLES: &str = "SELECT rowid, user, org, role FROM org_roles ORDER BY rowid";
const COPY_ORG_ROLES: &str =
    "INSERT INTO org_roles_v2 (rowid, user, org, role, org_key) VALUES (?1, ?2, ?3, ?4, ?5)";
const DROP_ORG_ROLES: &str = "DROP TABLE org_roles";
const RENAME_ORG_ROLES: &str = "ALTER TABLE org_roles_v2 RENAME TO org_roles";
const INDEX_ORG_ROLES: &str = "CREATE INDEX org_roles_org_key ON org_roles (org_key)";

const CREATE_TEAMS: &str = "CREATE TABLE teams_v2 (
    team TEXT PRIMARY KEY,
    org  TEXT NOT NULL,
    org_key TEXT NOT NULL
)";
const READ_TEAMS: &str = "SELECT rowid, team, org FROM teams ORDER BY rowid";
const COPY_TEAMS: &str = "INSERT INTO teams_v2 (rowid, team, org, org_key) VALUES (?1, ?2, ?3, ?4)";
const DROP_TEAMS: &str = "DROP TABLE teams";
const RENAME_TEAMS: &str = "ALTER TABLE teams_v2 RENAME TO teams";
const INDEX_TEAMS: &str = "CREATE INDEX teams_org_key ON teams (org_key)";

const CREATE_REPOSITORIES: &str = "CREATE TABLE repositories_v2 (
    repo_id              TEXT PRIMARY KEY,
    owner_kind           TEXT NOT NULL,
    owner                TEXT NOT NULL,
    name                 TEXT NOT NULL,
    visibility           TEXT NOT NULL,
    created_at           INTEGER NOT NULL,
    prikk_format_version TEXT,
    path                 TEXT NOT NULL,
    proposals            TEXT NOT NULL DEFAULT 'members',
    state TEXT NOT NULL DEFAULT 'ready' CHECK (state IN ('creating', 'ready')),
    owner_key            TEXT NOT NULL,
    UNIQUE (owner_kind, owner, name)
)";
const READ_REPOSITORIES: &str = "SELECT rowid, repo_id, owner_kind, owner, name, visibility, created_at, prikk_format_version, path, proposals, state \
     FROM repositories ORDER BY rowid";
const COPY_REPOSITORIES: &str = "INSERT INTO repositories_v2 (rowid, repo_id, owner_kind, owner, name, visibility, created_at, prikk_format_version, \
     path, proposals, state, owner_key) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)";
const DROP_REPOSITORIES: &str = "DROP TABLE repositories";
const RENAME_REPOSITORIES: &str = "ALTER TABLE repositories_v2 RENAME TO repositories";
const INDEX_REPOSITORIES: &str = "CREATE INDEX repositories_owner_key ON repositories (owner_key)";

const TRIGGER_NO_UPDATE: &str =
    "CREATE TRIGGER account_events_no_update BEFORE UPDATE ON account_events
BEGIN SELECT RAISE(ABORT, 'account_events is append-only'); END";
const TRIGGER_NO_DELETE: &str =
    "CREATE TRIGGER account_events_no_delete BEFORE DELETE ON account_events
BEGIN SELECT RAISE(ABORT, 'account_events is append-only'); END";

const COUNT_ORG_ROLES: &str = "SELECT COUNT(*) FROM org_roles";
const COUNT_TEAMS: &str = "SELECT COUNT(*) FROM teams";
const COUNT_REPOSITORIES: &str = "SELECT COUNT(*) FROM repositories";
const COUNT_ORG_ROLES_V2: &str = "SELECT COUNT(*) FROM org_roles_v2";
const COUNT_TEAMS_V2: &str = "SELECT COUNT(*) FROM teams_v2";
const COUNT_REPOSITORIES_V2: &str = "SELECT COUNT(*) FROM repositories_v2";

/// **The text the hash pins (M-6):** every statement of the migration, in the order it runs.
#[cfg(test)]
pub(crate) fn sql_text() -> String {
    [
        CREATE_ORG_ROLES,
        READ_ORG_ROLES,
        COPY_ORG_ROLES,
        COUNT_ORG_ROLES,
        COUNT_ORG_ROLES_V2,
        DROP_ORG_ROLES,
        RENAME_ORG_ROLES,
        INDEX_ORG_ROLES,
        CREATE_TEAMS,
        READ_TEAMS,
        COPY_TEAMS,
        COUNT_TEAMS,
        COUNT_TEAMS_V2,
        DROP_TEAMS,
        RENAME_TEAMS,
        INDEX_TEAMS,
        CREATE_REPOSITORIES,
        READ_REPOSITORIES,
        COPY_REPOSITORIES,
        COUNT_REPOSITORIES,
        COUNT_REPOSITORIES_V2,
        DROP_REPOSITORIES,
        RENAME_REPOSITORIES,
        INDEX_REPOSITORIES,
        TRIGGER_NO_UPDATE,
        TRIGGER_NO_DELETE,
    ]
    .iter()
    .fold(String::new(), |mut s, sql| {
        s.push_str(sql);
        s.push('\n');
        s
    })
}

// ---- the named stops (a kill at each statement) --------------------------------------------------------------------------------------------

/// **Every point at which the tests stop the migration** (a thread's failure under `test-support`, or `PLANETER_FAILPOINT=<point>=<file>` in a debug
/// build: the process writes the file and stops for good, so that it can be killed exactly there): one after each statement of each rebuild, one
/// after each trigger, and one at the end (everything done, nothing committed). **Eighteen.** Its readers are the tests' (`testing::MIGRATION_2_POINTS`),
/// so a build without `test-support` does not have it.
#[cfg(feature = "test-support")]
pub const POINTS: [&str; 18] = [
    "m2_org_roles_after_create",
    "m2_org_roles_after_copy",
    "m2_org_roles_after_drop",
    "m2_org_roles_after_rename",
    "m2_org_roles_after_index",
    "m2_teams_after_create",
    "m2_teams_after_copy",
    "m2_teams_after_drop",
    "m2_teams_after_rename",
    "m2_teams_after_index",
    "m2_repositories_after_create",
    "m2_repositories_after_copy",
    "m2_repositories_after_drop",
    "m2_repositories_after_rename",
    "m2_repositories_after_index",
    "m2_after_trigger_no_update",
    "m2_after_trigger_no_delete",
    "m2_end",
];

#[cfg(feature = "test-support")]
fn point(name: &str) -> rusqlite::Result<()> {
    crate::testing::point(name)
}

#[cfg(not(feature = "test-support"))]
fn point(name: &str) -> rusqlite::Result<()> {
    crate::auth::failpoint(name)
        .map_err(|e| rusqlite::Error::InvalidParameterName(format!("failpoint {name}: {e}")))
}

// ---- the work ------------------------------------------------------------------------------------------------------------------------------

fn counted(conn: &Connection, sql: &str) -> rusqlite::Result<i64> {
    conn.query_row(sql, [], |r| r.get(0))
}

/// The rows of a table were all copied: the same count before the old table goes.
fn same_rows(conn: &Connection, table: &str, old: &str, new: &str) -> rusqlite::Result<()> {
    let (a, b) = (counted(conn, old)?, counted(conn, new)?);
    if a != b {
        return Err(rusqlite::Error::InvalidParameterName(format!(
            "the rows of {table} were not all copied ({a} before, {b} after)"
        )));
    }
    Ok(())
}

fn rebuild_org_roles(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(CREATE_ORG_ROLES)?;
    point("m2_org_roles_after_create")?;
    {
        let mut read = conn.prepare(READ_ORG_ROLES)?;
        let mut write = conn.prepare(COPY_ORG_ROLES)?;
        let mut rows = read.query([])?;
        while let Some(r) = rows.next()? {
            let org: String = r.get(2)?;
            write.execute(params![
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                org,
                r.get::<_, String>(3)?,
                fold(&org)
            ])?;
        }
    }
    same_rows(conn, "org_roles", COUNT_ORG_ROLES, COUNT_ORG_ROLES_V2)?;
    point("m2_org_roles_after_copy")?;
    conn.execute_batch(DROP_ORG_ROLES)?;
    point("m2_org_roles_after_drop")?;
    conn.execute_batch(RENAME_ORG_ROLES)?;
    point("m2_org_roles_after_rename")?;
    conn.execute_batch(INDEX_ORG_ROLES)?;
    point("m2_org_roles_after_index")
}

fn rebuild_teams(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(CREATE_TEAMS)?;
    point("m2_teams_after_create")?;
    {
        let mut read = conn.prepare(READ_TEAMS)?;
        let mut write = conn.prepare(COPY_TEAMS)?;
        let mut rows = read.query([])?;
        while let Some(r) = rows.next()? {
            let org: String = r.get(2)?;
            write.execute(params![
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                org,
                fold(&org)
            ])?;
        }
    }
    same_rows(conn, "teams", COUNT_TEAMS, COUNT_TEAMS_V2)?;
    point("m2_teams_after_copy")?;
    conn.execute_batch(DROP_TEAMS)?;
    point("m2_teams_after_drop")?;
    conn.execute_batch(RENAME_TEAMS)?;
    point("m2_teams_after_rename")?;
    conn.execute_batch(INDEX_TEAMS)?;
    point("m2_teams_after_index")
}

fn rebuild_repositories(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(CREATE_REPOSITORIES)?;
    point("m2_repositories_after_create")?;
    {
        let mut read = conn.prepare(READ_REPOSITORIES)?;
        let mut write = conn.prepare(COPY_REPOSITORIES)?;
        let mut rows = read.query([])?;
        while let Some(r) = rows.next()? {
            let owner: String = r.get(3)?;
            write.execute(params![
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                owner,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, i64>(6)?,
                r.get::<_, Option<String>>(7)?,
                r.get::<_, String>(8)?,
                r.get::<_, String>(9)?,
                r.get::<_, String>(10)?,
                fold(&owner)
            ])?;
        }
    }
    same_rows(
        conn,
        "repositories",
        COUNT_REPOSITORIES,
        COUNT_REPOSITORIES_V2,
    )?;
    point("m2_repositories_after_copy")?;
    conn.execute_batch(DROP_REPOSITORIES)?;
    point("m2_repositories_after_drop")?;
    conn.execute_batch(RENAME_REPOSITORIES)?;
    point("m2_repositories_after_rename")?;
    conn.execute_batch(INDEX_REPOSITORIES)?;
    point("m2_repositories_after_index")
}

/// The work of migration 2, in the runner's transaction.
fn run(conn: &Connection) -> rusqlite::Result<Report> {
    rebuild_org_roles(conn)?;
    rebuild_teams(conn)?;
    rebuild_repositories(conn)?;
    conn.execute_batch(TRIGGER_NO_UPDATE)?;
    point("m2_after_trigger_no_update")?;
    conn.execute_batch(TRIGGER_NO_DELETE)?;
    point("m2_after_trigger_no_delete")?;
    point("m2_end")?;
    Ok(Report::default())
}

// ---- the room ------------------------------------------------------------------------------------------------------------------------------

/// The bytes of the rows of `table`, by the length of every column's value, and `ROW_OVERHEAD` for each row; **0 for a table that is not there**
/// (migration 1 has not made it yet: it will make it empty).
fn rows_bytes(conn: &Connection, table: &str, columns: &[&str]) -> rusqlite::Result<u64> {
    let exists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [table],
        |r| r.get(0),
    )?;
    if exists == 0 {
        return Ok(0);
    }
    // Only the columns the file has now: a file of an old release asks before migration 1 has run, and its `repositories` has fewer columns than the
    // table of today (the columns the baseline adds are empty until it runs, and the baseline's own room is asked of the baseline).
    let present: Vec<String> = conn
        .prepare("SELECT name FROM pragma_table_info(?1)")?
        .query_map([table], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<_>>()?;
    let width = columns
        .iter()
        .filter(|c| present.iter().any(|p| p == *c))
        .map(|c| format!("COALESCE(LENGTH(CAST({c} AS BLOB)), 0)"))
        .collect::<Vec<_>>()
        .join(" + ");
    let width = if width.is_empty() {
        "0".to_owned()
    } else {
        width
    };
    let sql = format!("SELECT COALESCE(SUM({width} + {ROW_OVERHEAD}), 0) FROM {table}");
    let bytes: i64 = conn.query_row(&sql, [], |r| r.get(0))?;
    Ok(u64::try_from(bytes).unwrap_or(u64::MAX))
}

/// **The room (M-5):** see the module. `2 × (the rows of the three tables) + 64 pages + the log`; **nothing for a file with no table.**
fn needed(conn: &Connection, f: &Footprint) -> rusqlite::Result<Need> {
    if !f.has_tables {
        return Ok(Need::default());
    }
    let rows = rows_bytes(conn, "org_roles", &["user", "org", "role"])?
        .saturating_add(rows_bytes(conn, "teams", &["team", "org"])?)
        .saturating_add(rows_bytes(
            conn,
            "repositories",
            &[
                "repo_id",
                "owner_kind",
                "owner",
                "name",
                "visibility",
                "created_at",
                "prikk_format_version",
                "path",
                "proposals",
                "state",
            ],
        )?);
    Ok(Need {
        here: rows
            .saturating_mul(2)
            .saturating_add(MARGIN_PAGES.saturating_mul(f.page_size))
            .saturating_add(f.log_bytes),
        temp: 0,
    })
}

/// The registry's second entry: **exclusive** (an older program that writes these tables without the new columns would fail on every write, or write a
/// wrong key).
pub(crate) const HANDLE_KEYS: Migration = Migration {
    version: 2,
    name: NAME,
    additive: false,
    needed,
    run,
};

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    /// **M-6: a released migration is never edited.** The SHA-256 of this migration's SQL text is pinned.
    const SQL_SHA256: &str = "adbbbc206435a00977463901d528976ac542b455fc7428b2b69aaa197ba8b1e5";

    #[test]
    fn the_sql_of_migration_2_is_frozen() {
        let hash: String = Sha256::digest(sql_text().as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            hash, SQL_SHA256,
            "migration 2 was edited: a released migration is frozen (M-6); write migration 3 instead"
        );
    }

    /// The words the failure of the fold test says (the handoff's): the fold is the migration's own and is never edited.
    const FOLD_MOVED: &str = "migration 2 keeps its own fold; write migration 3 to recompute";

    /// Every handle of the corpus: each text dump of the releases, the fresh files, the variants, and the stand-in of 0.15.0 and its collision variants,
    /// loaded into a memory database; every value of a column that holds an account's, an organization's or an owner's handle.
    fn corpus_handles() -> Vec<String> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let mut dumps = Vec::new();
        for dir in [
            root.join("corpus"),
            root.join("corpus/variants"),
            root.join("corpus-v2"),
            root.join("corpus-v2/variants"),
        ] {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_some_and(|e| e == "sql") {
                    dumps.push(path);
                }
            }
        }
        assert!(dumps.len() >= 22, "the corpus was read: {}", dumps.len());
        let mut handles = Vec::new();
        for path in dumps {
            let conn = Connection::open_in_memory().unwrap();
            conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
            conn.execute_batch(&std::fs::read_to_string(&path).unwrap())
                .unwrap();
            for (table, column) in [
                ("accounts", "user"),
                ("org_roles", "org"),
                ("org_roles", "user"),
                ("teams", "org"),
                ("repositories", "owner"),
            ] {
                let has: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name = ?2",
                        [table, column],
                        |r| r.get(0),
                    )
                    .unwrap();
                if has == 0 {
                    continue;
                }
                let mut stmt = conn
                    .prepare(&format!("SELECT DISTINCT {column} FROM {table}"))
                    .unwrap();
                handles.extend(
                    stmt.query_map([], |r| r.get::<_, String>(0))
                        .unwrap()
                        .map(Result::unwrap),
                );
            }
        }
        handles
    }

    /// **The migration's own fold equals the live one** on every handle of every file of the corpus and on a list of awkward ones: the empty handle,
    /// non-ASCII, the characters whose Unicode lower case is not their ASCII lower case (`\u{01C5}`, `\u{0130}`, `\u{00DF}`), and a handle of 255 bytes.
    #[test]
    fn the_migrations_own_fold_equals_handle_key_on_every_handle_of_the_corpus_and_the_awkward_ones()
     {
        let mut all = corpus_handles();
        assert!(all.len() > 20, "the corpus has handles: {}", all.len());
        all.extend(
            [
                "",
                "Alice",
                "ALICE",
                "alice",
                "\u{00C9}cole",
                "\u{01C5}",
                "\u{0130}stanbul",
                "stra\u{00DF}e",
                "\u{212A}elvin",
                "Acme-Corp_9",
                "\u{1F600}",
            ]
            .map(str::to_owned),
        );
        all.push("A".repeat(255));
        all.push("\u{00C9}".repeat(127));
        for h in &all {
            assert_eq!(
                fold(h),
                planeter_core::creation::handle_key(h),
                "{FOLD_MOVED}: {h:?}"
            );
        }
    }
}
