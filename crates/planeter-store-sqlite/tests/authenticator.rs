//! The unit tests of `Authenticator` (they were in `planeter-auth/src/authenticator.rs`, over in-memory stores; the in-memory stores are gone,
//! RFC 016 stage 1 step D1). They need an account store and a credential store, which `planeter-auth` does not have, so they run here, against the
//! SQLite stores, through the one way to open the store. The tests are the same; only the fixture changed.

use std::sync::Arc;

use planeter_auth::{
    Account, AuthError, Authenticator, DeployKeyRecord, InsecureStubHasher, PasswordHasher,
    SshKeyRecord, TokenHasher, TokenRecord,
};
use planeter_core::{Principal, RepoScope, Scope, ScopeAccess};
use planeter_store::{RepoId, UserId};
use planeter_store_sqlite::Stores;

fn fixture() -> (
    Authenticator,
    planeter_store_sqlite::SqliteAccountStore,
    Stores,
) {
    let stores = Stores::open_in_memory().unwrap();
    let hasher = Arc::new(InsecureStubHasher);
    let auth = Authenticator::new(
        stores.accounts.clone(),
        stores.credentials.clone(),
        hasher.clone(),
        hasher.clone(),
    )
    .with_clock(|| 1000);
    (auth, stores.account_setup(), stores)
}

#[test]
fn the_display_name_is_the_account_s_trimmed_name_or_nothing() {
    let (auth, accounts, _) = fixture();
    for (id, name) in [("a", "Alice  "), ("b", ""), ("c", " \t ")] {
        accounts
            .upsert(Account {
                created_at: None,
                disabled: None,
                password_changed_at: None,
                user: UserId::new(id),
                display_name: name.into(),
                email: None,
                password: None,
            })
            .unwrap();
    }
    assert_eq!(
        auth.display_name(&UserId::new("a")).as_deref(),
        Some("Alice")
    );
    assert_eq!(auth.display_name(&UserId::new("b")), None, "an empty name");
    assert_eq!(auth.display_name(&UserId::new("c")), None, "a blank name");
    assert_eq!(
        auth.display_name(&UserId::new("ghost")),
        None,
        "no such account"
    );
}

#[test]
fn password_sign_in_yields_a_user_principal() {
    let (auth, accounts, _) = fixture();
    let hasher = InsecureStubHasher;
    accounts
        .upsert(Account {
            created_at: None,
            disabled: None,
            password_changed_at: None,
            user: UserId::new("alice"),
            display_name: "Alice".into(),
            email: None,
            password: Some(PasswordHasher::hash(&hasher, "s3cret")),
        })
        .unwrap();

    assert_eq!(
        auth.authenticate_password("alice", "s3cret").unwrap(),
        Principal::User(UserId::new("alice"))
    );
    // Wrong password and unknown user both fail identically.
    assert_eq!(
        auth.authenticate_password("alice", "nope"),
        Err(AuthError::BadCredentials)
    );
    assert_eq!(
        auth.authenticate_password("ghost", "whatever"),
        Err(AuthError::BadCredentials)
    );
}

#[test]
fn token_yields_machine_principal_and_expiry_is_enforced() {
    let (auth, _, stores) = fixture();
    let creds = stores.credential_setup();
    let hasher = InsecureStubHasher;
    // A live token.
    creds
        .add_token(TokenRecord {
            id: String::new(),
            name: String::new(),
            created_at: None,
            last_used_at: None,
            hash: TokenHasher::hash(&hasher, "tok-live"),
            user: UserId::new("bob"),
            scope: Scope {
                access: ScopeAccess::Write,
                repos: RepoScope::All,
                expires_at: Some(2000),
            },
        })
        .unwrap();
    match auth.authenticate_token("tok-live").unwrap() {
        Principal::MachineAsUser { user, .. } => assert_eq!(user, UserId::new("bob")),
        other => panic!("expected MachineAsUser, got {other:?}"),
    }
    // An expired token (expires 500, clock 1000) is refused.
    creds
        .add_token(TokenRecord {
            id: String::new(),
            name: String::new(),
            created_at: None,
            last_used_at: None,
            hash: TokenHasher::hash(&hasher, "tok-dead"),
            user: UserId::new("bob"),
            scope: Scope {
                access: ScopeAccess::Write,
                repos: RepoScope::All,
                expires_at: Some(500),
            },
        })
        .unwrap();
    assert_eq!(
        auth.authenticate_token("tok-dead"),
        Err(AuthError::BadCredentials)
    );
    // An unknown token is refused.
    assert_eq!(
        auth.authenticate_token("tok-unknown"),
        Err(AuthError::BadCredentials)
    );
}

#[test]
fn deploy_key_is_scoped_to_one_repo() {
    let (auth, _, stores) = fixture();
    let creds = stores.credential_setup();
    creds
        .add_deploy_key(DeployKeyRecord {
            fingerprint: "SHA256:abc".into(),
            registrant: UserId::new("carol"),
            repo: RepoId::new("r1"),
            write: true,
        })
        .unwrap();
    match auth.authenticate_deploy_key("SHA256:abc").unwrap() {
        Principal::MachineAsUser { user, scope } => {
            assert_eq!(user, UserId::new("carol"));
            assert_eq!(scope.access, ScopeAccess::Write);
            assert_eq!(scope.repos, RepoScope::Only(vec![RepoId::new("r1")]));
        }
        other => panic!("expected MachineAsUser, got {other:?}"),
    }
}

#[test]
fn ssh_key_maps_to_its_user() {
    let (auth, _, stores) = fixture();
    let creds = stores.credential_setup();
    creds
        .add_ssh_key(SshKeyRecord {
            fingerprint: "SHA256:def".into(),
            user: UserId::new("dave"),
            scope: Scope {
                access: ScopeAccess::Full,
                repos: RepoScope::All,
                expires_at: None,
            },
        })
        .unwrap();
    match auth.authenticate_ssh_key("SHA256:def").unwrap() {
        Principal::MachineAsUser { user, .. } => assert_eq!(user, UserId::new("dave")),
        other => panic!("expected MachineAsUser, got {other:?}"),
    }
    assert_eq!(
        auth.authenticate_ssh_key("SHA256:unknown"),
        Err(AuthError::BadCredentials)
    );
}
