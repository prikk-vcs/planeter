//! The SQLite review store (comments, decisions, moderation), moved whole from `planeter-store::review` (RFC 016 step C): the same schema, statements and pragmas.

use std::sync::atomic::{AtomicBool, Ordering};

use rusqlite::{OptionalExtension, params};

use crate::ints::{col_opt_u32, col_opt_u64, col_u32, col_u64, from_db, to_db};
use crate::sqlite::{SqliteDb, backend};
use planeter_store::review::check_comment;
use planeter_store::review::check_decision;
use planeter_store::review::check_hide;
use planeter_store::store::Result;
use planeter_store::{
    ChangeState, CommentRecord, DecisionOutcome, DecisionRecord, HiddenRecord, ModerationEntry,
    ModerationOutcome, ReviewFailPoint, ReviewStore, Rule, StoreError,
};

// ------------------------------------------------------------------------------------------------ SQLite

/// The schema, as created (idempotent). It sits beside the change tables (`comments.change_id` and `decisions.change_id`
/// refer to `changes`), so a database made by part 5 gets these tables and nothing else changes.
pub const REVIEW_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS comments (
    comment_id    TEXT PRIMARY KEY,
    change_id     TEXT NOT NULL REFERENCES changes (change_id),
    revision_seq  INTEGER NOT NULL CHECK (revision_seq >= 1),
    patch_id      TEXT CHECK (patch_id IS NULL OR length(patch_id) = 64),
    path          TEXT CHECK (path IS NULL OR (length(path) >= 1 AND length(path) <= 1024)),
    line_from     INTEGER CHECK (line_from IS NULL OR line_from >= 1),
    line_to       INTEGER CHECK (line_to IS NULL OR line_to >= 1),
    parent_id     TEXT REFERENCES comments (comment_id),
    author        TEXT NOT NULL CHECK (length(author) >= 1),
    body          TEXT NOT NULL CHECK (length(trim(body, ' ' || char(9, 10, 13))) >= 1 AND length(CAST(body AS BLOB)) <= 16384),
    created_at    INTEGER NOT NULL,
    hidden_by     TEXT,
    hidden_reason TEXT,
    hidden_at     INTEGER,
    CHECK ((line_from IS NULL) = (line_to IS NULL)),
    CHECK (line_from IS NULL OR line_from <= line_to),
    CHECK (line_from IS NULL OR path IS NOT NULL),
    CHECK ((hidden_by IS NULL AND hidden_reason IS NULL AND hidden_at IS NULL)
        OR (hidden_by IS NOT NULL AND hidden_reason IS NOT NULL AND hidden_at IS NOT NULL
            AND length(trim(hidden_reason, ' ' || char(9, 10, 13))) >= 1))
);
CREATE INDEX IF NOT EXISTS comments_by_change ON comments (change_id, created_at, comment_id);
CREATE INDEX IF NOT EXISTS comments_by_author ON comments (change_id, author, created_at);
CREATE INDEX IF NOT EXISTS comments_by_parent ON comments (parent_id);

CREATE TRIGGER IF NOT EXISTS comments_never_deleted BEFORE DELETE ON comments
BEGIN SELECT RAISE(ABORT, 'comments are never deleted'); END;
CREATE TRIGGER IF NOT EXISTS comments_immutable
BEFORE UPDATE OF comment_id, change_id, revision_seq, patch_id, path, line_from, line_to, parent_id, author, body, created_at ON comments
BEGIN SELECT RAISE(ABORT, 'comments are immutable'); END;
CREATE TRIGGER IF NOT EXISTS comments_thread_depth BEFORE INSERT ON comments WHEN NEW.parent_id IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'a thread is one level deep within one proposal')
    WHERE NOT EXISTS (SELECT 1 FROM comments p WHERE p.comment_id = NEW.parent_id AND p.parent_id IS NULL AND p.change_id = NEW.change_id);
END;
CREATE TRIGGER IF NOT EXISTS comments_written_visible BEFORE INSERT ON comments WHEN NEW.hidden_by IS NOT NULL
BEGIN SELECT RAISE(ABORT, 'a comment is written visible; hiding is a separate act'); END;

CREATE TABLE IF NOT EXISTS comment_moderation (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    comment_id TEXT NOT NULL REFERENCES comments (comment_id),
    action     TEXT NOT NULL CHECK (action IN ('hide', 'unhide')),
    by_user    TEXT NOT NULL,
    reason     TEXT,
    at         INTEGER NOT NULL,
    CHECK ((action = 'hide') = (reason IS NOT NULL))
);
CREATE TRIGGER IF NOT EXISTS comment_moderation_append_only_u BEFORE UPDATE ON comment_moderation
BEGIN SELECT RAISE(ABORT, 'the moderation log is append-only'); END;
CREATE TRIGGER IF NOT EXISTS comment_moderation_append_only_d BEFORE DELETE ON comment_moderation
BEGIN SELECT RAISE(ABORT, 'the moderation log is append-only'); END;

CREATE TABLE IF NOT EXISTS decisions (
    change_id    TEXT NOT NULL REFERENCES changes (change_id),
    revision_seq INTEGER NOT NULL CHECK (revision_seq >= 1),
    reviewer     TEXT NOT NULL CHECK (length(reviewer) >= 1),
    verdict      TEXT NOT NULL CHECK (verdict IN ('approve', 'request-changes')),
    note         TEXT CHECK (note IS NULL OR length(CAST(note AS BLOB)) <= 2048),
    created_at   INTEGER NOT NULL,
    PRIMARY KEY (change_id, revision_seq, reviewer)
);
CREATE INDEX IF NOT EXISTS decisions_by_reviewer ON decisions (change_id, reviewer, created_at);

CREATE TABLE IF NOT EXISTS decision_history (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    change_id    TEXT NOT NULL REFERENCES changes (change_id),
    revision_seq INTEGER NOT NULL CHECK (revision_seq >= 1),
    reviewer     TEXT NOT NULL,
    verdict      TEXT NOT NULL CHECK (verdict IN ('approve', 'request-changes')),
    note         TEXT,
    created_at   INTEGER NOT NULL,
    superseded_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS decision_history_by_reviewer ON decision_history (change_id, reviewer, created_at);
CREATE TRIGGER IF NOT EXISTS decision_history_append_only_u BEFORE UPDATE ON decision_history
BEGIN SELECT RAISE(ABORT, 'the decision history is append-only'); END;
CREATE TRIGGER IF NOT EXISTS decision_history_append_only_d BEFORE DELETE ON decision_history
BEGIN SELECT RAISE(ABORT, 'the decision history is append-only'); END;
";

/// The SQLite [`ReviewStore`], over the server's shared database.
#[derive(Clone)]
pub struct SqliteReviewStore {
    db: SqliteDb,
    fail_after_history: std::sync::Arc<AtomicBool>,
}

impl SqliteReviewStore {
    /// Open over `db`, creating the tables, triggers and indexes if they are not there (idempotent). The `changes` table
    /// must exist (open [`crate::SqliteChangeStore`] on the same database first).
    pub fn new(db: SqliteDb) -> Result<Self> {
        db.apply_schema(REVIEW_SCHEMA)?;
        Ok(Self::attach(db))
    }

    /// **Without its schema step**: the store a caller has not opened ([`crate::Stores::open_core`]): over a private empty database, so that
    /// every call of it fails at once ("no such table") and none can read or write the real file.
    pub(crate) fn attach(db: SqliteDb) -> Self {
        Self {
            db,
            fail_after_history: Default::default(),
        }
    }
}

const SELECT_COMMENT: &str = "SELECT comment_id, change_id, revision_seq, patch_id, path, line_from, line_to, parent_id, author, body, created_at, hidden_by, hidden_reason, hidden_at FROM comments";

fn comment_from(r: &rusqlite::Row<'_>) -> rusqlite::Result<CommentRecord> {
    let hidden_by: Option<String> = r.get(11)?;
    let hidden_reason: Option<String> = r.get(12)?;
    let hidden_at: Option<u64> = col_opt_u64(r, 13)?;
    Ok(CommentRecord {
        comment_id: r.get(0)?,
        change_id: r.get(1)?,
        revision_seq: col_u32(r, 2)?,
        patch_id: r.get(3)?,
        path: r.get(4)?,
        line_from: col_opt_u32(r, 5)?,
        line_to: col_opt_u32(r, 6)?,
        parent: r.get(7)?,
        author: r.get(8)?,
        body: r.get(9)?,
        created_at: col_u64(r, 10)?,
        hidden: match (hidden_by, hidden_reason, hidden_at) {
            (Some(by), Some(reason), Some(at)) => Some(HiddenRecord { by, reason, at }),
            _ => None,
        },
    })
}

fn decision_from(r: &rusqlite::Row<'_>) -> rusqlite::Result<DecisionRecord> {
    Ok(DecisionRecord {
        change_id: r.get(0)?,
        revision_seq: col_u32(r, 1)?,
        reviewer: r.get(2)?,
        verdict: r.get(3)?,
        note: r.get(4)?,
        created_at: col_u64(r, 5)?,
    })
}

/// A database rule that says no is the caller's mistake (`Invalid`), a taken key is a `Conflict`; anything else is the
/// backend's.
fn map_write(e: rusqlite::Error, taken: Rule) -> StoreError {
    if let rusqlite::Error::SqliteFailure(f, msg) = &e
        && f.code == rusqlite::ErrorCode::ConstraintViolation
    {
        let m = msg.clone().unwrap_or_default();
        if m.contains("UNIQUE") || m.contains("PRIMARY KEY") {
            return StoreError::Conflict(taken);
        }
        return StoreError::Invalid(if m.is_empty() {
            "a rule of the store".to_owned()
        } else {
            m
        });
    }
    backend(e)
}

impl ReviewStore for SqliteReviewStore {
    fn add_comment(&self, c: &CommentRecord) -> Result<()> {
        check_comment(c)?;
        let conn = self.db.lock()?;
        conn.execute(
            "INSERT INTO comments (comment_id, change_id, revision_seq, patch_id, path, line_from, line_to, parent_id, author, body, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                c.comment_id,
                c.change_id,
                i64::from(c.revision_seq),
                c.patch_id,
                c.path,
                c.line_from.map(i64::from),
                c.line_to.map(i64::from),
                c.parent,
                c.author,
                c.body,
                to_db(c.created_at)?
            ],
        )
        .map_err(|e| map_write(e, Rule::CommentId))?;
        Ok(())
    }

    fn get_comment(&self, id: &str) -> Result<Option<CommentRecord>> {
        let conn = self.db.lock()?;
        conn.query_row(
            &format!("{SELECT_COMMENT} WHERE comment_id = ?1"),
            params![id],
            comment_from,
        )
        .optional()
        .map_err(backend)
    }

    fn comment_threads(
        &self,
        change_id: &str,
        after: Option<(u64, &str)>,
        limit: usize,
    ) -> Result<Vec<CommentRecord>> {
        let conn = self.db.lock()?;
        // **Held, not changed (RFC 016 R-4, D2b T1.3 stop condition):** `t` is the time of a *cursor a person can send* (`?after=<time>.<id>`
        // parses as a `u64`), and a time above `i64::MAX` wraps here to a negative bound, which today answers "from the first comment".
        // Under the integer rule it would be refused, and **a value a person can send would be refused where it was wrapped before**:
        // the handoff says to stop and say so, so this one cast stays as it was (see the review request).
        let (t, id) = after.map(|(t, id)| (t as i64, id)).unwrap_or((-1, ""));
        let mut stmt = conn
            .prepare(&format!(
                "{SELECT_COMMENT} WHERE change_id = ?1 AND parent_id IS NULL AND (created_at > ?2 OR (created_at = ?2 AND comment_id > ?3)) ORDER BY created_at, comment_id LIMIT ?4"
            ))
            .map_err(backend)?;
        let rows = stmt
            .query_map(
                params![change_id, t, id, to_db(limit as u64)?],
                comment_from,
            )
            .map_err(backend)?;
        rows.collect::<std::result::Result<_, _>>().map_err(backend)
    }

    fn replies_of(&self, change_id: &str, parents: &[String]) -> Result<Vec<CommentRecord>> {
        if parents.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.db.lock()?;
        let marks = vec!["?"; parents.len()].join(",");
        let mut stmt = conn
            .prepare(&format!(
                "{SELECT_COMMENT} WHERE change_id = ?1 AND parent_id IN ({marks}) ORDER BY created_at, comment_id"
            ))
            .map_err(backend)?;
        let mut args: Vec<&dyn rusqlite::ToSql> = vec![&change_id];
        args.extend(parents.iter().map(|p| p as &dyn rusqlite::ToSql));
        let rows = stmt
            .query_map(args.as_slice(), comment_from)
            .map_err(backend)?;
        rows.collect::<std::result::Result<_, _>>().map_err(backend)
    }

    fn count_comments(&self, change_id: &str) -> Result<u64> {
        let conn = self.db.lock()?;
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM comments WHERE change_id = ?1",
                params![change_id],
                |r| r.get(0),
            )
            .map_err(backend)?;
        from_db(n)
    }

    fn comment_times(&self, change_id: &str, author: &str, since: u64) -> Result<Vec<u64>> {
        let conn = self.db.lock()?;
        let mut stmt = conn
            .prepare("SELECT created_at FROM comments WHERE change_id = ?1 AND author = ?2 AND created_at > ?3")
            .map_err(backend)?;
        let rows = stmt
            .query_map(params![change_id, author, to_db(since)?], |r| col_u64(r, 0))
            .map_err(backend)?;
        rows.map(|r| r.map_err(backend)).collect()
    }

    fn hide_comment(
        &self,
        id: &str,
        by: &str,
        reason: &str,
        now: u64,
    ) -> Result<ModerationOutcome> {
        check_hide(reason)?;
        let mut conn = self.db.lock()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(backend)?;
        let hidden: Option<Option<String>> = tx
            .query_row(
                "SELECT hidden_by FROM comments WHERE comment_id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()
            .map_err(backend)?;
        match hidden {
            None => return Ok(ModerationOutcome::NotFound),
            Some(Some(_)) => return Ok(ModerationOutcome::AlreadyInThatState),
            Some(None) => {}
        }
        // The row count is the answer (RFC 016 R-2): the log entry is written only when this call changed the row.
        let changed = tx
            .execute(
                "UPDATE comments SET hidden_by = ?2, hidden_reason = ?3, hidden_at = ?4 WHERE comment_id = ?1 AND hidden_by IS NULL",
                params![id, by, reason, to_db(now)?],
            )
            .map_err(|e| map_write(e, Rule::Comment))?;
        if changed != 1 {
            return Ok(ModerationOutcome::AlreadyInThatState);
        }
        tx.execute(
            "INSERT INTO comment_moderation (comment_id, action, by_user, reason, at) VALUES (?1, 'hide', ?2, ?3, ?4)",
            params![id, by, reason, to_db(now)?],
        )
        .map_err(backend)?;
        tx.commit().map_err(backend)?;
        Ok(ModerationOutcome::Done)
    }

    fn unhide_comment(&self, id: &str, by: &str, now: u64) -> Result<ModerationOutcome> {
        let mut conn = self.db.lock()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(backend)?;
        let hidden: Option<Option<String>> = tx
            .query_row(
                "SELECT hidden_by FROM comments WHERE comment_id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()
            .map_err(backend)?;
        match hidden {
            None => return Ok(ModerationOutcome::NotFound),
            Some(None) => return Ok(ModerationOutcome::AlreadyInThatState),
            Some(Some(_)) => {}
        }
        let changed = tx
            .execute(
                "UPDATE comments SET hidden_by = NULL, hidden_reason = NULL, hidden_at = NULL WHERE comment_id = ?1 AND hidden_by IS NOT NULL",
                params![id],
            )
            .map_err(backend)?;
        if changed != 1 {
            return Ok(ModerationOutcome::AlreadyInThatState);
        }
        tx.execute(
            "INSERT INTO comment_moderation (comment_id, action, by_user, reason, at) VALUES (?1, 'unhide', ?2, NULL, ?3)",
            params![id, by, to_db(now)?],
        )
        .map_err(backend)?;
        tx.commit().map_err(backend)?;
        Ok(ModerationOutcome::Done)
    }

    fn moderation_log(&self, id: &str) -> Result<Vec<ModerationEntry>> {
        let conn = self.db.lock()?;
        let mut stmt = conn
            .prepare("SELECT comment_id, action, by_user, reason, at FROM comment_moderation WHERE comment_id = ?1 ORDER BY id")
            .map_err(backend)?;
        let rows = stmt
            .query_map(params![id], |r| {
                Ok(ModerationEntry {
                    comment_id: r.get(0)?,
                    action: r.get(1)?,
                    by: r.get(2)?,
                    reason: r.get(3)?,
                    at: col_u64(r, 4)?,
                })
            })
            .map_err(backend)?;
        rows.collect::<std::result::Result<_, _>>().map_err(backend)
    }

    fn record_decision(&self, d: &DecisionRecord) -> Result<DecisionOutcome> {
        check_decision(d)?;
        // One immediate transaction: the proposal is read as open and the revision as there, and the decision is written, with no other writer
        // between (RFC 016 Amendment 1 §2.3: a decision racing a close is never recorded after it).
        let mut conn = self.db.lock()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(backend)?;
        let state: Option<String> = tx
            .query_row(
                "SELECT state FROM changes WHERE change_id = ?1",
                params![d.change_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(backend)?;
        match state.as_deref() {
            None => return Ok(DecisionOutcome::NoSuchRevision),
            Some("open") => {}
            Some(other) => {
                return Ok(DecisionOutcome::ProposalNotOpen(ChangeState::parse(other)?));
            }
        }
        let has_revision: Option<i64> = tx
            .query_row(
                "SELECT 1 FROM revisions WHERE change_id = ?1 AND seq = ?2",
                params![d.change_id, i64::from(d.revision_seq)],
                |r| r.get(0),
            )
            .optional()
            .map_err(backend)?;
        if has_revision.is_none() {
            return Ok(DecisionOutcome::NoSuchRevision);
        }
        // The replaced decision, if any, goes to the history in the same transaction: the copy is a conditional `INSERT … SELECT` whose row
        // count (0 or 1) is whether there was one to replace, and the decision itself is one row, written once (RFC 016 R-2).
        tx.execute(
            "INSERT INTO decision_history (change_id, revision_seq, reviewer, verdict, note, created_at, superseded_at)
             SELECT change_id, revision_seq, reviewer, verdict, note, created_at, ?4 FROM decisions
             WHERE change_id = ?1 AND revision_seq = ?2 AND reviewer = ?3",
            params![d.change_id, i64::from(d.revision_seq), d.reviewer, to_db(d.created_at)?],
        )
        .map_err(|e| map_write(e, Rule::Decision))?;
        if self.fail_after_history.load(Ordering::Relaxed) {
            return Err(StoreError::Backend(
                "injected failure after the history insert".to_owned(),
            ));
        }
        let written = tx
            .execute(
                "INSERT INTO decisions (change_id, revision_seq, reviewer, verdict, note, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (change_id, revision_seq, reviewer)
             DO UPDATE SET verdict = excluded.verdict, note = excluded.note, created_at = excluded.created_at",
                params![
                    d.change_id,
                    i64::from(d.revision_seq),
                    d.reviewer,
                    d.verdict,
                    d.note,
                    to_db(d.created_at)?
                ],
            )
            .map_err(|e| map_write(e, Rule::Decision))?;
        if written != 1 {
            return Err(StoreError::Backend("a decision was not written".to_owned()));
        }
        tx.commit().map_err(backend)?;
        Ok(DecisionOutcome::Recorded)
    }

    fn current_decisions(&self, change_id: &str) -> Result<Vec<DecisionRecord>> {
        let conn = self.db.lock()?;
        let mut stmt = conn
            .prepare("SELECT change_id, revision_seq, reviewer, verdict, note, created_at FROM decisions WHERE change_id = ?1 ORDER BY revision_seq, reviewer")
            .map_err(backend)?;
        let rows = stmt
            .query_map(params![change_id], decision_from)
            .map_err(backend)?;
        rows.collect::<std::result::Result<_, _>>().map_err(backend)
    }

    fn decisions_on(&self, pairs: &[(String, u32)]) -> Result<Vec<DecisionRecord>> {
        // One answer per distinct pair, in the order (proposal, revision); one read transaction, so the pairs are read at one moment.
        let distinct: std::collections::BTreeSet<(&str, u32)> =
            pairs.iter().map(|(c, s)| (c.as_str(), *s)).collect();
        let mut conn = self.db.lock()?;
        let tx = conn.transaction().map_err(backend)?;
        let mut out = Vec::new();
        {
            let mut stmt = tx
                .prepare("SELECT change_id, revision_seq, reviewer, verdict, note, created_at FROM decisions WHERE change_id = ?1 AND revision_seq = ?2 ORDER BY reviewer")
                .map_err(backend)?;
            for (c, s) in distinct {
                let rows = stmt
                    .query_map(params![c, i64::from(s)], decision_from)
                    .map_err(backend)?;
                for r in rows {
                    out.push(r.map_err(backend)?);
                }
            }
        }
        Ok(out)
    }

    fn decision_history(&self, change_id: &str) -> Result<Vec<DecisionRecord>> {
        let conn = self.db.lock()?;
        let mut stmt = conn
            .prepare("SELECT change_id, revision_seq, reviewer, verdict, note, created_at FROM decision_history WHERE change_id = ?1 ORDER BY id")
            .map_err(backend)?;
        let rows = stmt
            .query_map(params![change_id], decision_from)
            .map_err(backend)?;
        rows.collect::<std::result::Result<_, _>>().map_err(backend)
    }

    fn decision_times(&self, change_id: &str, reviewer: &str, since: u64) -> Result<Vec<u64>> {
        let conn = self.db.lock()?;
        let mut stmt = conn
            .prepare(
                "SELECT created_at FROM decisions WHERE change_id = ?1 AND reviewer = ?2 AND created_at > ?3
                 UNION ALL
                 SELECT created_at FROM decision_history WHERE change_id = ?1 AND reviewer = ?2 AND created_at > ?3",
            )
            .map_err(backend)?;
        let rows = stmt
            .query_map(params![change_id, reviewer, to_db(since)?], |r| {
                col_u64(r, 0)
            })
            .map_err(backend)?;
        rows.map(|r| r.map_err(backend)).collect()
    }

    fn inject_failure(&self, point: ReviewFailPoint, on: bool) {
        match point {
            ReviewFailPoint::AfterHistoryInsert => {
                self.fail_after_history.store(on, Ordering::Relaxed)
            }
        }
    }
}
