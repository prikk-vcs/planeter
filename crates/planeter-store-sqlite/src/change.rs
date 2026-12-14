//! The SQLite change store (changes, revisions, intents), moved whole from `planeter-store::change` (RFC 016 step C): the same schema, statements and pragmas.

use rusqlite::{OptionalExtension, params};

use crate::sqlite::{SqliteDb, backend};
use planeter_store::change::validate_leave;
use planeter_store::store::Result;
use planeter_store::{
    ChangeRecord, ChangeState, ChangeStore, ClaimOutcome, FailPoint, IntentRecord, IntentState,
    LeaveOutcome, NewRevision, RecordOutcome, RepoFlags, RepoId, RevisionRecord, RevisionTarget,
    StoreError, Usage, pack_ids, unpack_ids,
};

// ------------------------------------------------------------------------------------------------ SQLite

/// The schema, as created (idempotent). Indexes serve the usage queries and the listings.
pub const CHANGE_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS changes (
    change_id     TEXT PRIMARY KEY,
    repo_id       TEXT NOT NULL,
    title         TEXT NOT NULL,
    description   TEXT NOT NULL,
    target_ref    TEXT,
    state         TEXT NOT NULL CHECK (state IN ('open', 'landed', 'closed')),
    closed_reason TEXT,
    opened_by     TEXT NOT NULL,
    opened_at     INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL,
    retain_until  INTEGER
);
CREATE INDEX IF NOT EXISTS changes_by_repo_state ON changes (repo_id, state);
CREATE INDEX IF NOT EXISTS changes_open_by_principal ON changes (repo_id, opened_by, state);

CREATE TABLE IF NOT EXISTS revisions (
    revision_id        TEXT PRIMARY KEY,
    change_id          TEXT NOT NULL REFERENCES changes (change_id),
    repo_id            TEXT NOT NULL,
    seq                INTEGER NOT NULL CHECK (seq >= 1),
    artifact_digest    TEXT NOT NULL,
    artifact_bytes     INTEGER NOT NULL CHECK (artifact_bytes >= 0),
    declared_base      TEXT,
    claim_ids          BLOB NOT NULL,      -- 32 raw bytes per id
    added_patch_ids    BLOB NOT NULL,      -- 32 raw bytes per id
    declared_patch_ids BLOB,               -- NULL: no declaration (a push by plain prikk)
    claim_outcomes     TEXT NOT NULL,      -- JSON
    submitter          TEXT NOT NULL,
    author_key_ids     TEXT NOT NULL,      -- JSON
    created_at         INTEGER NOT NULL,
    UNIQUE (change_id, seq),
    UNIQUE (repo_id, artifact_digest)
);
CREATE INDEX IF NOT EXISTS revisions_by_submitter ON revisions (repo_id, submitter);

CREATE TABLE IF NOT EXISTS intents (
    intent_id       TEXT PRIMARY KEY,
    repo_id         TEXT NOT NULL,
    artifact_digest TEXT NOT NULL,
    pending_before  BLOB NOT NULL,         -- 32 raw bytes per id; written once, by the first attempt
    principal       TEXT NOT NULL,
    started_at      INTEGER NOT NULL,
    attempts        INTEGER NOT NULL CHECK (attempts >= 1),
    state           TEXT NOT NULL CHECK (state IN ('open', 'complete', 'abandoned')),
    completed_at    INTEGER,
    revision_id     TEXT REFERENCES revisions (revision_id),
    artifact_bytes  INTEGER NOT NULL DEFAULT 0   -- owed while the intent is open (IS-50); 0 for rows made before
);
CREATE UNIQUE INDEX IF NOT EXISTS intents_one_open_per_artifact ON intents (repo_id, artifact_digest) WHERE state = 'open';

CREATE TABLE IF NOT EXISTS repo_flags (
    repo_id        TEXT PRIMARY KEY,
    needs_recovery INTEGER NOT NULL CHECK (needs_recovery IN (0, 1)),
    reason         TEXT,
    since          INTEGER
);
";

/// The SQLite [`ChangeStore`], over the server's shared database. Transactions are short and run under the
/// connection's mutex.
#[derive(Clone)]
pub struct SqliteChangeStore {
    db: SqliteDb,
    fail_after_revision: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl SqliteChangeStore {
    /// Open over `db`, creating the tables and indexes if they are not there (idempotent).
    pub fn new(db: SqliteDb) -> Result<Self> {
        db.apply_schema(CHANGE_SCHEMA)?;
        // A database made before the column existed gets it now (idempotent).
        db.ensure_column("intents", "artifact_bytes", "INTEGER NOT NULL DEFAULT 0")?;
        Ok(Self::attach(db))
    }

    /// **Without its schema step**: the store a caller has not opened ([`crate::Stores::open_core`]): over a private empty database, so that
    /// every call of it fails at once ("no such table") and none can read or write the real file.
    pub(crate) fn attach(db: SqliteDb) -> Self {
        Self {
            db,
            fail_after_revision: Default::default(),
        }
    }
}

type ChangeRow = (
    String,
    String,
    String,
    String,
    Option<String>,
    String,
    Option<String>,
    String,
    i64,
    i64,
    Option<i64>,
);
const SELECT_CHANGE: &str = "SELECT change_id, repo_id, title, description, target_ref, state, closed_reason, opened_by, opened_at, updated_at, retain_until FROM changes";

fn change_from(r: ChangeRow) -> Result<ChangeRecord> {
    Ok(ChangeRecord {
        change_id: r.0,
        repo_id: RepoId::new(r.1),
        title: r.2,
        description: r.3,
        target_ref: r.4,
        state: ChangeState::parse(&r.5)?,
        closed_reason: r.6,
        opened_by: r.7,
        opened_at: u64::try_from(r.8).unwrap_or(0),
        updated_at: u64::try_from(r.9).unwrap_or(0),
        retain_until: r.10.map(|v| u64::try_from(v).unwrap_or(0)),
    })
}

fn row_change(r: &rusqlite::Row<'_>) -> rusqlite::Result<ChangeRow> {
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
        r.get(9)?,
        r.get(10)?,
    ))
}

const SELECT_REVISION: &str = "SELECT revision_id, change_id, repo_id, seq, artifact_digest, artifact_bytes, declared_base, claim_ids, added_patch_ids, declared_patch_ids, claim_outcomes, submitter, author_key_ids, created_at FROM revisions";

fn revision_from(r: &rusqlite::Row<'_>) -> rusqlite::Result<Result<RevisionRecord>> {
    let claim_ids: Vec<u8> = r.get(7)?;
    let added: Vec<u8> = r.get(8)?;
    let declared: Option<Vec<u8>> = r.get(9)?;
    let outcomes: String = r.get(10)?;
    let keys: String = r.get(12)?;
    let rec = (|| -> Result<RevisionRecord> {
        let outcomes: Vec<(String, String)> = serde_json_lite::parse_pairs(&outcomes)
            .ok_or_else(|| StoreError::Invalid("claim_outcomes".to_owned()))?;
        Ok(RevisionRecord {
            revision_id: r.get(0).map_err(backend)?,
            change_id: r.get(1).map_err(backend)?,
            repo_id: RepoId::new(r.get::<_, String>(2).map_err(backend)?),
            seq: u32::try_from(r.get::<_, i64>(3).map_err(backend)?).unwrap_or(0),
            artifact_digest: r.get(4).map_err(backend)?,
            artifact_bytes: u64::try_from(r.get::<_, i64>(5).map_err(backend)?).unwrap_or(0),
            declared_base: r.get(6).map_err(backend)?,
            claim_ids: unpack_ids(&claim_ids)?,
            added_patch_ids: unpack_ids(&added)?,
            declared_patch_ids: declared.as_deref().map(unpack_ids).transpose()?,
            claim_outcomes: outcomes
                .into_iter()
                .map(|(claim_id, outcome)| ClaimOutcome { claim_id, outcome })
                .collect(),
            submitter: r.get(11).map_err(backend)?,
            author_key_ids: serde_json_lite::parse_strings(&keys)
                .ok_or_else(|| StoreError::Invalid("author_key_ids".to_owned()))?,
            created_at: u64::try_from(r.get::<_, i64>(13).map_err(backend)?).unwrap_or(0),
        })
    })();
    Ok(rec)
}

/// A tiny JSON writer/reader for the two short lists kept as text (no new dependency: the shapes are fixed).
mod serde_json_lite {
    pub fn write_strings(items: &[String]) -> String {
        let mut out = String::from("[");
        for (i, s) in items.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            quote(s, &mut out);
        }
        out.push(']');
        out
    }

    pub fn write_pairs(items: &[(String, String)]) -> String {
        let mut out = String::from("[");
        for (i, (a, b)) in items.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push('[');
            quote(a, &mut out);
            out.push(',');
            quote(b, &mut out);
            out.push(']');
        }
        out.push(']');
        out
    }

    fn quote(s: &str, out: &mut String) {
        out.push('"');
        for c in s.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                c => out.push(c),
            }
        }
        out.push('"');
    }

    struct Cur<'a> {
        s: &'a [u8],
        i: usize,
    }

    impl Cur<'_> {
        fn peek(&self) -> Option<u8> {
            self.s.get(self.i).copied()
        }
        fn eat(&mut self, c: u8) -> bool {
            if self.peek() == Some(c) {
                self.i += 1;
                true
            } else {
                false
            }
        }
        fn string(&mut self) -> Option<String> {
            if !self.eat(b'"') {
                return None;
            }
            let mut out = Vec::new();
            loop {
                let c = self.peek()?;
                self.i += 1;
                match c {
                    b'"' => return String::from_utf8(out).ok(),
                    b'\\' => {
                        let e = self.peek()?;
                        self.i += 1;
                        match e {
                            b'"' => out.push(b'"'),
                            b'\\' => out.push(b'\\'),
                            b'n' => out.push(b'\n'),
                            b'r' => out.push(b'\r'),
                            b't' => out.push(b'\t'),
                            b'u' => {
                                let hex =
                                    std::str::from_utf8(self.s.get(self.i..self.i + 4)?).ok()?;
                                self.i += 4;
                                let ch = char::from_u32(u32::from_str_radix(hex, 16).ok()?)?;
                                let mut buf = [0u8; 4];
                                out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                            }
                            _ => return None,
                        }
                    }
                    c => out.push(c),
                }
            }
        }
    }

    pub fn parse_strings(s: &str) -> Option<Vec<String>> {
        let mut c = Cur {
            s: s.as_bytes(),
            i: 0,
        };
        let mut out = Vec::new();
        if !c.eat(b'[') {
            return None;
        }
        if c.eat(b']') {
            return (c.i == s.len()).then_some(out);
        }
        loop {
            out.push(c.string()?);
            if c.eat(b']') {
                return (c.i == s.len()).then_some(out);
            }
            if !c.eat(b',') {
                return None;
            }
        }
    }

    pub fn parse_pairs(s: &str) -> Option<Vec<(String, String)>> {
        let mut c = Cur {
            s: s.as_bytes(),
            i: 0,
        };
        let mut out = Vec::new();
        if !c.eat(b'[') {
            return None;
        }
        if c.eat(b']') {
            return (c.i == s.len()).then_some(out);
        }
        loop {
            if !c.eat(b'[') {
                return None;
            }
            let a = c.string()?;
            if !c.eat(b',') {
                return None;
            }
            let b = c.string()?;
            if !c.eat(b']') {
                return None;
            }
            out.push((a, b));
            if c.eat(b']') {
                return (c.i == s.len()).then_some(out);
            }
            if !c.eat(b',') {
                return None;
            }
        }
    }
}

fn unique_violation(e: &rusqlite::Error) -> bool {
    matches!(e, rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation)
}

fn map_insert(e: rusqlite::Error, rule: &'static str) -> StoreError {
    if unique_violation(&e) {
        StoreError::Duplicate(rule)
    } else {
        backend(e)
    }
}

fn intent_from(r: &rusqlite::Row<'_>) -> rusqlite::Result<Result<IntentRecord>> {
    let blob: Vec<u8> = r.get(3)?;
    let state: String = r.get(7)?;
    let rec = (|| -> Result<IntentRecord> {
        Ok(IntentRecord {
            intent_id: r.get(0).map_err(backend)?,
            repo_id: RepoId::new(r.get::<_, String>(1).map_err(backend)?),
            artifact_digest: r.get(2).map_err(backend)?,
            pending_before: unpack_ids(&blob)?,
            principal: r.get(4).map_err(backend)?,
            started_at: u64::try_from(r.get::<_, i64>(5).map_err(backend)?).unwrap_or(0),
            attempts: u32::try_from(r.get::<_, i64>(6).map_err(backend)?).unwrap_or(0),
            state: IntentState::parse(&state)?,
            completed_at: r
                .get::<_, Option<i64>>(8)
                .map_err(backend)?
                .map(|v| u64::try_from(v).unwrap_or(0)),
            revision_id: r.get(9).map_err(backend)?,
            artifact_bytes: u64::try_from(r.get::<_, i64>(10).map_err(backend)?).unwrap_or(0),
        })
    })();
    Ok(rec)
}

const SELECT_INTENT: &str = "SELECT intent_id, repo_id, artifact_digest, pending_before, principal, started_at, attempts, state, completed_at, revision_id, artifact_bytes FROM intents";

impl ChangeStore for SqliteChangeStore {
    fn create_change(&self, c: &ChangeRecord) -> Result<()> {
        self.db
            .lock()?
            .execute(
                "INSERT INTO changes (change_id, repo_id, title, description, target_ref, state, closed_reason, opened_by, opened_at, updated_at, retain_until) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                params![c.change_id, c.repo_id.as_str(), c.title, c.description, c.target_ref, c.state.as_str(), c.closed_reason, c.opened_by, c.opened_at as i64, c.updated_at as i64, c.retain_until.map(|v| v as i64)],
            )
            .map_err(|e| if unique_violation(&e) { StoreError::Conflict("change id".to_owned()) } else { backend(e) })?;
        Ok(())
    }

    fn get_change(&self, id: &str) -> Result<Option<ChangeRecord>> {
        let conn = self.db.lock()?;
        let row = conn
            .query_row(
                &format!("{SELECT_CHANGE} WHERE change_id = ?1"),
                params![id],
                row_change,
            )
            .optional()
            .map_err(backend)?;
        row.map(change_from).transpose()
    }

    fn list_changes(
        &self,
        repo_id: &RepoId,
        state: Option<ChangeState>,
    ) -> Result<Vec<ChangeRecord>> {
        let conn = self.db.lock()?;
        let mut stmt = conn
            .prepare(&format!("{SELECT_CHANGE} WHERE repo_id = ?1 AND (?2 IS NULL OR state = ?2) ORDER BY opened_at DESC, change_id DESC"))
            .map_err(backend)?;
        let rows = stmt
            .query_map(
                params![repo_id.as_str(), state.map(ChangeState::as_str)],
                row_change,
            )
            .map_err(backend)?;
        rows.map(|r| change_from(r.map_err(backend)?)).collect()
    }

    fn leave_open(
        &self,
        id: &str,
        to: ChangeState,
        reason: Option<&str>,
        now: u64,
        retain_until: Option<u64>,
        expect_revisions: Option<u32>,
    ) -> Result<LeaveOutcome> {
        validate_leave(ChangeState::Open, to, reason)?;
        // One immediate transaction: of two callers, one waits for the other and then reads what the other did (R-2).
        let mut conn = self.db.lock()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(backend)?;
        let row: Option<(String, i64)> = tx
            .query_row(
                "SELECT state, (SELECT COUNT(*) FROM revisions WHERE change_id = ?1) FROM changes WHERE change_id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(backend)?;
        let Some((state, seen)) = row else {
            return Ok(LeaveOutcome::NotFound);
        };
        let from = ChangeState::parse(&state)?;
        if from != ChangeState::Open {
            return Ok(LeaveOutcome::NotOpen(from));
        }
        if expect_revisions.is_some_and(|k| seen != i64::from(k)) {
            return Ok(LeaveOutcome::RevisionsChanged);
        }
        tx.execute(
            "UPDATE changes SET state = ?2, closed_reason = ?3, updated_at = ?4, retain_until = ?5 WHERE change_id = ?1 AND state = 'open'",
            params![id, to.as_str(), (to == ChangeState::Closed).then(|| reason.unwrap_or_default().to_owned()), now as i64, retain_until.map(|v| v as i64)],
        )
        .map_err(backend)?;
        tx.commit().map_err(backend)?;
        Ok(LeaveOutcome::Left)
    }

    fn count_changes(&self, repo: &RepoId, state: Option<ChangeState>) -> Result<u64> {
        let conn = self.db.lock()?;
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM changes WHERE repo_id = ?1 AND (?2 IS NULL OR state = ?2)",
                params![repo.as_str(), state.map(ChangeState::as_str)],
                |r| r.get(0),
            )
            .map_err(backend)?;
        Ok(u64::try_from(n).unwrap_or(0))
    }

    fn expired_revisions(
        &self,
        now: u64,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<RevisionRecord>> {
        let conn = self.db.lock()?;
        let mut stmt = conn
            .prepare(&format!(
                "{SELECT_REVISION} WHERE revision_id > ?3 AND change_id IN (SELECT change_id FROM changes WHERE state IN ('landed', 'closed') AND retain_until IS NOT NULL AND retain_until < ?1) ORDER BY revision_id LIMIT ?2"
            ))
            .map_err(backend)?;
        let rows = stmt
            .query_map(
                params![now as i64, limit as i64, after.unwrap_or("")],
                revision_from,
            )
            .map_err(backend)?;
        rows.map(|r| r.map_err(backend)?).collect()
    }

    fn artifact_needed(&self, digest: &str, now: u64) -> Result<bool> {
        let conn = self.db.lock()?;
        let needed: i64 = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM revisions r JOIN changes c ON c.change_id = r.change_id WHERE r.artifact_digest = ?1 AND (c.state = 'open' OR c.retain_until IS NULL OR c.retain_until >= ?2)) OR EXISTS(SELECT 1 FROM intents WHERE artifact_digest = ?1 AND state = 'open')",
                params![digest, now as i64],
                |r| r.get(0),
            )
            .map_err(backend)?;
        Ok(needed != 0)
    }

    fn revisions_of(&self, id: &str) -> Result<Vec<RevisionRecord>> {
        let conn = self.db.lock()?;
        let mut stmt = conn
            .prepare(&format!(
                "{SELECT_REVISION} WHERE change_id = ?1 ORDER BY seq"
            ))
            .map_err(backend)?;
        let rows = stmt
            .query_map(params![id], revision_from)
            .map_err(backend)?;
        rows.map(|r| r.map_err(backend)?).collect()
    }

    fn revision_by_digest(&self, repo: &RepoId, digest: &str) -> Result<Option<RevisionRecord>> {
        let conn = self.db.lock()?;
        let row = conn
            .query_row(
                &format!("{SELECT_REVISION} WHERE repo_id = ?1 AND artifact_digest = ?2"),
                params![repo.as_str(), digest],
                revision_from,
            )
            .optional()
            .map_err(backend)?;
        row.transpose()
    }

    // The journal entry is one fact of eight, written once; a parameter struct would only move the list.
    #[allow(clippy::too_many_arguments)]
    fn open_or_resume_intent(
        &self,
        intent_id: &str,
        repo: &RepoId,
        digest: &str,
        artifact_bytes: u64,
        before: &[String],
        principal: &str,
        now: u64,
    ) -> Result<IntentRecord> {
        let blob = pack_ids(before)?;
        // Immediate: callers racing for one artifact take their turns, and each finds the intent the first one opened (I-2).
        let mut conn = self.db.lock()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(backend)?;
        let existing: Option<String> = tx
            .query_row("SELECT intent_id FROM intents WHERE repo_id = ?1 AND artifact_digest = ?2 AND state = 'open'", params![repo.as_str(), digest], |r| r.get(0))
            .optional()
            .map_err(backend)?;
        let id = match existing {
            Some(existing) => {
                tx.execute(
                    "UPDATE intents SET attempts = attempts + 1 WHERE intent_id = ?1",
                    params![existing],
                )
                .map_err(backend)?;
                existing
            }
            None => {
                tx.execute(
                    "INSERT INTO intents (intent_id, repo_id, artifact_digest, pending_before, principal, started_at, attempts, state, artifact_bytes) VALUES (?1,?2,?3,?4,?5,?6,1,'open',?7)",
                    params![intent_id, repo.as_str(), digest, blob, principal, now as i64, artifact_bytes as i64],
                )
                .map_err(|e| if unique_violation(&e) { StoreError::Conflict("intent id".to_owned()) } else { backend(e) })?;
                intent_id.to_owned()
            }
        };
        let rec = tx
            .query_row(
                &format!("{SELECT_INTENT} WHERE intent_id = ?1"),
                params![id],
                intent_from,
            )
            .map_err(backend)??;
        tx.commit().map_err(backend)?;
        Ok(rec)
    }

    fn get_intent(&self, id: &str) -> Result<Option<IntentRecord>> {
        let conn = self.db.lock()?;
        let row = conn
            .query_row(
                &format!("{SELECT_INTENT} WHERE intent_id = ?1"),
                params![id],
                intent_from,
            )
            .optional()
            .map_err(backend)?;
        row.transpose()
    }

    fn open_intents(&self, repo: &RepoId) -> Result<Vec<IntentRecord>> {
        let conn = self.db.lock()?;
        let mut stmt = conn
            .prepare(&format!("{SELECT_INTENT} WHERE repo_id = ?1 AND state = 'open' ORDER BY started_at, intent_id"))
            .map_err(backend)?;
        let rows = stmt
            .query_map(params![repo.as_str()], intent_from)
            .map_err(backend)?;
        rows.map(|r| r.map_err(backend)?).collect()
    }

    fn abandon_intent(&self, id: &str, now: u64) -> Result<bool> {
        let conn = self.db.lock()?;
        let n = conn
            .execute("UPDATE intents SET state = 'abandoned', completed_at = ?2 WHERE intent_id = ?1 AND state = 'open'", params![id, now as i64])
            .map_err(backend)?;
        Ok(n == 1)
    }

    fn record_revision(
        &self,
        intent_id: &str,
        target: RevisionTarget<'_>,
        revision: &NewRevision,
        now: u64,
    ) -> Result<RecordOutcome> {
        // Everything that can be refused without the database is refused first. (A `NewRevision` has no number: it is assigned below.)
        let claim_ids = pack_ids(&revision.claim_ids)?;
        let added = pack_ids(&revision.added_patch_ids)?;
        let declared = revision
            .declared_patch_ids
            .as_deref()
            .map(pack_ids)
            .transpose()?;
        let outcomes = serde_json_lite::write_pairs(
            &revision
                .claim_outcomes
                .iter()
                .map(|o| (o.claim_id.clone(), o.outcome.clone()))
                .collect::<Vec<_>>(),
        );
        let keys = serde_json_lite::write_strings(&revision.author_key_ids);
        // One immediate transaction: the intent, the proposal and the number are read and written under one lock (RFC 016 Amendment 1 §2.2).
        let mut conn = self.db.lock()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(backend)?;
        let intent = tx
            .query_row(
                &format!("{SELECT_INTENT} WHERE intent_id = ?1"),
                params![intent_id],
                intent_from,
            )
            .optional()
            .map_err(backend)?
            .transpose()?;
        let Some(intent) = intent else {
            return Ok(RecordOutcome::NotFound);
        };
        if intent.state != IntentState::Open {
            return Ok(RecordOutcome::IntentNotOpen);
        }
        if intent.repo_id != revision.repo_id || intent.artifact_digest != revision.artifact_digest
        {
            return Err(StoreError::Invalid(
                "the revision is not of the intent's artifact".to_owned(),
            ));
        }
        match target {
            RevisionTarget::New(c) => {
                if c.change_id != revision.change_id || c.repo_id != revision.repo_id {
                    return Err(StoreError::Invalid(
                        "the change is not the revision's".to_owned(),
                    ));
                }
                tx.execute(
                    "INSERT INTO changes (change_id, repo_id, title, description, target_ref, state, closed_reason, opened_by, opened_at, updated_at, retain_until) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                    params![c.change_id, c.repo_id.as_str(), c.title, c.description, c.target_ref, c.state.as_str(), c.closed_reason, c.opened_by, c.opened_at as i64, c.updated_at as i64, c.retain_until.map(|v| v as i64)],
                )
                .map_err(|e| if unique_violation(&e) { StoreError::Conflict("change id".to_owned()) } else { backend(e) })?;
            }
            RevisionTarget::Existing => {
                let state: Option<String> = tx
                    .query_row(
                        "SELECT state FROM changes WHERE change_id = ?1",
                        params![revision.change_id],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(backend)?;
                match state {
                    None => return Ok(RecordOutcome::NotFound),
                    Some(state) => {
                        let state = ChangeState::parse(&state)?;
                        if state != ChangeState::Open {
                            // Nothing was written; the intent is as it was (the caller decides what becomes of it).
                            return Ok(RecordOutcome::ProposalNotOpen(state));
                        }
                    }
                }
            }
        }
        // An artifact already recorded in the repository is told apart before the insert, so the refusal is typed.
        let same_artifact: Option<i64> = tx
            .query_row(
                "SELECT 1 FROM revisions WHERE repo_id = ?1 AND artifact_digest = ?2",
                params![revision.repo_id.as_str(), revision.artifact_digest],
                |r| r.get(0),
            )
            .optional()
            .map_err(backend)?;
        if same_artifact.is_some() {
            return Err(StoreError::Duplicate(
                "an identical artifact is one revision",
            ));
        }
        // The number is the next one of the proposal, **assigned here**, under the lock that no other recorder holds.
        let seq: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(seq), 0) + 1 FROM revisions WHERE change_id = ?1",
                params![revision.change_id],
                |r| r.get(0),
            )
            .map_err(backend)?;
        // A number that does not fit is a fault of the store, never a saturated number (RFC 016 R-4); it is found before anything is written.
        let assigned = u32::try_from(seq)
            .map_err(|_| StoreError::Backend("a revision number does not fit".to_owned()))?;
        tx.execute(
            "INSERT INTO revisions (revision_id, change_id, repo_id, seq, artifact_digest, artifact_bytes, declared_base, claim_ids, added_patch_ids, declared_patch_ids, claim_outcomes, submitter, author_key_ids, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
            params![revision.revision_id, revision.change_id, revision.repo_id.as_str(), seq, revision.artifact_digest, revision.artifact_bytes as i64, revision.declared_base, claim_ids, added, declared, outcomes, revision.submitter, keys, revision.created_at as i64],
        )
        .map_err(|e| map_insert(e, "a revision's identity and numbering are unique"))?;
        if self
            .fail_after_revision
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            // Dropping the transaction rolls everything back.
            return Err(StoreError::Backend(
                "injected failure after the revision insert".to_owned(),
            ));
        }
        // The row count is the answer: the intent was read as open under this lock, so one row changes; if none did, nothing is recorded.
        let closed = tx.execute("UPDATE intents SET state = 'complete', completed_at = ?2, revision_id = ?3 WHERE intent_id = ?1 AND state = 'open'", params![intent_id, now as i64, revision.revision_id]).map_err(backend)?;
        if closed != 1 {
            return Ok(RecordOutcome::IntentNotOpen);
        }
        tx.execute(
            "UPDATE changes SET updated_at = ?2 WHERE change_id = ?1",
            params![revision.change_id, now as i64],
        )
        .map_err(backend)?;
        tx.commit().map_err(backend)?;
        Ok(RecordOutcome::Recorded { seq: assigned })
    }

    fn repo_flags(&self, repo: &RepoId) -> Result<RepoFlags> {
        let conn = self.db.lock()?;
        let row: Option<(i64, Option<String>, Option<i64>)> = conn
            .query_row(
                "SELECT needs_recovery, reason, since FROM repo_flags WHERE repo_id = ?1",
                params![repo.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(backend)?;
        Ok(
            row.map_or_else(RepoFlags::default, |(n, reason, since)| RepoFlags {
                needs_recovery: n == 1,
                reason,
                since: since.map(|v| u64::try_from(v).unwrap_or(0)),
            }),
        )
    }

    fn set_needs_recovery(&self, repo: &RepoId, reason: &str, now: u64) -> Result<()> {
        self.db
            .lock()?
            .execute("INSERT INTO repo_flags (repo_id, needs_recovery, reason, since) VALUES (?1, 1, ?2, ?3) ON CONFLICT(repo_id) DO UPDATE SET needs_recovery = 1, reason = ?2, since = ?3", params![repo.as_str(), reason, now as i64])
            .map_err(backend)?;
        Ok(())
    }

    fn clear_needs_recovery(&self, repo: &RepoId) -> Result<()> {
        self.db
            .lock()?
            .execute("INSERT INTO repo_flags (repo_id, needs_recovery, reason, since) VALUES (?1, 0, NULL, NULL) ON CONFLICT(repo_id) DO UPDATE SET needs_recovery = 0, reason = NULL, since = NULL", params![repo.as_str()])
            .map_err(backend)?;
        Ok(())
    }

    fn flagged_repos(&self) -> Result<Vec<RepoId>> {
        let conn = self.db.lock()?;
        let mut stmt = conn
            .prepare("SELECT repo_id FROM repo_flags WHERE needs_recovery = 1 ORDER BY repo_id")
            .map_err(backend)?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(backend)?;
        rows.map(|r| r.map(RepoId::new).map_err(backend)).collect()
    }

    fn usage(&self, repo: &RepoId, principal: &str, now: u64) -> Result<Usage> {
        // **One snapshot**: the five reads are one read transaction, so a writer that moves an intent's bytes to a revision (in one transaction)
        // is seen in all of them or in none (the quotas rest on it; RFC 016 Amendment 1 §2.2).
        let mut conn = self.db.lock()?;
        let conn = conn.transaction().map_err(backend)?;
        let owed_by: i64 = conn
            .query_row("SELECT COALESCE(SUM(artifact_bytes), 0) FROM intents WHERE repo_id = ?1 AND state = 'open' AND principal = ?2", params![repo.as_str(), principal], |r| r.get(0))
            .map_err(backend)?;
        let owed_all: i64 = conn
            .query_row("SELECT COALESCE(SUM(artifact_bytes), 0) FROM intents WHERE repo_id = ?1 AND state = 'open'", params![repo.as_str()], |r| r.get(0))
            .map_err(backend)?;
        let open_changes: i64 = conn
            .query_row("SELECT COUNT(*) FROM changes WHERE repo_id = ?1 AND opened_by = ?2 AND state = 'open'", params![repo.as_str(), principal], |r| r.get(0))
            .map_err(backend)?;
        let accepted: i64 = conn
            .query_row("SELECT COALESCE(SUM(artifact_bytes), 0) FROM revisions WHERE repo_id = ?1 AND submitter = ?2", params![repo.as_str(), principal], |r| r.get(0))
            .map_err(backend)?;
        let retained: i64 = conn
            .query_row("SELECT COALESCE(SUM(r.artifact_bytes), 0) FROM revisions r JOIN changes c ON c.change_id = r.change_id WHERE r.repo_id = ?1 AND (c.state = 'open' OR (c.retain_until IS NOT NULL AND c.retain_until >= ?2))", params![repo.as_str(), now as i64], |r| r.get(0))
            .map_err(backend)?;
        Ok(Usage {
            open_changes: u64::try_from(open_changes).unwrap_or(0),
            accepted_bytes: u64::try_from(accepted.saturating_add(owed_by)).unwrap_or(0),
            repo_retained_bytes: u64::try_from(retained.saturating_add(owed_all)).unwrap_or(0),
        })
    }

    fn inject_failure(&self, point: FailPoint, on: bool) {
        match point {
            FailPoint::AfterRevisionInsert => self
                .fail_after_revision
                .store(on, std::sync::atomic::Ordering::Relaxed),
        }
    }
}
