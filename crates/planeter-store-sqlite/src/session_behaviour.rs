//! The behaviour every `SessionStore` has, written once, here, and run against the SQLite store (`auth.rs` tests). It was written first
//! beside the in-memory store in `planeter-auth` and copied here when the SQLite store moved out of `planeter-auth` (RFC 016 step C);
//! the in-memory store is gone (RFC 016 stage 1, step D1), so this is the one copy. The conformance suite of the next handoff may take it over.

use planeter_auth::session::*;
use planeter_store::UserId;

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
        for i in 0..u64::try_from(SESSIONS_PER_ACCOUNT_MAX).unwrap() {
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
        for i in 0..u64::try_from(SESSIONS_PER_ACCOUNT_MAX).unwrap() {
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
        for i in 0..(u64::try_from(SESSIONS_PER_ACCOUNT_MAX).unwrap() + 5) {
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
macro_rules! store_behaviour_tests {
    ($module:ident, $make:expr) => {
        mod $module {
            use super::*;

            #[test]
            fn round_trip_expiry_and_handle() {
                $crate::session_behaviour::behaviour::round_trip_expiry_and_handle(&$make);
            }

            #[test]
            fn a_handle_and_a_stored_hash_cannot_sign_in() {
                $crate::session_behaviour::behaviour::a_handle_and_a_stored_hash_cannot_sign_in(&$make);
            }

            #[test]
            fn the_51st_ends_the_oldest() {
                $crate::session_behaviour::behaviour::the_51st_ends_the_oldest(&$make);
            }

            #[test]
            fn expired_sessions_do_not_count_against_the_bound() {
                $crate::session_behaviour::behaviour::expired_sessions_do_not_count_against_the_bound(&$make);
            }

            #[test]
            fn last_used_is_written_at_most_once_an_hour() {
                $crate::session_behaviour::behaviour::last_used_is_written_at_most_once_an_hour(&$make);
            }

            #[test]
            fn list_is_the_accounts_live_sessions_newest_first() {
                $crate::session_behaviour::behaviour::list_is_the_accounts_live_sessions_newest_first(&$make);
            }

            #[test]
            fn a_handle_ends_only_the_holders_own_session() {
                $crate::session_behaviour::behaviour::a_handle_ends_only_the_holders_own_session(&$make);
            }

            #[test]
            fn others_end_and_the_kept_one_and_other_accounts_stay() {
                $crate::session_behaviour::behaviour::others_end_and_the_kept_one_and_other_accounts_stay(
                    &$make,
                );
            }
        }
    };
}
pub(crate) use store_behaviour_tests;
