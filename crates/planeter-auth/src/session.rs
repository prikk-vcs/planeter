//! Browser sessions (RFC 002 T2 / WEB-05 `STD-6`): a signed-in principal is carried by an **opaque
//! random session id** in an `HttpOnly`, `SameSite=Strict` cookie; the server keeps the mapping in a
//! [`SessionStore`]. Nothing about the user is in the cookie itself. Sessions expire.
//!
//! CSRF: forms carry a **double-submit token** — a random value set in a `SameSite=Strict` cookie and
//! echoed in a hidden field; the handler refuses a POST whose field does not equal the cookie. With
//! `SameSite=Strict` this is belt-and-braces, which is the point.
//!
//! **What a store keeps (RFC 014 Amendment 2, A).** The cookie holds the id; the store keeps only `sha256_hex` of it, so a copy of the
//! database file cannot sign anyone in (a session id is 32 random bytes: it needs no salt and no slow hash, the same reasoning as for the
//! tokens in `hashing.rs`: nothing can be guessed from a fast hash of a high-entropy secret). Each session also has a **public handle**
//! (16 random bytes, never derived from the id, never a credential) by which a person's pages will name it, a **last-used time**
//! written at most once an hour, and a **bound** of [`SESSIONS_PER_ACCOUNT_MAX`] live sessions per account.

use argon2::password_hash::rand_core::{OsRng, RngCore as _};
use base64ct::{Base64UrlUnpadded, Encoding as _};
use planeter_store::UserId;
use subtle::ConstantTimeEq as _;

use crate::hashing::sha256_hex;
use crate::identity::Result;
use crate::proof::SignInProof;

/// The session lifetime in hours when `PLANETER_SESSION_HOURS` is not set: 7 days (RFC 014 D-13).
pub const SESSION_HOURS_DEFAULT: u64 = 168;
/// The shortest and the longest lifetime the operator may set, in hours.
pub const SESSION_HOURS_MIN: u64 = 1;
pub const SESSION_HOURS_MAX: u64 = 720;
/// The default session lifetime in seconds (**the value of [`SESSION_HOURS_DEFAULT`]; 7 days as it has always been**). A session store
/// reports the lifetime it was set up with ([`SessionStore::ttl_secs`]); this is what a store has until the operator sets another.
pub const SESSION_TTL_SECS: u64 = SESSION_HOURS_DEFAULT * 3600;

/// `PLANETER_SESSION_HOURS` as the number of hours: unset or empty is the default; anything but a whole number from 1 to 720 is **refused,
/// never clamped** (the sentence names the value it got).
pub fn session_hours_from(value: Option<&str>) -> std::result::Result<u64, String> {
    match value.map(str::trim) {
        None | Some("") => Ok(SESSION_HOURS_DEFAULT),
        Some(v) => v
            .parse::<u64>()
            .ok()
            .filter(|h| (SESSION_HOURS_MIN..=SESSION_HOURS_MAX).contains(h))
            .ok_or_else(|| v.to_owned()),
    }
}

/// **At most this many live sessions per account**: creating one more ends the oldest (by `created_at`) in the same transaction. One person
/// signing in from a few browsers and phones has a handful; a script that signs in over and over, or a stolen password used in a loop,
/// must not fill the table or hide the person's own sessions in a list of thousands. A constant, not a setting: nobody should have to tune
/// it, and the page that lists sessions shows at most this many.
pub const SESSIONS_PER_ACCOUNT_MAX: usize = 50;
/// **At most this many expired rows are removed** each time a session is created (no background task, no timer: a sign-in pays for the
/// tidying, a little each time, so no sign-in waits for a long one).
pub const SESSIONS_PURGE_BATCH: usize = 100;

/// An opaque session id (32 OS-random bytes, base64url): **the cookie's value**. It is never stored.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionId(pub String);

impl SessionId {
    /// What a store keeps of this id: `sha256_hex` of its text (64 lowercase hexadecimal characters).
    #[must_use]
    pub fn hash(&self) -> String {
        sha256_hex(self.0.as_bytes())
    }
}

/// A session's **public handle**: 16 OS-random bytes, base64url. It names the session to its holder (a list of sign-ins, "end this one")
/// and is **not** the id and not derived from it: it cannot be presented to sign in.
pub fn random_handle() -> String {
    let mut bytes = [0u8; 16];
    OsRng.fill_bytes(&mut bytes);
    Base64UrlUnpadded::encode_string(&bytes)
}

/// Mint a random opaque token (used for session ids and CSRF tokens).
pub fn random_token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    Base64UrlUnpadded::encode_string(&bytes)
}

/// Constant-time equality for CSRF double-submit comparison.
pub fn tokens_match(a: &str, b: &str) -> bool {
    a.len() == b.len() && bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}

/// A live session, as `create` and `get` return it (`id` is the value the caller presented, or the one just made: a store does not keep it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub id: SessionId,
    /// The public handle (see [`random_handle`]).
    pub handle: String,
    pub user: UserId,
    pub created_at: u64,
    pub expires_at: u64,
    /// The last time a request used it, **to the hour**: written at most once an hour (equal to `created_at` when made).
    pub last_used_at: u64,
}

/// One live session as a list shows it: **no id, only the handle** (a store has no id to give).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionListing {
    pub handle: String,
    pub created_at: u64,
    pub expires_at: u64,
    pub last_used_at: u64,
}

/// Persistence of sessions (SQLite, in the storage engine `planeter-store-sqlite`).
pub trait SessionStore: Send + Sync {
    /// Create a session for `user` valid until `expires_at`, **without asking anything about the account. For tests only**: the server
    /// signs a person in with [`Authenticator::sign_in_password`](crate::Authenticator::sign_in_password) and
    /// [`Authenticator::sign_in_provider`](crate::Authenticator::sign_in_provider), which use [`SessionStore::create_for`].
    fn create(&self, user: UserId, now_unix: u64, expires_at: u64) -> Result<Session>;
    /// Open a session for a verified sign-in **only if the account is still what was verified** (IS-117): `None` if it is now disabled
    /// or gone, or, for a password proof, its stored hash is no longer the one the password was verified against. A store that holds the
    /// accounts makes the check and the new session one step.
    fn create_for(
        &self,
        proof: &SignInProof,
        now_unix: u64,
        expires_at: u64,
    ) -> Result<Option<Session>>;
    /// Look up a session; `None` if unknown **or expired** at `now_unix`.
    fn get(&self, id: &SessionId, now_unix: u64) -> Result<Option<Session>>;
    /// Destroy a session (logout).
    fn delete(&self, id: &SessionId) -> Result<()>;
    /// The live sessions of `user` at `now`, **newest first** (by `created_at`), at most [`SESSIONS_PER_ACCOUNT_MAX`].
    fn list(&self, user: &UserId, now_unix: u64) -> Result<Vec<SessionListing>>;
    /// End the session of `user` named by `handle`. **Scoped to the user**: another account's handle ends nothing, and the answer is the
    /// same as for a handle that does not exist (`Ok(false)`); `Ok(true)` only when a session of `user` was ended.
    fn delete_by_handle(&self, user: &UserId, handle: &str) -> Result<bool>;
    /// End every session of `user` except the one whose [`SessionId::hash`] is `keep_id_hash`; returns how many ended.
    fn delete_others(&self, user: &UserId, keep_id_hash: &str) -> Result<usize>;
    /// **The lifetime a new session is given, in seconds: the one value, from the one place** (RFC 014 D-13). Both sign-in paths use it for
    /// the session's expiry and for the cookie's `Max-Age`, so they cannot differ. A session that exists keeps the lifetime it was created
    /// with (its `expires_at` is stored).
    fn ttl_secs(&self) -> u64 {
        SESSION_TTL_SECS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hash_is_sha256_hex_of_the_id_and_the_handle_is_random() {
        let id = SessionId("abc".into());
        // sha256("abc"), the well-known test vector.
        assert_eq!(
            id.hash(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_ne!(random_handle(), random_handle());
        assert_eq!(random_handle().len(), 22);
    }

    #[test]
    fn the_default_lifetime_is_seven_days_in_hours_and_in_seconds() {
        // Fails if one of the two numbers is changed without the other (and without the owner's say).
        assert_eq!(SESSION_HOURS_DEFAULT, 168);
        assert_eq!(SESSION_TTL_SECS, 7 * 24 * 3600);
        assert_eq!(SESSION_TTL_SECS, SESSION_HOURS_DEFAULT * 3600);
    }

    #[test]
    fn session_hours_accept_one_to_720_and_refuse_everything_else() {
        assert_eq!(session_hours_from(None), Ok(168));
        assert_eq!(session_hours_from(Some("")), Ok(168));
        assert_eq!(session_hours_from(Some(" 24 ")), Ok(24));
        assert_eq!(session_hours_from(Some("1")), Ok(1));
        assert_eq!(session_hours_from(Some("720")), Ok(720));
        for bad in [
            "0",
            "721",
            "-5",
            "1.5",
            "a day",
            "24h",
            "99999999999999999999",
        ] {
            assert_eq!(session_hours_from(Some(bad)), Err(bad.to_owned()), "{bad}");
        }
    }

    #[test]
    fn csrf_tokens_compare_in_constant_time_and_differ() {
        let a = random_token();
        let b = random_token();
        assert_ne!(a, b);
        assert!(tokens_match(&a, &a));
        assert!(!tokens_match(&a, &b));
        assert!(!tokens_match(&a, &a[..10]));
    }
}
