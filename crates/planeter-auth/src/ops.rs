//! The account operations a storage engine implements (RFC 016, Amendment 1 §2.5 and its Correction 1).
//!
//! [`AccountService`](crate::AccountService) holds **no database**: it applies the rules that need no store (the handle rule, the display
//! name, the password rule's hash, the token rules, the time) and then calls one method of [`AccountOps`] for the act that needs the data.
//! Each method is **one whole operation**: the engine runs it in one transaction (`BEGIN IMMEDIATE`), writes its event in that same
//! transaction, and answers what the act did. A refusal is a closed [`AccountRefusal`] that changed nothing; the service maps it to the
//! same [`AccountError`] it always had.
//!
//! **What an operation takes is what the service computed before the transaction** (a hash made while no lock is held, the
//! case-folded key, the escaped reason, the time as the database stores it), and **what it returns is what the transaction did**
//! (how many sign-ins ended, the display name that was shown back, the token's id). The events are built by the engine inside the
//! transaction from what it read or did, with the same pure helpers as before ([`AccountEvent`], [`EventDetail`](crate::events::EventDetail), [`crate::text`]):
//! **no function of the service runs inside a transaction.**
//!
//! The names follow §2.5 of the RFC where an operation matches one of its catalogue; the contracts (what a retry does, what a race
//! costs) are the next handoff's.

use crate::accounts::{
    AccountDetail, AccountError, AccountList, Granted, MadeToken, RepoRole, Revoked, RevokedToken,
    SoleAdministrator, TokenSpec,
};
use crate::credential::TokenError;
use crate::events::{AccountEvent, AccountEventKind, EventBy};
use crate::hashing::PasswordHash;
use crate::identity::AuthError;

/// Why an operation was refused. Closed; **nothing was changed** (a refused act leaves no row, no event and no ended sign-in).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountRefusal {
    /// An account, an organization or the owner of a repository already has this handle (compared case-insensitively).
    HandleTaken,
    NoSuchAccount,
    /// The identity is linked to **another** account.
    IdentityTaken,
    /// The identity is not linked to this account.
    NotLinked,
    /// No (ready) repository has this owner and name.
    NoSuchRepository,
    /// The account is disabled, so it is not given a role or a token.
    AccountDisabled,
    /// The grant to remove is the last administrator's.
    LastAdministrator,
    /// The account has no role of its own on the repository to take away.
    NoGrant,
    /// A rule of a new token that only the data can decide (the bound of 200, a name already taken) refused it.
    Token(TokenError),
    /// The account has no token with this id.
    NoSuchToken,
    /// A repository a token was to be limited to does not exist (`owner/name`).
    RepositoryUnknown(String),
    /// A token was asked for **from a sign-in** ([`SessionCheck`](crate::SessionCheck)) that is no longer there, is not the account's, has
    /// ended, or was made before the time the page asked for: the sign-in the person is using has ended since the page checked it. Nothing
    /// was made, and no event was written. The page answers it as it answers a sign-in that is no longer recent.
    SessionEnded,
    /// The backend failed; everything was rolled back.
    Backend(String),
}

impl From<AuthError> for AccountRefusal {
    fn from(e: AuthError) -> Self {
        AccountRefusal::Backend(e.to_string())
    }
}

impl From<AccountRefusal> for AccountError {
    fn from(r: AccountRefusal) -> Self {
        match r {
            AccountRefusal::HandleTaken => AccountError::HandleTaken,
            AccountRefusal::NoSuchAccount => AccountError::NoSuchAccount,
            AccountRefusal::IdentityTaken => AccountError::IdentityTaken,
            AccountRefusal::NotLinked => AccountError::NotLinked,
            AccountRefusal::NoSuchRepository => AccountError::NoSuchRepository,
            AccountRefusal::AccountDisabled => AccountError::AccountDisabled,
            AccountRefusal::LastAdministrator => AccountError::LastAdministrator,
            AccountRefusal::NoGrant => AccountError::NoGrant,
            AccountRefusal::Token(e) => AccountError::Token(e),
            AccountRefusal::NoSuchToken => AccountError::NoSuchToken,
            AccountRefusal::RepositoryUnknown(s) => AccountError::RepositoryUnknown(s),
            AccountRefusal::SessionEnded => AccountError::SessionEnded,
            AccountRefusal::Backend(s) => AccountError::Backend(s),
        }
    }
}

/// What a password write did: how many sign-ins it ended, and **the event it wrote**.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasswordWritten {
    pub ended: usize,
    pub event: AccountEvent,
}

/// What ending the other sign-ins did: how many ended, and **the event it wrote** (none when none ended).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OthersEnded {
    pub count: usize,
    pub event: Option<AccountEvent>,
}

/// The account operations over the stored data. Every method that writes is one transaction with its event, **and answers the event it
/// wrote** (the value its caller prints: the operator shows the event of *its* act, never "the newest event of the account", which with a
/// server running beside is another writer's when two acts meet). An operation that changed nothing (a repeat) wrote no event and
/// answers none.
pub trait AccountOps: Send + Sync {
    /// **The key is the handle folded by ASCII case folding** (`planeter_core::creation::handle_key`, `to_ascii_lowercase`), and nothing wider: the handle
    /// rules admit ASCII only. **Every table that holds a handle stores its key, made by this one function** (the organizations', teams' and repository
    /// owners' keys since migration 2 of 0.17.0; the engine has no SQL fold left). `planeter-store-sqlite`'s `handle_fold` test shows the ASCII fold
    /// agrees with SQLite's own on every Unicode scalar value; an engine that folds more (a Unicode case fold) would let two handles one side calls
    /// the same and the other does not both exist.
    ///
    /// **The rule (RFC 016 Amendment 3, I-3 widened):** no two of the four tables (accounts, organizations' roles, teams, repository owners) hold the same
    /// key for different principals; **a principal is `(kind, spelling)`** (an account is `('user', its handle)`; a role or a team, `('org', its spelling)`;
    /// a repository's owner, `(its kind, its spelling)`). **Each writer checks the other tables' keys in its own transaction** and refuses a different
    /// principal with its own answer for a taken name (here [`AccountRefusal::HandleTaken`]); the same principal under the same spelling is not a collision.
    /// **A repository owner `('user', X)` *is* the principal of the account whose handle is exactly `X`** (the owner of a repository of kind `user` is
    /// always an account): an account with a legacy case-sibling (`Carol` beside `carol`, flagged, kept) can place a repository under its own name, and a
    /// repository owned by one of such a pair is not a second holder of the key; an owner `Bob` beside only the account `bob` is another principal.
    ///
    /// Make an account: no other account, organization or repository owner has the handle (`key`, case-folded); one row, the `created`
    /// event, and `password_set` when there is a `hash`. `at` is `now` as the database stores it. **Returns the events it wrote, in
    /// order** (`created`, then `password_set` when there is a password).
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
    ) -> Result<Vec<AccountEvent>, AccountRefusal>;

    /// The one write of a password: `Ok(None)` when no account matched (with `only_over`: the account must be active and its hash still
    /// that one) and nothing was written; otherwise every sign-in of the account ends, but `keep` (the hash of the session that asks), in
    /// the same transaction, and the answer is how many ended (the event says so as well). `kind` is the event's.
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
    ) -> Result<Option<PasswordWritten>, AccountRefusal>;

    /// End **one** sign-in of `handle`, named by its public handle, except `keep`; scoped to the account in the statement itself. `false`
    /// when none matched (no event).
    fn end_session(
        &self,
        handle: &str,
        session_handle: &str,
        keep: &str,
        by: EventBy,
        now: u64,
    ) -> Result<Option<AccountEvent>, AccountRefusal>;

    /// End every sign-in of `handle` but `keep`, with one event that says how many (none when none ended). Returns that number and the event.
    fn end_other_sessions(
        &self,
        handle: &str,
        keep: &str,
        by: EventBy,
        now: u64,
    ) -> Result<OthersEnded, AccountRefusal>;

    /// Link an identity to an account: the event when made, `None` when it already was this account's (no event); another account's is
    /// [`AccountRefusal::IdentityTaken`].
    fn link_oidc(
        &self,
        handle: &str,
        issuer: &str,
        subject: &str,
        by: EventBy,
        now: u64,
    ) -> Result<Option<AccountEvent>, AccountRefusal>;

    /// Remove the link of an identity **from this account** ([`AccountRefusal::NotLinked`] when it is not this account's); the event.
    fn unlink_oidc(
        &self,
        handle: &str,
        issuer: &str,
        subject: &str,
        by: EventBy,
        now: u64,
    ) -> Result<AccountEvent, AccountRefusal>;

    /// Disable an account (its sign-ins end in the same transaction; `reason` is already escaped, `at` is `now` as stored): the event, or
    /// `None` when it was disabled already (no event).
    fn disable(
        &self,
        handle: &str,
        reason: String,
        at: i64,
        by: EventBy,
        now: u64,
    ) -> Result<Option<AccountEvent>, AccountRefusal>;

    /// Enable a disabled account (no sign-in comes back with it): the event, or `None` when it was not disabled (no event).
    fn enable(
        &self,
        handle: &str,
        by: EventBy,
        now: u64,
    ) -> Result<Option<AccountEvent>, AccountRefusal>;

    /// Give an account exactly `role` on a repository; a grant it already has changes nothing and writes nothing.
    fn grant_role(
        &self,
        handle: &str,
        owner: &str,
        name: &str,
        role: RepoRole,
        by: EventBy,
        now: u64,
    ) -> Result<Granted, AccountRefusal>;

    /// Take away the role an account has **of its own** on a repository; the last administrator's is refused unless `allow_no_admin`.
    fn revoke_role(
        &self,
        handle: &str,
        owner: &str,
        name: &str,
        allow_no_admin: bool,
        by: EventBy,
        now: u64,
    ) -> Result<Revoked, AccountRefusal>;

    /// Make a token for an account, with its `token_created` event (`spec` holds the hash, never the secret).
    fn create_token(
        &self,
        spec: TokenSpec<'_>,
        by: EventBy,
        now: u64,
    ) -> Result<MadeToken, AccountRefusal>;

    /// Revoke the token with this public `id` **that belongs to `handle`**, with its event; returns the token's name and the event.
    fn revoke_token(
        &self,
        handle: &str,
        id: &str,
        by: EventBy,
        now: u64,
    ) -> Result<RevokedToken, AccountRefusal>;

    /// The repositories for which `handle` is the **only** administrator, `owner/name` sorted, at most `limit` of them, and the total.
    fn sole_administrator_of(
        &self,
        handle: &str,
        limit: usize,
    ) -> Result<SoleAdministrator, AccountRefusal>;

    /// Whether the repository has an administrator who can act now (`None` when there is no such repository).
    fn repo_has_administrator(
        &self,
        owner: &str,
        name: &str,
    ) -> Result<Option<bool>, AccountRefusal>;

    /// The accounts sorted by handle, at most `limit` of them, and how many there are.
    fn list_accounts(&self, limit: usize) -> Result<AccountList, AccountRefusal>;

    /// The handles that differ from another's only by case, grouped by key, sorted.
    fn collisions(&self) -> Result<Vec<(String, Vec<String>)>, AccountRefusal>;

    /// **The keys held by more than one principal across the four tables** (RFC 016 Amendment 3, I-3 widened: *no two of the four tables hold the same
    /// key for different principals; a principal is `(kind, spelling)`*), **the groups of accounts alone left out** (those are [`AccountOps::collisions`]).
    /// Grouped by key, sorted; each entry is `TABLE.COLUMN=SPELLING` (a repository's owner carries its kind in brackets: `repositories.owner[org]=ALICE`),
    /// sorted. **A state, read and never written:** one organization named by many rows, and an account that owns repositories under its own
    /// handle, are one principal and not a collision. Nothing is refused or renamed because of it (RFC 016 Amendment 3, decision 4).
    fn key_collisions(&self) -> Result<Vec<(String, Vec<String>)>, AccountRefusal>;

    /// The handles of every existing account, sorted. (`AccountService::reserved_handles` applies the reserved rule to them: the rule is
    /// the service's, not the engine's.)
    fn all_handles(&self) -> Result<Vec<String>, AccountRefusal>;

    /// One account in full, or `None`; `roles_limit` bounds the roles listed.
    fn show_account(
        &self,
        handle: &str,
        roles_limit: usize,
    ) -> Result<Option<AccountDetail>, AccountRefusal>;

    /// The newest events of the account, newest first, at most [`OWN_LOG_EVENTS`](crate::OWN_LOG_EVENTS).
    fn recent_events(&self, handle: &str) -> Result<Vec<AccountEvent>, AccountRefusal>;
}
