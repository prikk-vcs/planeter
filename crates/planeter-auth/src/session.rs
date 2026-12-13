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

/// Persistence of sessions (in-memory here; SQLite in the storage engine, `planeter-store-sqlite`).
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
/// hourly last-used time, the bound, the bounded purge), so a test over this store says something about the other. **One difference:
/// it holds no accounts**, so [`SessionStore::create_for`] has nothing to check a proof against and always opens the session.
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
    fn create_for(
        &self,
        proof: &SignInProof,
        now_unix: u64,
        expires_at: u64,
    ) -> Result<Option<Session>> {
        self.create(proof.user().clone(), now_unix, expires_at)
            .map(Some)
    }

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

    fn list(&self, user: &UserId, now_unix: u64) -> Result<Vec<SessionListing>> {
        let rows = self.sessions.read().map_err(poisoned)?;
        let mut mine: Vec<&Stored> = rows
            .by_hash
            .values()
            .filter(|s| &s.user == user && s.expires_at > now_unix)
            .collect();
        mine.sort_by_key(|s| std::cmp::Reverse((s.created_at, s.seq)));
        Ok(mine
            .into_iter()
            .take(SESSIONS_PER_ACCOUNT_MAX)
            .map(|s| SessionListing {
                handle: s.handle.clone(),
                created_at: s.created_at,
                expires_at: s.expires_at,
                last_used_at: s.last_used_at,
            })
            .collect())
    }

    fn delete_by_handle(&self, user: &UserId, handle: &str) -> Result<bool> {
        let mut rows = self.sessions.write().map_err(poisoned)?;
        let found = rows
            .by_hash
            .iter()
            .find(|(_, s)| &s.user == user && tokens_match(&s.handle, handle))
            .map(|(h, _)| h.clone());
        Ok(found.is_some_and(|h| rows.by_hash.remove(&h).is_some()))
    }

    fn delete_others(&self, user: &UserId, keep_id_hash: &str) -> Result<usize> {
        let mut rows = self.sessions.write().map_err(poisoned)?;
        let before = rows.by_hash.len();
        rows.by_hash
            .retain(|h, s| &s.user != user || h == keep_id_hash);
        Ok(before - rows.by_hash.len())
    }

    fn ttl_secs(&self) -> u64 {
        self.ttl.unwrap_or(SESSION_TTL_SECS)
    }
}

/// The behaviour every [`SessionStore`] has, written once and run against the in-memory store here and the SQLite store in the storage engine (`planeter-store-sqlite`).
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

    /// `list` shows the account's live sessions, newest first, with their handles and times, and nobody else's, and not an expired one.
    pub(crate) fn list_is_the_accounts_live_sessions_newest_first(s: &dyn SessionStore) {
        let alice = UserId::new("alice");
        let first = s.create(alice.clone(), 100, 10_000).unwrap();
        let second = s.create(alice.clone(), 200, 10_000).unwrap();
        let third = s.create(alice.clone(), 300, 10_000).unwrap();
        let short = s.create(alice.clone(), 150, 400).unwrap();
        let _bobs = s.create(UserId::new("bob"), 250, 10_000).unwrap();
        let handles = |now: u64| {
            s.list(&alice, now)
                .unwrap()
                .into_iter()
                .map(|l| l.handle)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            handles(350),
            vec![
                third.handle.clone(),
                second.handle.clone(),
                short.handle.clone(),
                first.handle.clone()
            ],
            "newest first, only alice's"
        );
        assert_eq!(
            handles(400),
            vec![
                third.handle.clone(),
                second.handle.clone(),
                first.handle.clone()
            ],
            "an expired one is not listed"
        );
        let one = &s.list(&alice, 400).unwrap()[2];
        assert_eq!(
            (one.created_at, one.expires_at, one.last_used_at),
            (100, 10_000, 100)
        );
        assert!(s.list(&UserId::new("nobody"), 400).unwrap().is_empty());
        // At most fifty are listed: the bound keeps it so, and the list does not show more.
        let carol = UserId::new("carol");
        for i in 0..(SESSIONS_PER_ACCOUNT_MAX as u64 + 5) {
            s.create(carol.clone(), 1_000 + i, 100_000).unwrap();
        }
        let listed = s.list(&carol, 2_000).unwrap();
        assert_eq!(listed.len(), SESSIONS_PER_ACCOUNT_MAX);
        assert!(
            listed
                .windows(2)
                .all(|w| w[0].created_at >= w[1].created_at)
        );
    }

    /// `delete_by_handle` ends the account's own session by its handle, and **another account's handle ends nothing**, answering as an
    /// unknown handle does.
    pub(crate) fn a_handle_ends_only_the_holders_own_session(s: &dyn SessionStore) {
        let alice = UserId::new("alice");
        let bob = UserId::new("bob");
        let a = s.create(alice.clone(), 100, 10_000).unwrap();
        let a2 = s.create(alice.clone(), 101, 10_000).unwrap();
        let b = s.create(bob.clone(), 102, 10_000).unwrap();
        // Alice names Bob's handle: nothing ends, and the answer is the one for a handle that does not exist.
        let foreign = s.delete_by_handle(&alice, &b.handle).unwrap();
        let unknown = s
            .delete_by_handle(&alice, "no-such-handle-0123456")
            .unwrap();
        assert!(!foreign && !unknown);
        assert_eq!(foreign, unknown, "the same answer");
        assert!(s.get(&b.id, 200).unwrap().is_some(), "bob's session lives");
        assert_eq!(s.list(&bob, 200).unwrap().len(), 1);
        // The cookie's value is not a handle, and a handle is not a cookie's value.
        assert!(!s.delete_by_handle(&alice, &a.id.0).unwrap());
        assert!(s.get(&a.id, 200).unwrap().is_some());
        // Her own handle ends her own session, and only that one.
        assert!(s.delete_by_handle(&alice, &a.handle).unwrap());
        assert!(s.get(&a.id, 200).unwrap().is_none());
        assert!(s.get(&a2.id, 200).unwrap().is_some());
        assert!(!s.delete_by_handle(&alice, &a.handle).unwrap(), "once");
        assert!(s.get(&b.id, 200).unwrap().is_some());
    }

    /// `delete_others` ends every session of the account but the one named by its hash, and no other account's.
    pub(crate) fn others_end_and_the_kept_one_and_other_accounts_stay(s: &dyn SessionStore) {
        let alice = UserId::new("alice");
        let mine: Vec<Session> = (0..4)
            .map(|i| s.create(alice.clone(), 100 + i, 10_000).unwrap())
            .collect();
        let bob = s.create(UserId::new("bob"), 110, 10_000).unwrap();
        let ended = s.delete_others(&alice, &mine[2].id.hash()).unwrap();
        assert_eq!(ended, 3);
        assert!(s.get(&mine[2].id, 200).unwrap().is_some(), "the kept one");
        for gone in [0, 1, 3] {
            assert!(s.get(&mine[gone].id, 200).unwrap().is_none(), "{gone}");
        }
        assert!(s.get(&bob.id, 200).unwrap().is_some(), "another account's");
        assert_eq!(s.list(&alice, 200).unwrap().len(), 1);
        // Naming a hash that is none of hers ends all of hers and still not Bob's.
        assert_eq!(s.delete_others(&alice, "not-a-hash").unwrap(), 1);
        assert!(s.get(&bob.id, 200).unwrap().is_some());
        assert_eq!(s.delete_others(&alice, "not-a-hash").unwrap(), 0);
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

/// One `#[test]` per behaviour of [`behaviour`], in a module of its own for the store that `$make` makes (each test its own store), so that
/// a failure names the behaviour **and** the store.
#[cfg(test)]
macro_rules! store_behaviour_tests {
    ($module:ident, $make:expr) => {
        mod $module {
            use super::*;

            #[test]
            fn round_trip_expiry_and_handle() {
                $crate::session::behaviour::round_trip_expiry_and_handle(&$make);
            }

            #[test]
            fn a_handle_and_a_stored_hash_cannot_sign_in() {
                $crate::session::behaviour::a_handle_and_a_stored_hash_cannot_sign_in(&$make);
            }

            #[test]
            fn the_51st_ends_the_oldest() {
                $crate::session::behaviour::the_51st_ends_the_oldest(&$make);
            }

            #[test]
            fn expired_sessions_do_not_count_against_the_bound() {
                $crate::session::behaviour::expired_sessions_do_not_count_against_the_bound(&$make);
            }

            #[test]
            fn last_used_is_written_at_most_once_an_hour() {
                $crate::session::behaviour::last_used_is_written_at_most_once_an_hour(&$make);
            }

            #[test]
            fn list_is_the_accounts_live_sessions_newest_first() {
                $crate::session::behaviour::list_is_the_accounts_live_sessions_newest_first(&$make);
            }

            #[test]
            fn a_handle_ends_only_the_holders_own_session() {
                $crate::session::behaviour::a_handle_ends_only_the_holders_own_session(&$make);
            }

            #[test]
            fn others_end_and_the_kept_one_and_other_accounts_stay() {
                $crate::session::behaviour::others_end_and_the_kept_one_and_other_accounts_stay(
                    &$make,
                );
            }
        }
    };
}
#[cfg(test)]
mod tests {
    use super::*;

    store_behaviour_tests!(in_memory, InMemorySessionStore::new());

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
