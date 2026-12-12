#![forbid(unsafe_code)]
//! `planeter-auth` — planeter core (identity) layer. See RFC 001/002.
//!
//! Authentication: turns a presented credential (password, OIDC token, access token, SSH/deploy key)
//! into a [`planeter_core::Principal`], which is all `authorize()` (core) ever sees (RFC 002 D-2,
//! `STD-2`). The account model ([`identity`]), the machine-credential model ([`credential`]), the OIDC
//! seam ([`oidc`]), and the [`authenticator`] that ties them together live here.
//!
//! **Crypto is behind seams, and (as of the 2026-09-23 supply-chain review) wired:** [`hashing`]
//! ships the production **Argon2id** password hasher and the constant-time SHA-256 token hasher (plus
//! [`hashing::mint_token`]); [`sshkey`] parses OpenSSH **ed25519** public keys to fingerprints. The
//! [`hashing::InsecureStubHasher`] remains only as a fast test double. **OIDC** is implemented (2026-09-24,
//! owner-ruled): [`oidc::OidcProvider`] runs the PKCE code flow and verifies ID tokens against the
//! provider's JWKS with `jsonwebtoken`'s `aws_lc_rs` backend, fetching only through the egress guard +
//! confined `curl`; accounts are linked to `(issuer, subject)` administratively — no auto-provisioning.

pub mod accounts;
pub mod authenticator;
pub mod credential;
pub mod events;
pub mod hashing;
pub mod identity;
pub mod oidc;
pub mod password;
pub mod proof;
pub mod session;
pub mod sqlite;
pub mod sshkey;
pub mod text;
pub mod throttle;

pub use accounts::{
    AccountDetail, AccountError, AccountList, AccountRow, AccountService, DISPLAY_NAME_MAX,
    DisplayNameError, Granted, MadeToken, OWN_LOG_EVENTS, PASSWORD_FORM_USES_PER_HOUR, RepoRole,
    Revoked, SoleAdministrator, TOKEN_CREATIONS_PER_HOUR, TokenSpec, check_display_name,
};
pub use authenticator::Authenticator;
pub use credential::{
    CredentialStore, DeployKeyRecord, InMemoryCredentialStore, LEGACY_TOKEN_NAME, NewToken,
    SshKeyRecord, TOKEN_DAYS_DEFAULT, TOKEN_DAYS_MAX, TOKEN_LIFETIME_MAX_SECS, TOKEN_NAME_MAX,
    TOKEN_TOUCH_INTERVAL_SECS, TOKENS_MAX, TokenError, TokenListing, TokenRecord, check_new_token,
    touch_due,
};
pub use events::{
    AccountEvent, AccountEventKind, AccountEventStore, EVENT_DETAIL_MAX_CHARS, EventBy,
    EventDetail, InMemoryAccountEventStore, SqliteAccountEventStore, scope_code,
};
pub use hashing::{
    Argon2idHasher, InsecureStubHasher, PasswordHash, PasswordHasher, Sha256Stream,
    Sha256TokenHasher, TokenHash, TokenHasher, mint_token, sha256_hex,
};
pub use identity::{Account, AccountStore, AuthError, DisabledState, InMemoryAccountStore};
pub use oidc::{
    BeginLogin, OidcConfig, OidcError, OidcProvider, OidcVerifier, PENDING_TTL_SECS,
    UnconfiguredOidc, VerifiedIdentity,
};
pub use proof::{PasswordProof, ProviderProof, SignInProof};
pub use session::{
    InMemorySessionStore, SESSION_HOURS_DEFAULT, SESSION_HOURS_MAX, SESSION_HOURS_MIN,
    SESSION_TTL_SECS, SESSIONS_PER_ACCOUNT_MAX, SESSIONS_PURGE_BATCH, Session, SessionId,
    SessionListing, SessionStore, random_handle, random_token, session_hours_from, tokens_match,
};
pub use sqlite::{
    AccountsMigration, RewriteEvent, SqliteAccountStore, SqliteCredentialStore, SqliteSessionStore,
};
pub use sshkey::{SshKeyError, SshPublicKey};
pub use throttle::{DEFAULT_LOCK_SECS, DEFAULT_MAX_FAILURES, LoginThrottle, RateLimiter};
