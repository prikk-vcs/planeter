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

use std::collections::HashMap;
use std::sync::RwLock;

use argon2::password_hash::rand_core::{OsRng, RngCore as _};
use base64ct::{Base64UrlUnpadded, Encoding as _};
use planeter_store::UserId;
use subtle::ConstantTimeEq as _;

use crate::credential::touch_due;
use crate::hashing::sha256_hex;
use crate::identity::{AuthError, Result};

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

/// Persistence of sessions (in-memory now; SQLite in [`crate::sqlite`]).
pub trait SessionStore: Send + Sync {
    /// Create a session for `user` valid until `expires_at`.
    fn create(&self, user: UserId, now_unix: u64, expires_at: u64) -> Result<Session>;
    /// Look up a session; `None` if unknown **or expired** at `now_unix`.
    fn get(&self, id: &SessionId, now_unix: u64) -> Result<Option<Session>>;
    /// Destroy a session (logout).
    fn delete(&self, id: &SessionId) -> Result<()>;
    /// **The lifetime a new session is given, in seconds: the one value, from the one place** (RFC 014 D-13). Both sign-in paths use it for
    /// the session's expiry and for the cookie's `Max-Age`, so they cannot differ. A session that exists keeps the lifetime it was created
    /// with (its `expires_at` is stored).
    fn ttl_secs(&self) -> u64 {
        SESSION_TTL_SECS
    }
}

/// What the in-memory store keeps of a session (under the hash of its id; never the id).
#[derive(Debug, Clone)]
struct Stored {
    handle: String,
    user: UserId,
    created_at: u64,
    expires_at: u64,
    last_used_at: u64,
    /// The order of creation, to break a tie between two sessions made in the same second.
    seq: u64,
}

#[derive(Default)]
struct Rows {
    by_hash: HashMap<String, Stored>,
    next_seq: u64,
}

/// In-memory [`SessionStore`] for tests/dev: **the same behaviour as the SQLite one** (the hash of the id as the key, a handle, the
/// hourly last-used time, the bound, the bounded purge), so a test over this store says something about the other.
#[derive(Default)]
pub struct InMemorySessionStore {
    sessions: RwLock<Rows>,
    ttl: Option<u64>,
}

impl InMemorySessionStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// New sessions last `ttl_secs` seconds.
    #[must_use]
    pub fn with_ttl_secs(mut self, ttl_secs: u64) -> Self {
        self.ttl = Some(ttl_secs);
        self
    }
}

fn poisoned<T>(_: T) -> AuthError {
    AuthError::Backend("session lock poisoned".into())
}

impl SessionStore for InMemorySessionStore {
    fn create(&self, user: UserId, now_unix: u64, expires_at: u64) -> Result<Session> {
        let id = SessionId(random_token());
        let mut rows = self.sessions.write().map_err(poisoned)?;
        // The tidying: a bounded number of the rows that expired.
        let expired: Vec<String> = rows
            .by_hash
            .iter()
            .filter(|(_, s)| s.expires_at <= now_unix)
            .map(|(h, _)| h.clone())
            .take(SESSIONS_PURGE_BATCH)
            .collect();
        for h in expired {
            rows.by_hash.remove(&h);
        }
        // The bound: with this one the account would have more than the most, so the oldest live ones end.
        let mut live: Vec<(u64, u64, String)> = rows
            .by_hash
            .iter()
            .filter(|(_, s)| s.user == user && s.expires_at > now_unix)
            .map(|(h, s)| (s.created_at, s.seq, h.clone()))
            .collect();
        if live.len() >= SESSIONS_PER_ACCOUNT_MAX {
            live.sort();
            let excess = live.len() + 1 - SESSIONS_PER_ACCOUNT_MAX;
            for (_, _, h) in live.into_iter().take(excess) {
                rows.by_hash.remove(&h);
            }
        }
        let handle = random_handle();
        let seq = rows.next_seq;
        rows.next_seq += 1;
        rows.by_hash.insert(
            id.hash(),
            Stored {
                handle: handle.clone(),
                user: user.clone(),
                created_at: now_unix,
                expires_at,
                last_used_at: now_unix,
                seq,
            },
        );
        Ok(Session {
            id,
            handle,
            user,
            created_at: now_unix,
            expires_at,
            last_used_at: now_unix,
        })
    }

    fn get(&self, id: &SessionId, now_unix: u64) -> Result<Option<Session>> {
        let hash = id.hash();
        let mut rows = self.sessions.write().map_err(poisoned)?;
        let Some(s) = rows.by_hash.get_mut(&hash) else {
            return Ok(None);
        };
        if s.expires_at <= now_unix {
            return Ok(None);
        }
        if touch_due(Some(s.last_used_at), now_unix) {
            s.last_used_at = now_unix;
        }
        Ok(Some(Session {
            id: id.clone(),
            handle: s.handle.clone(),
            user: s.user.clone(),
            created_at: s.created_at,
            expires_at: s.expires_at,
            last_used_at: s.last_used_at,
        }))
    }

    fn delete(&self, id: &SessionId) -> Result<()> {
        self.sessions
            .write()
            .map_err(poisoned)?
            .by_hash
            .remove(&id.hash());
        Ok(())
    }

    fn ttl_secs(&self) -> u64 {
        self.ttl.unwrap_or(SESSION_TTL_SECS)
    }
}

/// The behaviour every [`SessionStore`] has, written once and run against the in-memory store here and the SQLite store in `sqlite.rs`.
#[cfg(test)]
pub(crate) mod behaviour {
    use super::*;

    const HOUR: u64 = 3600;

    /// A session is opaque, expires exactly at `expires_at`, is ended by `delete`, and has a handle that is not the id.
    pub(crate) fn round_trip_expiry_and_handle(s: &dyn SessionStore) {
        let a = s.create(UserId::new("alice"), 100, 1_000).unwrap();
        let b = s.create(UserId::new("alice"), 101, 1_000).unwrap();
        assert_ne!(a.id, b.id, "every sign-in makes its own id");
        assert_ne!(a.handle, b.handle);
        assert_eq!(a.last_used_at, a.created_at, "made = used");
        // The handle is 16 random bytes in base64url (22 characters), not the id and not part of it.
        assert_eq!(a.handle.len(), 22);
        assert!(!a.id.0.contains(&a.handle) && !a.handle.contains(&a.id.0));
        assert!(!a.handle.contains(&a.id.hash()) && !a.id.hash().contains(&a.handle));
        let got = s.get(&a.id, 500).unwrap().unwrap();
        assert_eq!(
            (got.user, got.handle),
            (UserId::new("alice"), a.handle.clone())
        );
        assert_eq!(got.expires_at, 1_000);
        assert!(s.get(&a.id, 999).unwrap().is_some());
        assert!(
            s.get(&a.id, 1_000).unwrap().is_none(),
            "expired at expires_at"
        );
        assert!(s.get(&SessionId("nope".into()), 500).unwrap().is_none());
        s.delete(&a.id).unwrap();
        assert!(s.get(&a.id, 500).unwrap().is_none());
        assert!(
            s.get(&b.id, 500).unwrap().is_some(),
            "the other one is not touched"
        );
    }

    /// **A handle is not a credential**, and neither is anything a copy of the store holds: the handle, and the hash of the id, presented
    /// as the cookie's value, are no session.
    pub(crate) fn a_handle_and_a_stored_hash_cannot_sign_in(s: &dyn SessionStore) {
        let a = s.create(UserId::new("alice"), 100, 1_000_000).unwrap();
        assert!(s.get(&a.id, 200).unwrap().is_some());
        assert!(
            s.get(&SessionId(a.handle.clone()), 200).unwrap().is_none(),
            "the handle presented as the cookie"
        );
        assert!(
            s.get(&SessionId(a.id.hash()), 200).unwrap().is_none(),
            "what the store keeps, presented as the cookie"
        );
    }

    /// The 51st live session of an account ends the oldest one (by `created_at`) and no other account's.
    pub(crate) fn the_51st_ends_the_oldest(s: &dyn SessionStore) {
        let alice = UserId::new("alice");
        let bob = s.create(UserId::new("bob"), 50, 1_000_000).unwrap();
        let mut mine = Vec::new();
        for i in 0..SESSIONS_PER_ACCOUNT_MAX as u64 {
            mine.push(s.create(alice.clone(), 100 + i, 1_000_000).unwrap());
        }
        assert!(
            mine.iter().all(|m| s.get(&m.id, 500).unwrap().is_some()),
            "fifty are allowed"
        );
        let newest = s.create(alice.clone(), 200, 1_000_000).unwrap();
        assert!(
            s.get(&mine[0].id, 500).unwrap().is_none(),
            "the oldest ended"
        );
        assert!(
            mine[1..]
                .iter()
                .all(|m| s.get(&m.id, 500).unwrap().is_some()),
            "the others did not"
        );
        assert!(s.get(&newest.id, 500).unwrap().is_some());
        assert!(
            s.get(&bob.id, 500).unwrap().is_some(),
            "another account's session is not touched"
        );
        // Exactly fifty live ones remain: the 49 younger of the first fifty, and the new one.
        let live = mine
            .iter()
            .chain([&newest])
            .filter(|m| s.get(&m.id, 500).unwrap().is_some())
            .count();
        assert_eq!(live, SESSIONS_PER_ACCOUNT_MAX);
    }

    /// An expired session does not count against the bound.
    pub(crate) fn expired_sessions_do_not_count_against_the_bound(s: &dyn SessionStore) {
        let alice = UserId::new("alice");
        let mut old = Vec::new();
        for i in 0..SESSIONS_PER_ACCOUNT_MAX as u64 {
            old.push(s.create(alice.clone(), 100 + i, 300).unwrap());
        }
        // Long after all of them expired, a new sign-in ends nothing live (there is nothing live), and a live one made earlier survives.
        let live = s.create(alice.clone(), 1_000, 1_000_000).unwrap();
        let next = s.create(alice.clone(), 1_001, 1_000_000).unwrap();
        assert!(s.get(&live.id, 1_002).unwrap().is_some());
        assert!(s.get(&next.id, 1_002).unwrap().is_some());
        assert!(old.iter().all(|o| s.get(&o.id, 1_002).unwrap().is_none()));
    }

    /// `last_used_at` is written at most once an hour: not at a read inside the hour, at the first read after it.
    pub(crate) fn last_used_is_written_at_most_once_an_hour(s: &dyn SessionStore) {
        let a = s.create(UserId::new("alice"), 10_000, 1_000_000).unwrap();
        let used = |now: u64| s.get(&a.id, now).unwrap().unwrap().last_used_at;
        assert_eq!(used(10_000 + 1), 10_000);
        assert_eq!(used(10_000 + HOUR - 1), 10_000, "inside the hour: no write");
        assert_eq!(used(10_000 + HOUR), 10_000 + HOUR, "after it: written");
        assert_eq!(used(10_000 + HOUR + 5), 10_000 + HOUR, "and again not");
        assert_eq!(used(10_000 + 2 * HOUR + 7), 10_000 + 2 * HOUR + 7);
        assert_eq!(a.created_at, 10_000, "the creation time does not move");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_in_memory_store_has_the_behaviour_of_every_store() {
        behaviour::round_trip_expiry_and_handle(&InMemorySessionStore::new());
        behaviour::a_handle_and_a_stored_hash_cannot_sign_in(&InMemorySessionStore::new());
        behaviour::the_51st_ends_the_oldest(&InMemorySessionStore::new());
        behaviour::expired_sessions_do_not_count_against_the_bound(&InMemorySessionStore::new());
        behaviour::last_used_is_written_at_most_once_an_hour(&InMemorySessionStore::new());
    }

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
    fn sessions_are_opaque_expire_and_delete() {
        let s = InMemorySessionStore::new();
        let sess = s
            .create(UserId::new("alice"), 100, 100 + SESSION_TTL_SECS)
            .unwrap();
        assert!(!sess.id.0.contains("alice"));
        assert!(sess.id.0.len() >= 40);
        assert_eq!(
            s.get(&sess.id, 200).unwrap().unwrap().user,
            UserId::new("alice")
        );
        assert!(s.get(&sess.id, 100 + SESSION_TTL_SECS).unwrap().is_none());
        s.delete(&sess.id).unwrap();
        assert!(s.get(&sess.id, 200).unwrap().is_none());
        assert!(s.get(&SessionId("nope".into()), 200).unwrap().is_none());
    }

    #[test]
    fn the_default_lifetime_is_seven_days_in_hours_and_in_seconds() {
        // Fails if one of the two numbers is changed without the other (and without the owner's say).
        assert_eq!(SESSION_HOURS_DEFAULT, 168);
        assert_eq!(SESSION_TTL_SECS, 7 * 24 * 3600);
        assert_eq!(SESSION_TTL_SECS, SESSION_HOURS_DEFAULT * 3600);
        assert_eq!(InMemorySessionStore::new().ttl_secs(), 7 * 24 * 3600);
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
