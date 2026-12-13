//! The rehash after a sign-in with older Argon2id parameters, over the SQLite account store (RFC 014 D-4). The rest of the password rule's
//! tests, which touch no database, are `planeter-auth`'s `tests/password_rule.rs`; this one needs the stored hash read back from SQLite.

use std::sync::Arc;

use planeter_auth::{
    Account, AccountStore, Argon2idHasher, Authenticator, InMemoryCredentialStore, PasswordHash,
    PasswordHasher, Sha256TokenHasher,
};
use planeter_store::UserId;
use planeter_store_sqlite::SqliteAccountStore;
use planeter_store_sqlite::SqliteDb;

/// Made by the code **before** the rule existed (`Argon2idHasher.hash("correct horse battery staple")`, 2026-11-25, parameters
/// m = 19456, t = 2, p = 1): it must verify unchanged.
const OLD_HASH_ASCII: &str = "$argon2id$v=19$m=19456,t=2,p=1$i6Uv6eljQnib9VURzmGI6g$/gfXs+BBDU/a/tzdzZ24Sr+GeIdqNqi23jER9S8U0tU";

fn authenticator_with(hash: &str, store: Arc<dyn AccountStore>) -> Authenticator {
    store
        .upsert(Account::local(
            "alice",
            "Alice",
            Some(PasswordHash(hash.to_owned())),
        ))
        .unwrap();
    Authenticator::new(
        store,
        Arc::new(InMemoryCredentialStore::new()),
        Arc::new(Argon2idHasher),
        Arc::new(Sha256TokenHasher),
    )
}

fn params_of(hash: &str) -> (u32, u32, u32) {
    let parsed = argon2::password_hash::PasswordHash::new(hash).unwrap();
    let p = argon2::Params::try_from(&parsed).unwrap();
    (p.m_cost(), p.t_cost(), p.p_cost())
}

#[test]
fn a_hash_with_older_parameters_is_replaced_after_a_correct_sign_in_and_only_then() {
    use argon2::PasswordHasher as _;
    // The parameters now: m = 19456 KiB, t = 2, p = 1 (Argon2id, version 0x13).
    assert_eq!(params_of(OLD_HASH_ASCII), (19456, 2, 1));
    assert!(!Argon2idHasher.needs_rehash(&PasswordHash(OLD_HASH_ASCII.to_owned())));
    // A deliberately weaker stored hash of the same password: m = 8 KiB, t = 1, p = 1.
    let weak = argon2::Argon2::new(
        argon2::Algorithm::Argon2id,
        argon2::Version::V0x13,
        argon2::Params::new(8, 1, 1, None).unwrap(),
    )
    .hash_password(
        b"correct horse battery staple",
        &argon2::password_hash::SaltString::generate(&mut argon2::password_hash::rand_core::OsRng),
    )
    .unwrap()
    .to_string();
    assert_eq!(params_of(&weak), (8, 1, 1));
    assert!(Argon2idHasher.needs_rehash(&PasswordHash(weak.clone())));

    let db = SqliteDb::open_in_memory().unwrap();
    let store = Arc::new(SqliteAccountStore::new(db).unwrap());
    let auth = authenticator_with(&weak, store.clone());
    let stored = |s: &SqliteAccountStore| {
        s.get(&UserId::new("alice"))
            .unwrap()
            .unwrap()
            .password
            .unwrap()
            .0
    };

    // A wrong password does not replace it.
    assert!(
        auth.authenticate_password("alice", "not the password")
            .is_err()
    );
    assert_eq!(stored(&store), weak);
    // The right password does, once, with today's parameters, and the new hash verifies.
    assert!(
        auth.authenticate_password("alice", "correct horse battery staple")
            .is_ok()
    );
    let fresh = stored(&store);
    assert_ne!(fresh, weak);
    assert_eq!(params_of(&fresh), (19456, 2, 1));
    assert!(Argon2idHasher.verify("correct horse battery staple", &PasswordHash(fresh.clone())));
    // A second sign-in finds nothing to upgrade and leaves the hash alone.
    assert!(
        auth.authenticate_password("alice", "correct horse battery staple")
            .is_ok()
    );
    assert_eq!(stored(&store), fresh);
    // A hash that is not Argon2 at all is "not outdated": it cannot be verified, so it is not replaced by guessing.
    assert!(!Argon2idHasher.needs_rehash(&PasswordHash("not a hash".into())));
}
