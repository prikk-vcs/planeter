//! The writes an account has (RFC 014 T6): create, set a password, link and unlink an identity, disable and enable. **Each is one
//! transaction** (`BEGIN IMMEDIATE`, so a second process writing the same database waits its turn for at most the 5 s busy timeout and is
//! never interleaved), **each writes its event in that same transaction**, and **each refuses with a closed error that changes nothing**:
//! a refusal leaves no row, no event and no ended session; a write that fails half way is rolled back whole, event included.
//!
//! **The service holds no database** (RFC 016, Correction 1 to Amendment 1): it applies the rules that need no store and calls the
//! operation of [`AccountOps`] that needs the data (`ops.rs`), which a storage engine implements: the transaction, its statements and its
//! event are the engine's.
//!
//! No command and no page calls these yet: the operator's commands (`planeter operator account …`) are the next handoff, and the settings
//! pages the step after. What is decided here is what they will stand on: the rules, the transaction, and what is recorded.
//!
//! **What an event never holds:** a password, a hash, a token, a subject, an address. A password is hashed *before* the transaction opens
//! (Argon2id is slow and the write lock must not be held through it); an identity event names the provider's **host** and nothing of the
//! person's identity at it.

use std::sync::Arc;

use planeter_core::creation::{HandleError, check_new_handle, handle_key};
use planeter_core::{RepoScope, Scope, ScopeAccess};
use planeter_store::UserId;

use crate::credential::{NewToken, TokenError, check_new_token};
use crate::events::{AccountEvent, AccountEventKind, EventBy};
use crate::hashing::TokenHash;
use crate::hashing::{PasswordHash, PasswordHasher};
use crate::identity::AuthError;
use crate::ops::{AccountOps, PasswordWritten};
use crate::password::NormalizedPassword;
use crate::proof::PasswordProof;
use crate::text::{escape_display, is_display_safe};

/// The longest display name, in characters.
pub const DISPLAY_NAME_MAX: usize = 100;

/// Why a display name is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayNameError {
    Empty,
    TooLong,
    /// It carries a control, bidirectional or zero-width character.
    Unsafe,
}

impl DisplayNameError {
    pub fn reason(self) -> &'static str {
        match self {
            DisplayNameError::Empty => "empty",
            DisplayNameError::TooLong => "too_long",
            DisplayNameError::Unsafe => "unsafe",
        }
    }
}

/// Why an account write was refused. Closed; **nothing was changed**.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountError {
    /// The handle does not follow the rule of a new handle (RFC 014 D-2).
    Handle(HandleError),
    /// An account, an organization or the owner of a repository already has this handle, compared case-insensitively.
    HandleTaken,
    DisplayName(DisplayNameError),
    NoSuchAccount,
    /// The identity is linked to **another** account.
    IdentityTaken,
    /// The identity is not linked to this account.
    NotLinked,
    /// No (ready) repository has this owner and name.
    NoSuchRepository,
    /// The account is disabled, so it is not given a role.
    AccountDisabled,
    /// The grant to remove is the last administrator's: the repository would have none (RFC 014 D-3).
    LastAdministrator,
    /// The account has no role of its own on the repository to take away.
    NoGrant,
    /// A rule of a new token (the name, the expiry, the bound of 200) refused it.
    Token(TokenError),
    /// The account has no token with this id.
    NoSuchToken,
    /// A repository a token was to be limited to does not exist (`owner/name`).
    RepositoryUnknown(String),
    /// A token was asked for from a sign-in that has ended (or is not the account's, or is older than the page required): nothing was made.
    SessionEnded,
    Backend(String),
}

impl AccountError {
    /// A stable word for a message key and a log.
    pub fn reason(&self) -> &'static str {
        match self {
            AccountError::Handle(_) => "handle",
            AccountError::HandleTaken => "handle_taken",
            AccountError::DisplayName(_) => "display_name",
            AccountError::NoSuchAccount => "no_such_account",
            AccountError::IdentityTaken => "identity_taken",
            AccountError::NotLinked => "not_linked",
            AccountError::NoSuchRepository => "no_such_repository",
            AccountError::AccountDisabled => "account_disabled",
            AccountError::LastAdministrator => "last_administrator",
            AccountError::NoGrant => "no_grant",
            AccountError::Token(_) => "token",
            AccountError::NoSuchToken => "no_such_token",
            AccountError::RepositoryUnknown(_) => "repository_unknown",
            AccountError::SessionEnded => "session_ended",
            AccountError::Backend(_) => "backend",
        }
    }
}

impl std::fmt::Display for AccountError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AccountError::Handle(e) => write!(f, "the handle is refused: {}", e.reason()),
            AccountError::DisplayName(e) => {
                write!(f, "the display name is refused: {}", e.reason())
            }
            other => write!(f, "the account write was refused: {}", other.reason()),
        }
    }
}

impl std::error::Error for AccountError {}

impl From<AuthError> for AccountError {
    fn from(e: AuthError) -> Self {
        AccountError::Backend(e.to_string())
    }
}

/// The display name as it is stored: trimmed, 1 to [`DISPLAY_NAME_MAX`] characters, display-safe (refused, not escaped: a name is an
/// identity, not a log line).
pub fn check_display_name(name: &str) -> Result<String, DisplayNameError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(DisplayNameError::Empty);
    }
    if trimmed.chars().count() > DISPLAY_NAME_MAX {
        return Err(DisplayNameError::TooLong);
    }
    if !is_display_safe(trimmed) {
        return Err(DisplayNameError::Unsafe);
    }
    Ok(trimmed.to_owned())
}

/// The host (and port) of an issuer URL, for an event's detail: **never** the path, a subject or a credential in the URL.
pub fn issuer_host(issuer: &str) -> String {
    let rest = issuer.split_once("://").map_or(issuer, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    escape_display(host, 100)
}

/// The account writes, over the server's shared database.
#[derive(Clone)]
pub struct AccountService {
    ops: Arc<dyn AccountOps>,
    hasher: Arc<dyn PasswordHasher>,
    reserved: Arc<dyn Fn(&str) -> bool + Send + Sync>,
    /// The tokens a person may start making in an hour (the page's form; the operator's command is not counted).
    token_creations: Arc<crate::throttle::RateLimiter>,
    /// The uses of the form that changes a password a person may start in an hour (its own count: not the tokens form's, and **not the
    /// sign-in's throttle**, see [`AccountService::allow_password_form`]).
    password_forms: Arc<crate::throttle::RateLimiter>,
}

/// How many events of their own log a person is shown: the newest 50, newest first. No paging: older ones are kept, and the operator can read them.
pub const OWN_LOG_EVENTS: usize = 50;
/// How many times a person may use the form that makes a token in an hour, a failed attempt included.
pub const TOKEN_CREATIONS_PER_HOUR: u32 = 10;
/// How many times a person may use the form that changes their password in an hour, **a refused attempt included** (a wrong current password
/// is an attempt). It is its own number, counted on its own, though it is the same ten as [`TOKEN_CREATIONS_PER_HOUR`]: two forms, two limits.
pub const PASSWORD_FORM_USES_PER_HOUR: u32 = 10;

impl AccountService {
    /// `ops` is the storage engine's account operations; `hasher` makes the stored hash of a password (Argon2id in the server); `reserved` says whether a word belongs to the server (a path
    /// it answers on), as the creation of a repository asks.
    pub fn new(
        ops: Arc<dyn AccountOps>,
        hasher: Arc<dyn PasswordHasher>,
        reserved: Arc<dyn Fn(&str) -> bool + Send + Sync>,
    ) -> Self {
        Self {
            ops,
            hasher,
            reserved,
            token_creations: Arc::new(crate::throttle::RateLimiter::new(
                TOKEN_CREATIONS_PER_HOUR,
                std::time::Duration::from_secs(3600),
            )),
            password_forms: Arc::new(crate::throttle::RateLimiter::new(
                PASSWORD_FORM_USES_PER_HOUR,
                std::time::Duration::from_secs(3600),
            )),
        }
    }

    /// Count one use of the form that makes a token for `handle` at `now`: `Err(seconds)` when the account has used it
    /// [`TOKEN_CREATIONS_PER_HOUR`] times in the last hour (the attempt is not counted then). A refused attempt changes nothing else.
    pub fn allow_token_creation(&self, handle: &str, now: u64) -> Result<(), u64> {
        self.token_creations
            .check(&handle.to_ascii_lowercase(), now)
    }

    /// Count one use of the form that changes the password of `handle` at `now`: `Err(seconds)` when the account has used it
    /// [`PASSWORD_FORM_USES_PER_HOUR`] times in the last hour (the attempt is not counted then).
    ///
    /// **This is not the sign-in's throttle** (`LoginThrottle`, which locks an account's *sign-in* after consecutive failures). The form is
    /// reached only by a person who is already signed in, and a wrong current password on it must not lock the real person out of signing in
    /// (a thief of a session could otherwise do exactly that): the ten uses an hour bound the guessing, and nothing else is fed.
    pub fn allow_password_form(&self, handle: &str, now: u64) -> Result<(), u64> {
        self.password_forms.check(&handle.to_ascii_lowercase(), now)
    }

    /// The newest events of the account, newest first, at most [`OWN_LOG_EVENTS`] (the person's own log page; the operator's `account show`
    /// reads the same store). What an event holds is data and never a secret (see `events`).
    pub fn recent_events(&self, handle: &str) -> Result<Vec<AccountEvent>, AccountError> {
        self.ops.recent_events(handle).map_err(AccountError::from)
    }

    /// Make an account (RFC 014 D-2): the handle rule, case-insensitive uniqueness across accounts, organizations and repository owners,
    /// a display name, and **no password unless one is given** (then the account signs in only through a linked identity). Writes
    /// `created`, and `password_set` when there is a password. **Returns the events it wrote**, in order.
    pub fn create_account(
        &self,
        handle: &str,
        display_name: &str,
        password: Option<&NormalizedPassword>,
        by: EventBy,
        now: u64,
    ) -> Result<Vec<AccountEvent>, AccountError> {
        check_new_handle(handle, &*self.reserved).map_err(AccountError::Handle)?;
        let name = check_display_name(display_name).map_err(AccountError::DisplayName)?;
        let key = handle_key(handle);
        let hash = password.map(|p| self.hasher.hash(p.as_str()).0);
        let at = i64::try_from(now).unwrap_or(i64::MAX);
        self.ops
            .create_account(handle, &name, &key, hash, at, by, now)
            .map_err(AccountError::from)
    }

    /// Set an account's password: **all its sessions end** (in the same transaction) and nothing else changes. `password_set` when the
    /// operator or the provider did it, `password_changed` when the holder did. It asks nothing about the password that was there: it is
    /// the operator's act. A person changes their own with [`AccountService::change_password`]. **Returns the event it wrote.**
    pub fn set_password(
        &self,
        handle: &str,
        password: &NormalizedPassword,
        by: EventBy,
        now: u64,
    ) -> Result<AccountEvent, AccountError> {
        match self.write_password(handle, password, by, now, None, None)? {
            Some(written) => Ok(written.event),
            None => Err(AccountError::NoSuchAccount),
        }
    }

    /// A person's change of **their own** password, **keeping one sign-in** (IS-117). It is made only while the account is active and its
    /// stored hash is still the one `proof` says the current password was verified against: `Ok(None)`, and nothing changed, when it is
    /// not (an operator has set another, the account is disabled or gone). With `keep` (the [`crate::SessionId::hash`] of the session
    /// that makes the change) every session of the account **but that one** ends, in the same transaction; the person is not signed out
    /// of the page they are on. The event carries how many ended (the kept one is not among them), and so does the answer.
    pub fn change_password(
        &self,
        proof: &PasswordProof,
        password: &NormalizedPassword,
        now: u64,
        keep: Option<&str>,
    ) -> Result<Option<usize>, AccountError> {
        Ok(self
            .write_password(
                proof.user().as_str(),
                password,
                EventBy::SelfService,
                now,
                keep,
                Some(proof.verified_hash()),
            )?
            .map(|written| written.ended))
    }

    /// The one write of a password. With `only_over`, the account must be active and its hash still that one. `None`: no account matched,
    /// and nothing was written.
    fn write_password(
        &self,
        handle: &str,
        password: &NormalizedPassword,
        by: EventBy,
        now: u64,
        keep: Option<&str>,
        only_over: Option<&PasswordHash>,
    ) -> Result<Option<PasswordWritten>, AccountError> {
        let hash = self.hasher.hash(password.as_str()).0;
        let at = i64::try_from(now).unwrap_or(i64::MAX);
        let kind = if by == EventBy::SelfService {
            AccountEventKind::PasswordChanged
        } else {
            AccountEventKind::PasswordSet
        };
        self.ops
            .write_password(handle, &hash, at, kind, by, now, keep, only_over)
            .map_err(AccountError::from)
    }

    /// End **one** other sign-in of `handle`, named by its public handle (`session_handle`), in one transaction with its event
    /// (`session_ended`, one). **Scoped to the account in the statement itself**: a handle of another account, of a sign-in that has ended and one
    /// that never was all match no row and answer `Ok(false)`, alike, with no event. `keep` (the [`crate::SessionId::hash`] of the sign-in
    /// that asks) is never ended here: ending one's own sign-in is signing out, which is not this.
    pub fn end_session(
        &self,
        handle: &str,
        session_handle: &str,
        keep: &str,
        by: EventBy,
        now: u64,
    ) -> Result<bool, AccountError> {
        self.ops
            .end_session(handle, session_handle, keep, by, now)
            .map(|event| event.is_some())
            .map_err(AccountError::from)
    }

    /// End every sign-in of `handle` **but the one** whose [`crate::SessionId::hash`] is `keep`, with one event that says how many (none when
    /// none ended). Returns that number.
    pub fn end_other_sessions(
        &self,
        handle: &str,
        keep: &str,
        by: EventBy,
        now: u64,
    ) -> Result<usize, AccountError> {
        self.ops
            .end_other_sessions(handle, keep, by, now)
            .map(|ended| ended.count)
            .map_err(AccountError::from)
    }

    /// Link an identity `(issuer, subject)` to an account. `Ok(Some(event))` when the link was made, `Ok(None)` when it already was this
    /// account's (nothing changes, no event). An identity linked to **another** account is refused (`IdentityTaken`): it is never moved
    /// silently. The event names the issuer's **host** only.
    pub fn link_oidc(
        &self,
        handle: &str,
        issuer: &str,
        subject: &str,
        by: EventBy,
        now: u64,
    ) -> Result<Option<AccountEvent>, AccountError> {
        self.ops
            .link_oidc(handle, issuer, subject, by, now)
            .map_err(AccountError::from)
    }

    /// Remove the link of `(issuer, subject)` **from this account** (`NotLinked` when it is not this account's); the event.
    pub fn unlink_oidc(
        &self,
        handle: &str,
        issuer: &str,
        subject: &str,
        by: EventBy,
        now: u64,
    ) -> Result<AccountEvent, AccountError> {
        self.ops
            .unlink_oidc(handle, issuer, subject, by, now)
            .map_err(AccountError::from)
    }

    /// Disable an account (RFC 014 D-6): its sessions end in this transaction and the reason is the event's detail. `Ok(false)` when it was
    /// disabled already (nothing changes, no event). The event when it was disabled now.
    pub fn disable(
        &self,
        handle: &str,
        reason: &str,
        by: EventBy,
        now: u64,
    ) -> Result<Option<AccountEvent>, AccountError> {
        let at = i64::try_from(now).unwrap_or(i64::MAX);
        let reason = escape_display(reason, 200);
        self.ops
            .disable(handle, reason, at, by, now)
            .map_err(AccountError::from)
    }

    /// Enable a disabled account. `Ok(false)` when it was not disabled (nothing changes, no event).
    pub fn enable(
        &self,
        handle: &str,
        by: EventBy,
        now: u64,
    ) -> Result<Option<AccountEvent>, AccountError> {
        self.ops.enable(handle, by, now).map_err(AccountError::from)
    }
}

// ---------------------------------------------------------------------------------------------------- roles on a repository

/// A role on a repository, as `repo_grants` keeps it (RFC 002 D-4). Ordered: each includes what the one before it allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RepoRole {
    Read,
    Write,
    Maintain,
    Admin,
}

impl RepoRole {
    pub const ALL: [RepoRole; 4] = [
        RepoRole::Read,
        RepoRole::Write,
        RepoRole::Maintain,
        RepoRole::Admin,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            RepoRole::Read => "read",
            RepoRole::Write => "write",
            RepoRole::Maintain => "maintain",
            RepoRole::Admin => "admin",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.as_str() == word)
    }
}

/// What a grant did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Granted {
    /// The display name of the account the role went to: shown back, so that a mistyped handle is seen at once.
    pub display_name: String,
    /// The role the account had of its own on the repository before (`Some(role)` equal to the one asked: nothing changed, no event).
    pub previous: Option<RepoRole>,
    /// **The event this grant wrote**; `None` when `previous` equals the role asked (nothing changed).
    pub event: Option<AccountEvent>,
}

/// What a revoke did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revoked {
    pub display_name: String,
    pub was: RepoRole,
    /// The event this revocation wrote.
    pub event: AccountEvent,
}

/// The repositories for which an account is the only administrator, bounded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoleAdministrator {
    /// `owner/name`, sorted, at most the limit asked.
    pub repos: Vec<String>,
    /// How many there are in all.
    pub total: usize,
}

/// One line of the account list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountRow {
    pub handle: String,
    pub display_name: String,
    pub disabled: bool,
    pub has_password: bool,
    pub identities: usize,
    pub created_at: Option<u64>,
}

/// The accounts sorted by handle, bounded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountList {
    pub rows: Vec<AccountRow>,
    pub total: usize,
}

/// One account in full (never a hash, a token or a subject).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountDetail {
    pub row: AccountRow,
    /// When and why it was disabled.
    pub disabled: Option<(u64, String)>,
    pub password_changed_at: Option<u64>,
    /// `(owner/name, role)`: the account's own grants and the repositories it owns (role `owner`), at most the limit asked.
    pub roles: Vec<(String, String)>,
    pub roles_total: usize,
}
impl AccountService {
    /// Give an account `role` on a repository, **exactly** that role (a higher role it had is lowered, a lower one raised): refused for a
    /// repository that does not exist, an account that does not exist and an account that is **disabled**. The event (`role_granted`,
    /// with the repository and the role) is the person's own record of it. A grant the account already has changes nothing and writes
    /// nothing (`previous` equals the role asked).
    pub fn grant_role(
        &self,
        handle: &str,
        owner: &str,
        name: &str,
        role: RepoRole,
        by: EventBy,
        now: u64,
    ) -> Result<Granted, AccountError> {
        self.ops
            .grant_role(handle, owner, name, role, by, now)
            .map_err(AccountError::from)
    }

    /// Take away the role an account has **of its own** on a repository. An administrator grant that is the **last** administrator of the
    /// repository (counting its owner, its organization's administrators and team grants, and leaving out disabled accounts) is refused
    /// unless `allow_no_admin`. A repository's owner stays its administrator whatever grants are taken away.
    pub fn revoke_role(
        &self,
        handle: &str,
        owner: &str,
        name: &str,
        allow_no_admin: bool,
        by: EventBy,
        now: u64,
    ) -> Result<Revoked, AccountError> {
        self.ops
            .revoke_role(handle, owner, name, allow_no_admin, by, now)
            .map_err(AccountError::from)
    }

    /// The repositories for which `handle` is the **only** administrator (counting the other sources of the role, and leaving out disabled
    /// accounts), `owner/name` sorted, at most `limit` of them and the total.
    pub fn sole_administrator_of(
        &self,
        handle: &str,
        limit: usize,
    ) -> Result<SoleAdministrator, AccountError> {
        self.ops
            .sole_administrator_of(handle, limit)
            .map_err(AccountError::from)
    }

    /// Whether the repository has an administrator who can act now (`None` when there is no such repository).
    pub fn repo_has_administrator(
        &self,
        owner: &str,
        name: &str,
    ) -> Result<Option<bool>, AccountError> {
        self.ops
            .repo_has_administrator(owner, name)
            .map_err(AccountError::from)
    }

    /// The accounts sorted by handle, at most `limit` of them, and how many there are.
    pub fn list_accounts(&self, limit: usize) -> Result<AccountList, AccountError> {
        self.ops.list_accounts(limit).map_err(AccountError::from)
    }

    /// The handles that differ from another's only by case, grouped by key (`handle_collides = 1`), sorted.
    pub fn collisions(&self) -> Result<Vec<(String, Vec<String>)>, AccountError> {
        self.ops.collisions().map_err(AccountError::from)
    }

    /// The keys held by more than one principal across the four tables (the groups of accounts alone are [`AccountService::collisions`]): a state, read
    /// only. See `AccountOps::key_collisions`.
    pub fn key_collisions(&self) -> Result<Vec<(String, Vec<String>)>, AccountError> {
        self.ops.key_collisions().map_err(AccountError::from)
    }

    /// The handles of existing accounts that are **words of the server** (a path it answers on: `account`, `login`, …) by the reserved rule
    /// of a new handle, sorted. They keep working and are not renamed (a rule that came after the account): `account list --check` reports
    /// them, as it reports handles that differ only by case.
    pub fn reserved_handles(&self) -> Result<Vec<String>, AccountError> {
        let all = self.ops.all_handles().map_err(AccountError::from)?;
        Ok(all
            .into_iter()
            .filter(|handle| (self.reserved)(&handle.to_ascii_lowercase()))
            .collect())
    }

    /// One account in full, or `None`. `roles_limit` bounds the roles listed.
    pub fn show_account(
        &self,
        handle: &str,
        roles_limit: usize,
    ) -> Result<Option<AccountDetail>, AccountError> {
        self.ops
            .show_account(handle, roles_limit)
            .map_err(AccountError::from)
    }
}

/// A token to make for an account (the operator's `token create`). The **secret is not here**: the caller minted it and gives only its
/// hash, so this layer never holds a token it could leak.
pub struct TokenSpec<'a> {
    pub handle: &'a str,
    pub hash: TokenHash,
    pub name: &'a str,
    pub access: ScopeAccess,
    /// The repositories the token is limited to, as `(owner, name)`; empty means every repository the account can reach.
    pub repos: &'a [(String, String)],
    /// Unix seconds.
    pub expires_at: u64,
    /// **The sign-in the token is made from**, when a person asks for it on their page; `None` for the operator's command and every caller
    /// that has no sign-in (a type, not a flag: a caller says `None` in so many words). See [`SessionCheck`].
    pub from_session: Option<SessionCheck<'a>>,
}

/// The sign-in a token is made from, **as a fact the store checks in the transaction that makes the token** (RFC 016 Amendment 1 §2.5:
/// a token is not made from a sign-in that has just ended). The **rule stays in the page** (how recent a sign-in must be: `not_before` is the
/// time the page computed from it); the store only checks that the sign-in is there **now**, in the same transaction as the insert.
///
/// When it is `Some`, the token is made only if the session row exists, **belongs to the account** (`spec.handle`), has not expired at `now`
/// and was created **at or after** `not_before`; otherwise [`AccountRefusal::SessionEnded`](crate::AccountRefusal::SessionEnded) and nothing
/// is written (no token, no event).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionCheck<'a> {
    /// What a store keeps of the session's id: [`SessionId::hash`](crate::SessionId::hash) of the cookie's value.
    pub id_hash: &'a str,
    /// The sign-in must have been made at or after this time (unix seconds).
    pub not_before: u64,
}

/// What a token creation made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MadeToken {
    /// The public identifier (not the secret).
    pub id: String,
    pub display_name: String,
    /// The repositories the token is limited to, as `owner/name` (empty: all).
    pub repos: Vec<String>,
    /// The event this creation wrote.
    pub event: AccountEvent,
}

/// What a token revocation did: the token's name, and the event it wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevokedToken {
    pub name: String,
    pub event: AccountEvent,
}
impl AccountService {
    /// Make a token for an account, **in one transaction with its `token_created` event**: the account exists and is not disabled, every
    /// named repository exists, the rules of a new token (a name of 1 to 60 safe characters; an expiry in the future and within 365 days;
    /// at most 200 unexpired tokens) hold. A refusal changes nothing. The event's detail is the token's **name, scope and expiry date
    /// only**: never the secret, its hash or its id.
    pub fn create_token_for(
        &self,
        spec: TokenSpec<'_>,
        by: EventBy,
        now: u64,
    ) -> Result<MadeToken, AccountError> {
        let handle = spec.handle;
        // The rules that need no store first (the same function the store applies).
        let probe = NewToken {
            hash: spec.hash.clone(),
            user: UserId::new(handle),
            name: spec.name.to_owned(),
            scope: Scope {
                access: spec.access,
                repos: RepoScope::All,
                expires_at: Some(spec.expires_at),
            },
        };
        check_new_token(&probe, now).map_err(AccountError::Token)?;
        self.ops
            .create_token(spec, by, now)
            .map_err(AccountError::from)
    }

    /// Revoke the token with this public `id` **that belongs to `handle`**, in one transaction with the `token_revoked` event (the token's
    /// **name** only). Another account's id is `NoSuchToken` and nothing is written. Returns the token's name and the event.
    pub fn revoke_token_of(
        &self,
        handle: &str,
        id: &str,
        by: EventBy,
        now: u64,
    ) -> Result<RevokedToken, AccountError> {
        self.ops
            .revoke_token(handle, id, by, now)
            .map_err(AccountError::from)
    }
}
