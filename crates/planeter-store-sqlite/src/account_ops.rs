//! The account operations over SQLite: [`AccountOps`] for the shared database. **Each method is the body of a transaction (or a read) that
//! `AccountService` used to run itself, moved whole**: the same statements in the same order, the same refusals, the same events, built
//! inside the transaction from what it read or did. What the service computed before it (the hash, the key, the escaped reason, the time)
//! is what the method takes.

use std::collections::BTreeSet;

use rusqlite::params;

use planeter_auth::accounts::issuer_host;
use planeter_auth::{
    AccountDetail, AccountEvent, AccountEventKind, AccountEventStore as _, AccountList, AccountOps,
    AccountRefusal, AccountRow, EventBy, EventDetail, Granted, MadeToken, NewToken, OWN_LOG_EVENTS,
    OthersEnded, PasswordHash, PasswordWritten, RepoRole, Revoked, RevokedToken, SoleAdministrator,
    TokenError, TokenSpec,
};
use planeter_core::{RepoScope, Scope};
use planeter_store::{RepoId, UserId};

use crate::auth::{handle_taken, immediate, insert_new_token};
use crate::events::{SqliteAccountEventStore, insert_event};
use crate::ints::{col_opt_u64, sql_count_u32, sql_i64, sql_limit, sql_opt_u64, sql_usize};
use crate::sqlite::SqliteDb;

/// The account operations over the server's shared database.
#[derive(Clone)]
pub struct SqliteAccountOps {
    db: SqliteDb,
}

impl SqliteAccountOps {
    /// Open over `db` (the open made the tables and migrated the accounts).
    pub fn new(db: SqliteDb) -> Result<Self, planeter_auth::AccountError> {
        Ok(Self { db })
    }

    /// **Without its schema step**: the store a caller has not opened ([`crate::Stores::open_core`]): over a private empty database, so that
    /// every call of it fails at once ("no such table") and none can read or write the real file.
    pub(crate) fn attach(db: SqliteDb) -> Self {
        Self { db }
    }

    /// Run `work` in one immediate transaction; `Ok(Some(e))` means the work **refused** before writing anything (the empty transaction
    /// ends) and `Err` means a write failed (everything is rolled back, the event included).
    fn txn(
        &self,
        work: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<Option<AccountRefusal>>,
    ) -> Result<(), AccountRefusal> {
        match immediate(&self.db, work)? {
            None => Ok(()),
            Some(refusal) => Err(refusal),
        }
    }
}

impl AccountOps for SqliteAccountOps {
    #[allow(clippy::too_many_arguments)]
    fn create_account(
        &self,
        handle: &str,
        name: &str,
        key: &str,
        hash: Option<String>,
        at: i64,
        by: EventBy,
        now: u64,
    ) -> Result<Vec<AccountEvent>, AccountRefusal> {
        let written = std::cell::RefCell::new(Vec::new());
        self.txn(|conn| {
            if handle_taken(conn, key, handle)? {
                return Ok(Some(AccountRefusal::HandleTaken));
            }
            conn.execute(
                "INSERT INTO accounts (user, display_name, email, password_hash, created_at, password_changed_at, handle_key, handle_collides) \
                 VALUES (?1, ?2, NULL, ?3, ?4, ?5, ?6, 0)",
                params![handle, name, hash, at, hash.as_ref().map(|_| at), key],
            )?;
            let mut events = vec![AccountEvent::new(handle, AccountEventKind::Created, by, "", now)];
            if hash.is_some() {
                events.push(AccountEvent::new(handle, AccountEventKind::PasswordSet, by, "", now));
            }
            for event in &events {
                insert_event(conn, event)?;
            }
            *written.borrow_mut() = events;
            Ok(None)
        })?;
        Ok(written.into_inner())
    }

    #[allow(clippy::too_many_arguments)]
    fn write_password(
        &self,
        handle: &str,
        hash: &str,
        at: i64,
        kind: AccountEventKind,
        by: EventBy,
        now: u64,
        keep: Option<&str>,
        only_over: Option<&PasswordHash>,
    ) -> Result<Option<PasswordWritten>, AccountRefusal> {
        let written = std::cell::RefCell::new(None);
        self.txn(|conn| {
            let changed = match only_over {
                None => conn.execute(
                    "UPDATE accounts SET password_hash = ?2, password_changed_at = ?3 WHERE user = ?1",
                    params![handle, hash, at],
                )?,
                Some(old) => conn.execute(
                    "UPDATE accounts SET password_hash = ?2, password_changed_at = ?3 \
                     WHERE user = ?1 AND password_hash = ?4 AND disabled_at IS NULL",
                    params![handle, hash, at, old.0],
                )?,
            };
            if changed == 0 {
                return Ok(None);
            }
            let ended = match keep {
                None => conn.execute(
                    "DELETE FROM login_sessions WHERE user = ?1",
                    params![handle],
                )?,
                Some(kept) => conn.execute(
                    "DELETE FROM login_sessions WHERE user = ?1 AND id_hash <> ?2",
                    params![handle, kept],
                )?,
            };
            let event = AccountEvent::typed(
                handle,
                kind,
                by,
                &EventDetail::SignInsEnded(sql_count_u32(ended)?),
                now,
            );
            insert_event(conn, &event)?;
            *written.borrow_mut() = Some(PasswordWritten { ended, event });
            Ok(None)
        })?;
        Ok(written.into_inner())
    }

    fn end_session(
        &self,
        handle: &str,
        session_handle: &str,
        keep: &str,
        by: EventBy,
        now: u64,
    ) -> Result<Option<AccountEvent>, AccountRefusal> {
        let written = std::cell::RefCell::new(None);
        self.txn(|conn| {
            let ended = conn.execute(
                "DELETE FROM login_sessions WHERE user = ?1 AND handle = ?2 AND id_hash <> ?3",
                params![handle, session_handle, keep],
            )?;
            if ended == 0 {
                return Ok(None);
            }
            let event = AccountEvent::typed(
                handle,
                AccountEventKind::SessionEnded,
                by,
                &EventDetail::SignInsEnded(1),
                now,
            );
            insert_event(conn, &event)?;
            *written.borrow_mut() = Some(event);
            Ok(None)
        })?;
        Ok(written.into_inner())
    }

    fn end_other_sessions(
        &self,
        handle: &str,
        keep: &str,
        by: EventBy,
        now: u64,
    ) -> Result<OthersEnded, AccountRefusal> {
        let written = std::cell::RefCell::new(OthersEnded {
            count: 0,
            event: None,
        });
        self.txn(|conn| {
            let ended = conn.execute(
                "DELETE FROM login_sessions WHERE user = ?1 AND id_hash <> ?2",
                params![handle, keep],
            )?;
            if ended == 0 {
                return Ok(None);
            }
            let event = AccountEvent::typed(
                handle,
                AccountEventKind::SessionEnded,
                by,
                &EventDetail::SignInsEnded(sql_count_u32(ended)?),
                now,
            );
            insert_event(conn, &event)?;
            *written.borrow_mut() = OthersEnded {
                count: ended,
                event: Some(event),
            };
            Ok(None)
        })?;
        Ok(written.into_inner())
    }

    fn link_oidc(
        &self,
        handle: &str,
        issuer: &str,
        subject: &str,
        by: EventBy,
        now: u64,
    ) -> Result<Option<AccountEvent>, AccountRefusal> {
        let made = std::cell::RefCell::new(None);
        self.txn(|conn| {
            let exists: i64 = conn.query_row(
                "SELECT COUNT(*) FROM accounts WHERE user = ?1",
                params![handle],
                |r| r.get(0),
            )?;
            if exists == 0 {
                return Ok(Some(AccountRefusal::NoSuchAccount));
            }
            let linked: Option<String> = conn
                .query_row(
                    "SELECT user FROM oidc_links WHERE issuer = ?1 AND subject = ?2",
                    params![issuer, subject],
                    |r| r.get(0),
                )
                .map(Some)
                .or_else(|e| match e {
                    rusqlite::Error::QueryReturnedNoRows => Ok(None),
                    other => Err(other),
                })?;
            match linked {
                Some(owner) if owner == handle => return Ok(None),
                Some(_) => return Ok(Some(AccountRefusal::IdentityTaken)),
                None => {}
            }
            conn.execute(
                "INSERT INTO oidc_links (issuer, subject, user) VALUES (?1, ?2, ?3)",
                params![issuer, subject, handle],
            )?;
            let event = AccountEvent::typed(
                handle,
                AccountEventKind::IdentityLinked,
                by,
                &EventDetail::Host(issuer_host(issuer)),
                now,
            );
            insert_event(conn, &event)?;
            *made.borrow_mut() = Some(event);
            Ok(None)
        })?;
        Ok(made.into_inner())
    }

    fn unlink_oidc(
        &self,
        handle: &str,
        issuer: &str,
        subject: &str,
        by: EventBy,
        now: u64,
    ) -> Result<AccountEvent, AccountRefusal> {
        let written = std::cell::RefCell::new(None);
        self.txn(|conn| {
            let removed = conn.execute(
                "DELETE FROM oidc_links WHERE issuer = ?1 AND subject = ?2 AND user = ?3",
                params![issuer, subject, handle],
            )?;
            if removed == 0 {
                return Ok(Some(AccountRefusal::NotLinked));
            }
            let event = AccountEvent::typed(
                handle,
                AccountEventKind::IdentityUnlinked,
                by,
                &EventDetail::Host(issuer_host(issuer)),
                now,
            );
            insert_event(conn, &event)?;
            *written.borrow_mut() = Some(event);
            Ok(None)
        })?;
        written
            .into_inner()
            .ok_or_else(|| AccountRefusal::Backend("no result".to_owned()))
    }

    fn disable(
        &self,
        handle: &str,
        reason: String,
        at: i64,
        by: EventBy,
        now: u64,
    ) -> Result<Option<AccountEvent>, AccountRefusal> {
        let done = std::cell::RefCell::new(None);
        self.txn(|conn| {
            let exists: i64 = conn.query_row(
                "SELECT COUNT(*) FROM accounts WHERE user = ?1",
                params![handle],
                |r| r.get(0),
            )?;
            if exists == 0 {
                return Ok(Some(AccountRefusal::NoSuchAccount));
            }
            let changed = conn.execute(
                "UPDATE accounts SET disabled_at = ?2, disabled_reason = ?3 WHERE user = ?1 AND disabled_at IS NULL",
                params![handle, at, reason],
            )?;
            if changed == 0 {
                return Ok(None);
            }
            conn.execute("DELETE FROM login_sessions WHERE user = ?1", params![handle])?;
            let event = AccountEvent::typed(
                handle,
                AccountEventKind::Disabled,
                by,
                &EventDetail::Reason(reason.clone()),
                now,
            );
            insert_event(conn, &event)?;
            *done.borrow_mut() = Some(event);
            Ok(None)
        })?;
        Ok(done.into_inner())
    }

    fn enable(
        &self,
        handle: &str,
        by: EventBy,
        now: u64,
    ) -> Result<Option<AccountEvent>, AccountRefusal> {
        let done = std::cell::RefCell::new(None);
        self.txn(|conn| {
            let exists: i64 = conn.query_row(
                "SELECT COUNT(*) FROM accounts WHERE user = ?1",
                params![handle],
                |r| r.get(0),
            )?;
            if exists == 0 {
                return Ok(Some(AccountRefusal::NoSuchAccount));
            }
            let changed = conn.execute(
                "UPDATE accounts SET disabled_at = NULL, disabled_reason = NULL WHERE user = ?1 AND disabled_at IS NOT NULL",
                params![handle],
            )?;
            if changed == 0 {
                return Ok(None);
            }
            // No sign-in comes back with the account, one that slipped past the disable included (IS-117).
            conn.execute("DELETE FROM login_sessions WHERE user = ?1", params![handle])?;
            let event = AccountEvent::new(handle, AccountEventKind::Enabled, by, "", now);
            insert_event(conn, &event)?;
            *done.borrow_mut() = Some(event);
            Ok(None)
        })?;
        Ok(done.into_inner())
    }

    fn grant_role(
        &self,
        handle: &str,
        owner: &str,
        name: &str,
        role: RepoRole,
        by: EventBy,
        now: u64,
    ) -> Result<Granted, AccountRefusal> {
        let granted = std::cell::RefCell::new(None);
        self.txn(|conn| {
            let Some((repo_id, _, shown_owner)) = resolve_repo(conn, owner, name)? else {
                return Ok(Some(AccountRefusal::NoSuchRepository));
            };
            let found: Option<(String, Option<i64>)> = conn
                .query_row(
                    "SELECT display_name, disabled_at FROM accounts WHERE user = ?1",
                    params![handle],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map(Some)
                .or_else(|e| match e {
                    rusqlite::Error::QueryReturnedNoRows => Ok(None),
                    other => Err(other),
                })?;
            let Some((display_name, disabled_at)) = found else {
                return Ok(Some(AccountRefusal::NoSuchAccount));
            };
            if disabled_at.is_some() {
                return Ok(Some(AccountRefusal::AccountDisabled));
            }
            let previous = conn
                .query_row(
                    "SELECT role FROM repo_grants WHERE subject_kind = 'user' AND subject = ?1 AND repo_id = ?2",
                    params![handle, repo_id],
                    |r| r.get::<_, String>(0),
                )
                .map(Some)
                .or_else(|e| match e {
                    rusqlite::Error::QueryReturnedNoRows => Ok(None),
                    other => Err(other),
                })?
                .and_then(|w| RepoRole::parse(&w));
            let mut event = None;
            if previous != Some(role) {
                conn.execute(
                    "INSERT INTO repo_grants (subject_kind, subject, repo_id, role) VALUES ('user', ?1, ?2, ?3) \
                     ON CONFLICT(subject_kind, subject, repo_id) DO UPDATE SET role = excluded.role",
                    params![handle, repo_id, role.as_str()],
                )?;
                let written = AccountEvent::typed(
                    handle,
                    AccountEventKind::RoleGranted,
                    by,
                    &EventDetail::Role {
                        repository: format!("{shown_owner}/{name}"),
                        role,
                    },
                    now,
                );
                insert_event(conn, &written)?;
                event = Some(written);
            }
            *granted.borrow_mut() = Some(Granted {
                display_name,
                previous,
                event,
            });
            Ok(None)
        })?;
        granted
            .into_inner()
            .ok_or_else(|| AccountRefusal::Backend("no result".to_owned()))
    }

    fn revoke_role(
        &self,
        handle: &str,
        owner: &str,
        name: &str,
        allow_no_admin: bool,
        by: EventBy,
        now: u64,
    ) -> Result<Revoked, AccountRefusal> {
        let revoked = std::cell::RefCell::new(None);
        self.txn(|conn| {
            let Some((repo_id, owner_kind, shown_owner)) = resolve_repo(conn, owner, name)? else {
                return Ok(Some(AccountRefusal::NoSuchRepository));
            };
            let display_name: Option<String> = conn
                .query_row(
                    "SELECT display_name FROM accounts WHERE user = ?1",
                    params![handle],
                    |r| r.get(0),
                )
                .map(Some)
                .or_else(|e| match e {
                    rusqlite::Error::QueryReturnedNoRows => Ok(None),
                    other => Err(other),
                })?;
            let Some(display_name) = display_name else {
                return Ok(Some(AccountRefusal::NoSuchAccount));
            };
            let was = conn
                .query_row(
                    "SELECT role FROM repo_grants WHERE subject_kind = 'user' AND subject = ?1 AND repo_id = ?2",
                    params![handle, repo_id],
                    |r| r.get::<_, String>(0),
                )
                .map(Some)
                .or_else(|e| match e {
                    rusqlite::Error::QueryReturnedNoRows => Ok(None),
                    other => Err(other),
                })?
                .and_then(|w| RepoRole::parse(&w));
            let Some(was) = was else {
                return Ok(Some(AccountRefusal::NoGrant));
            };
            if was == RepoRole::Admin && !allow_no_admin {
                let left = administrators(conn, &repo_id, &owner_kind, &shown_owner, Some(handle))?;
                if left.is_empty() {
                    return Ok(Some(AccountRefusal::LastAdministrator));
                }
            }
            conn.execute(
                "DELETE FROM repo_grants WHERE subject_kind = 'user' AND subject = ?1 AND repo_id = ?2",
                params![handle, repo_id],
            )?;
            let event = AccountEvent::typed(
                handle,
                AccountEventKind::RoleRevoked,
                by,
                &EventDetail::Role {
                    repository: format!("{shown_owner}/{name}"),
                    role: was,
                },
                now,
            );
            insert_event(conn, &event)?;
            *revoked.borrow_mut() = Some(Revoked {
                display_name,
                was,
                event,
            });
            Ok(None)
        })?;
        revoked
            .into_inner()
            .ok_or_else(|| AccountRefusal::Backend("no result".to_owned()))
    }

    fn create_token(
        &self,
        spec: TokenSpec<'_>,
        by: EventBy,
        now: u64,
    ) -> Result<MadeToken, AccountRefusal> {
        let handle = spec.handle;
        let made = std::cell::RefCell::new(None);
        self.txn(|conn| {
            let found: Option<(String, Option<i64>)> = conn
                .query_row(
                    "SELECT display_name, disabled_at FROM accounts WHERE user = ?1",
                    params![handle],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map(Some)
                .or_else(|e| match e {
                    rusqlite::Error::QueryReturnedNoRows => Ok(None),
                    other => Err(other),
                })?;
            let Some((display_name, disabled_at)) = found else {
                return Ok(Some(AccountRefusal::NoSuchAccount));
            };
            // The sign-in the token is made from, **checked in this transaction** (RFC 016 Amendment 1 §2.5): the row is there, is this
            // account's, has not expired at `now` and was made at or after the time the page asked for. Before the account's state is read, so
            // that an account disabled a moment ago (which ended its sign-ins in its own transaction) is answered as the sign-in that ended.
            if let Some(check) = spec.from_session {
                let alive: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM login_sessions \
                     WHERE id_hash = ?1 AND user = ?2 AND expires_at > ?3 AND created_at >= ?4",
                    params![
                        check.id_hash,
                        handle,
                        sql_i64(now)?,
                        sql_i64(check.not_before)?
                    ],
                    |r| r.get(0),
                )?;
                if alive == 0 {
                    return Ok(Some(AccountRefusal::SessionEnded));
                }
            }
            if disabled_at.is_some() {
                return Ok(Some(AccountRefusal::AccountDisabled));
            }
            let mut ids: Vec<RepoId> = Vec::new();
            let mut shown: Vec<String> = Vec::new();
            for (owner, name) in spec.repos {
                match resolve_repo(conn, owner, name)? {
                    Some((id, _, shown_owner)) => {
                        ids.push(RepoId::new(id));
                        shown.push(format!("{shown_owner}/{name}"));
                    }
                    None => {
                        return Ok(Some(AccountRefusal::RepositoryUnknown(format!(
                            "{owner}/{name}"
                        ))));
                    }
                }
            }
            let repo_scope = if ids.is_empty() {
                RepoScope::All
            } else {
                RepoScope::Only(ids)
            };
            let new = NewToken {
                hash: spec.hash.clone(),
                user: UserId::new(handle),
                name: spec.name.to_owned(),
                scope: Scope {
                    access: spec.access,
                    repos: repo_scope,
                    expires_at: Some(spec.expires_at),
                },
            };
            let id = match insert_new_token(conn, &new, now)? {
                Ok(id) => id,
                Err(TokenError::Backend(why)) => return Ok(Some(AccountRefusal::Backend(why))),
                Err(e) => return Ok(Some(AccountRefusal::Token(e))),
            };
            let event = AccountEvent::typed(
                handle,
                AccountEventKind::TokenCreated,
                by,
                &EventDetail::TokenCreated {
                    name: spec.name.to_owned(),
                    access: spec.access,
                    repositories: sql_count_u32(shown.len())?,
                    until: planeter_auth::text::ymd(spec.expires_at),
                },
                now,
            );
            insert_event(conn, &event)?;
            *made.borrow_mut() = Some(MadeToken {
                id,
                display_name,
                repos: shown,
                event,
            });
            Ok(None)
        })?;
        made.into_inner()
            .ok_or_else(|| AccountRefusal::Backend("no result".to_owned()))
    }

    fn revoke_token(
        &self,
        handle: &str,
        id: &str,
        by: EventBy,
        now: u64,
    ) -> Result<RevokedToken, AccountRefusal> {
        let name = std::cell::RefCell::new(None);
        self.txn(|conn| {
            let exists: i64 = conn.query_row(
                "SELECT COUNT(*) FROM accounts WHERE user = ?1",
                params![handle],
                |r| r.get(0),
            )?;
            if exists == 0 {
                return Ok(Some(AccountRefusal::NoSuchAccount));
            }
            let found: Option<String> = conn
                .query_row(
                    "SELECT COALESCE(name, '') FROM tokens WHERE id = ?1 AND user = ?2",
                    params![id, handle],
                    |r| r.get(0),
                )
                .map(Some)
                .or_else(|e| match e {
                    rusqlite::Error::QueryReturnedNoRows => Ok(None),
                    other => Err(other),
                })?;
            let Some(token_name) = found else {
                return Ok(Some(AccountRefusal::NoSuchToken));
            };
            conn.execute(
                "DELETE FROM tokens WHERE id = ?1 AND user = ?2",
                params![id, handle],
            )?;
            let event = AccountEvent::typed(
                handle,
                AccountEventKind::TokenRevoked,
                by,
                &EventDetail::TokenRevoked {
                    name: token_name.clone(),
                },
                now,
            );
            insert_event(conn, &event)?;
            *name.borrow_mut() = Some(RevokedToken {
                name: token_name,
                event,
            });
            Ok(None)
        })?;
        name.into_inner()
            .ok_or_else(|| AccountRefusal::Backend("no result".to_owned()))
    }

    fn sole_administrator_of(
        &self,
        handle: &str,
        limit: usize,
    ) -> Result<SoleAdministrator, AccountRefusal> {
        let mut guard = self
            .db
            .lock()
            .map_err(|e| AccountRefusal::Backend(e.to_string()))?;
        let be = |e: rusqlite::Error| AccountRefusal::Backend(e.to_string());
        // **One snapshot** (R-2): every read of this operation is one read transaction, so a writer on another handle is seen as of one moment,
        // never between two of the statements.
        let tx = guard.transaction().map_err(be)?;
        let conn = &*tx;
        let mut stmt = conn
            .prepare(
                "SELECT repo_id FROM repositories WHERE owner_kind = 'user' AND owner = ?1 AND state = 'ready' \
                 UNION SELECT g.repo_id FROM repo_grants g JOIN repositories r ON r.repo_id = g.repo_id AND r.state = 'ready' \
                       WHERE g.subject_kind = 'user' AND g.subject = ?1 AND g.role = 'admin' \
                 UNION SELECT r.repo_id FROM repositories r JOIN org_roles o ON o.org = r.owner AND r.owner_kind = 'org' \
                       WHERE o.user = ?1 AND o.role = 'admin' AND r.state = 'ready' \
                 UNION SELECT g.repo_id FROM repo_grants g JOIN teams t ON t.team = g.subject JOIN team_members m ON m.team = t.team \
                       JOIN repositories r ON r.repo_id = g.repo_id AND r.owner_kind = 'org' AND r.owner = t.org AND r.state = 'ready' \
                       WHERE g.subject_kind = 'team' AND g.role = 'admin' AND m.user = ?1",
            )
            .map_err(be)?;
        let candidates: Vec<String> = stmt
            .query_map(params![handle], |r| r.get(0))
            .map_err(be)?
            .collect::<Result<_, _>>()
            .map_err(be)?;
        drop(stmt);
        let mut sole: Vec<String> = Vec::new();
        for repo_id in candidates {
            let (kind, owner, name): (String, String, String) = conn
                .query_row(
                    "SELECT owner_kind, owner, name FROM repositories WHERE repo_id = ?1",
                    params![repo_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .map_err(be)?;
            let admins = administrators(conn, &repo_id, &kind, &owner, None).map_err(be)?;
            if admins.len() == 1 && admins.contains(handle) {
                sole.push(format!("{owner}/{name}"));
            }
        }
        sole.sort();
        let total = sole.len();
        sole.truncate(limit);
        Ok(SoleAdministrator { repos: sole, total })
    }

    fn repo_has_administrator(
        &self,
        owner: &str,
        name: &str,
    ) -> Result<Option<bool>, AccountRefusal> {
        let mut guard = self
            .db
            .lock()
            .map_err(|e| AccountRefusal::Backend(e.to_string()))?;
        let be = |e: rusqlite::Error| AccountRefusal::Backend(e.to_string());
        // **One snapshot** (R-2): every read of this operation is one read transaction, so a writer on another handle is seen as of one moment,
        // never between two of the statements.
        let tx = guard.transaction().map_err(be)?;
        let conn = &*tx;
        let Some((repo_id, kind, shown_owner)) = resolve_repo(conn, owner, name).map_err(be)?
        else {
            return Ok(None);
        };
        Ok(Some(
            !administrators(conn, &repo_id, &kind, &shown_owner, None)
                .map_err(be)?
                .is_empty(),
        ))
    }

    fn list_accounts(&self, limit: usize) -> Result<AccountList, AccountRefusal> {
        let mut guard = self
            .db
            .lock()
            .map_err(|e| AccountRefusal::Backend(e.to_string()))?;
        let be = |e: rusqlite::Error| AccountRefusal::Backend(e.to_string());
        // **One snapshot** (R-2): every read of this operation is one read transaction, so a writer on another handle is seen as of one moment,
        // never between two of the statements.
        let tx = guard.transaction().map_err(be)?;
        let conn = &*tx;
        let total = count(conn, "SELECT COUNT(*) FROM accounts", []).map_err(be)?;
        let mut stmt = conn
            .prepare(
                "SELECT user, display_name, disabled_at IS NOT NULL, password_hash IS NOT NULL, \
                        (SELECT COUNT(*) FROM oidc_links l WHERE l.user = accounts.user), created_at \
                 FROM accounts ORDER BY user LIMIT ?1",
            )
            .map_err(be)?;
        let rows = stmt
            .query_map(params![sql_limit(limit).map_err(be)?], row_of)
            .map_err(be)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(be)?;
        Ok(AccountList { rows, total })
    }

    fn collisions(&self) -> Result<Vec<(String, Vec<String>)>, AccountRefusal> {
        let mut guard = self
            .db
            .lock()
            .map_err(|e| AccountRefusal::Backend(e.to_string()))?;
        let be = |e: rusqlite::Error| AccountRefusal::Backend(e.to_string());
        // **One snapshot** (R-2): every read of this operation is one read transaction, so a writer on another handle is seen as of one moment,
        // never between two of the statements.
        let tx = guard.transaction().map_err(be)?;
        let conn = &*tx;
        let mut stmt = conn
            .prepare("SELECT handle_key, user FROM accounts WHERE handle_collides = 1 ORDER BY handle_key, user")
            .map_err(be)?;
        let rows: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(be)?
            .collect::<Result<_, _>>()
            .map_err(be)?;
        let mut groups: Vec<(String, Vec<String>)> = Vec::new();
        for (key, user) in rows {
            match groups.last_mut() {
                Some((k, v)) if *k == key => v.push(user),
                _ => groups.push((key, vec![user])),
            }
        }
        Ok(groups)
    }

    fn key_collisions(&self) -> Result<Vec<(String, Vec<String>)>, AccountRefusal> {
        let mut guard = self
            .db
            .lock()
            .map_err(|e| AccountRefusal::Backend(e.to_string()))?;
        let be = |e: rusqlite::Error| AccountRefusal::Backend(e.to_string());
        // **One snapshot** (R-2), as every read of this kind.
        let tx = guard.transaction().map_err(be)?;
        // The keys of the three tables that hold an organization or an owner, and, for each, every principal that holds it: an account is
        // `('user', handle)`, a role or a team `('org', spelling)`, an owner `(its kind, spelling)`. A key held by two principals or more is a
        // collision; the groups of accounts alone are left out (they are the accounts' own, `collisions`). **A repository owner `('user', X)` is the
        // account whose handle is exactly `X`**, not a principal of its own: such a row is left out, so a legacy pair with a repository owned by one of
        // them is not reported a second time; an owner of kind `user` with no account of that spelling is still a principal (and a collision).
        let mut stmt = tx
            .prepare(
                "WITH owners(owner_key, owner_kind, owner) AS ( \
                     SELECT owner_key, owner_kind, owner FROM repositories r \
                         WHERE NOT (r.owner_kind = 'user' AND EXISTS (SELECT 1 FROM accounts a WHERE a.user = r.owner)) \
                 ), held(key, kind, spelling, entry) AS ( \
                     SELECT org_key, 'org', org, 'org_roles.org=' || org FROM org_roles \
                     UNION SELECT org_key, 'org', org, 'teams.org=' || org FROM teams \
                     UNION SELECT owner_key, owner_kind, owner, 'repositories.owner[' || owner_kind || ']=' || owner FROM owners \
                     UNION SELECT handle_key, 'user', user, 'accounts.user=' || user FROM accounts \
                         WHERE handle_key IN (SELECT org_key FROM org_roles UNION SELECT org_key FROM teams UNION SELECT owner_key FROM owners) \
                 ) \
                 SELECT key, entry FROM held \
                 WHERE key IN (SELECT key FROM held GROUP BY key HAVING COUNT(DISTINCT kind || char(0) || spelling) > 1) \
                 ORDER BY key, entry",
            )
            .map_err(be)?;
        let rows: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(be)?
            .collect::<Result<_, _>>()
            .map_err(be)?;
        let mut groups: Vec<(String, Vec<String>)> = Vec::new();
        for (key, entry) in rows {
            match groups.last_mut() {
                Some((k, v)) if *k == key => v.push(entry),
                _ => groups.push((key, vec![entry])),
            }
        }
        Ok(groups)
    }

    fn all_handles(&self) -> Result<Vec<String>, AccountRefusal> {
        let mut guard = self
            .db
            .lock()
            .map_err(|e| AccountRefusal::Backend(e.to_string()))?;
        let be = |e: rusqlite::Error| AccountRefusal::Backend(e.to_string());
        // **One snapshot** (R-2): every read of this operation is one read transaction, so a writer on another handle is seen as of one moment,
        // never between two of the statements.
        let tx = guard.transaction().map_err(be)?;
        let conn = &*tx;
        let mut stmt = conn
            .prepare("SELECT user FROM accounts ORDER BY user")
            .map_err(be)?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(be)?;
        let mut out = Vec::new();
        for handle in rows {
            out.push(handle.map_err(be)?);
        }
        Ok(out)
    }

    fn show_account(
        &self,
        handle: &str,
        roles_limit: usize,
    ) -> Result<Option<AccountDetail>, AccountRefusal> {
        let mut guard = self
            .db
            .lock()
            .map_err(|e| AccountRefusal::Backend(e.to_string()))?;
        let be = |e: rusqlite::Error| AccountRefusal::Backend(e.to_string());
        // **One snapshot** (R-2): every read of this operation is one read transaction, so a writer on another handle is seen as of one moment,
        // never between two of the statements.
        let tx = guard.transaction().map_err(be)?;
        let conn = &*tx;
        let found = conn.query_row(
            "SELECT user, display_name, disabled_at IS NOT NULL, password_hash IS NOT NULL, \
                    (SELECT COUNT(*) FROM oidc_links l WHERE l.user = accounts.user), created_at, \
                    disabled_at, disabled_reason, password_changed_at FROM accounts WHERE user = ?1",
            params![handle],
            |r| Ok((row_of(r)?, r.get::<_, Option<i64>>(6)?, r.get::<_, Option<String>>(7)?, r.get::<_, Option<i64>>(8)?)),
        );
        let (row, disabled_at, reason, changed) = match found {
            Ok(v) => v,
            Err(rusqlite::Error::QueryReturnedNoRows) => return Ok(None),
            Err(e) => return Err(be(e)),
        };
        let secs = |v: Option<i64>| sql_opt_u64(v).map_err(be);
        let mut stmt = conn
            .prepare(
                "SELECT owner || '/' || name, 'owner' FROM repositories WHERE owner_kind = 'user' AND owner = ?1 AND state = 'ready' \
                 UNION ALL SELECT r.owner || '/' || r.name, g.role FROM repo_grants g JOIN repositories r ON r.repo_id = g.repo_id \
                       WHERE g.subject_kind = 'user' AND g.subject = ?1 AND r.state = 'ready' \
                 ORDER BY 1, 2",
            )
            .map_err(be)?;
        let all: Vec<(String, String)> = stmt
            .query_map(params![handle], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(be)?
            .collect::<Result<_, _>>()
            .map_err(be)?;
        let roles_total = all.len();
        Ok(Some(AccountDetail {
            row,
            disabled: secs(disabled_at)?.map(|at| (at, reason.unwrap_or_default())),
            password_changed_at: secs(changed)?,
            roles: all.into_iter().take(roles_limit).collect(),
            roles_total,
        }))
    }

    fn recent_events(&self, handle: &str) -> Result<Vec<AccountEvent>, AccountRefusal> {
        SqliteAccountEventStore::over(self.db.clone())
            .recent(handle, OWN_LOG_EVENTS)
            .map_err(AccountRefusal::from)
    }
}

fn count(
    conn: &rusqlite::Connection,
    sql: &str,
    p: impl rusqlite::Params,
) -> rusqlite::Result<usize> {
    conn.query_row(sql, p, |r| r.get::<_, i64>(0))
        .and_then(sql_usize)
}

/// The ready repository with this owner and name: `(repo_id, owner_kind, owner)`. A user owner is looked for first (as every other
/// resolution in the project does).
fn resolve_repo(
    conn: &rusqlite::Connection,
    owner: &str,
    name: &str,
) -> rusqlite::Result<Option<(String, String, String)>> {
    for kind in ["user", "org"] {
        let found = conn.query_row(
            "SELECT repo_id, owner_kind, owner FROM repositories WHERE owner_kind = ?1 AND owner = ?2 AND name = ?3 AND state = 'ready'",
            params![kind, owner, name],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        );
        match found {
            Ok(v) => return Ok(Some(v)),
            Err(rusqlite::Error::QueryReturnedNoRows) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(None)
}

/// The handles that can administer a repository **and are not disabled**: its user owner, the admins of its owning organization, the users
/// with an admin grant of their own and the members of a team that has one (the same sources as the project's role resolution).
/// `without_direct_grant` leaves one user's own admin grant out (what a revoke would leave).
fn administrators(
    conn: &rusqlite::Connection,
    repo_id: &str,
    owner_kind: &str,
    owner: &str,
    without_direct_grant: Option<&str>,
) -> rusqlite::Result<BTreeSet<String>> {
    fn column(
        conn: &rusqlite::Connection,
        sql: &str,
        p: &[&dyn rusqlite::ToSql],
    ) -> rusqlite::Result<Vec<String>> {
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map(p, |r| r.get::<_, String>(0))?;
        rows.collect()
    }
    let mut all: BTreeSet<String> = BTreeSet::new();
    if owner_kind == "user" {
        all.insert(owner.to_owned());
    }
    // The users' own admin grants (leaving out the one a revoke would take away: the user stays an administrator by any other source).
    let skip = without_direct_grant.unwrap_or("");
    all.extend(column(
        conn,
        "SELECT subject FROM repo_grants WHERE repo_id = ?1 AND subject_kind = 'user' AND role = 'admin' AND subject != ?2",
        &[&repo_id, &skip],
    )?);
    if owner_kind == "org" {
        all.extend(column(
            conn,
            "SELECT user FROM org_roles WHERE org = ?1 AND role = 'admin'",
            &[&owner],
        )?);
        all.extend(column(
            conn,
            "SELECT m.user FROM repo_grants g JOIN teams t ON t.team = g.subject JOIN team_members m ON m.team = t.team \
             WHERE g.repo_id = ?1 AND g.subject_kind = 'team' AND g.role = 'admin' AND t.org = ?2",
            &[&repo_id, &owner],
        )?);
    }
    // A disabled account administers nothing: it cannot act.
    let gone: BTreeSet<String> = column(
        conn,
        "SELECT user FROM accounts WHERE disabled_at IS NOT NULL",
        &[],
    )?
    .into_iter()
    .collect();
    Ok(all.difference(&gone).cloned().collect())
}

fn row_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<AccountRow> {
    Ok(AccountRow {
        handle: r.get(0)?,
        display_name: r.get(1)?,
        disabled: r.get(2)?,
        has_password: r.get(3)?,
        identities: sql_usize(r.get::<_, i64>(4)?)?,
        created_at: col_opt_u64(r, 5)?,
    })
}
