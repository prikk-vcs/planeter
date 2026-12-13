//! The authorization gate of `ReadService` (RFC 003 T6): a denied read answers `NotFound`, the same as for a repository that does not exist, and
//! never opens prikk. They were unit tests of `planeter-core`'s `read.rs` over the in-memory stores; those are gone (RFC 016 stage 1 step D1) and
//! `planeter-core` cannot list the storage engine, so they run here, over the SQLite stores, through the one way to open the store.

use std::sync::Arc;

use planeter_core::{CallLimits, HostingService, NullAuditSink, Principal, ReadError, ReadService};
use planeter_store::{MembershipStore, Owner, RepositoryRecord, RepositoryStore, Visibility};
use planeter_store_sqlite::Stores;

// -- the T6 authorization gate (no prikk: deny returns before opening prikk) --

fn service_with_repo(visibility: Visibility) -> (ReadService, Owner) {
    let stores = Stores::open_in_memory().unwrap();
    let store: Arc<dyn RepositoryStore> = stores.repositories.clone();
    let owner = Owner::User("alice".into());
    store
        .create(RepositoryRecord {
            repo_id: planeter_store::RepoId::new("r1"),
            owner: owner.clone(),
            name: "app".into(),
            visibility,
            created_at: 0,
            prikk_format_version: None,
            proposals: Default::default(),
            path: "/nonexistent/for/deny/tests".into(),
        })
        .unwrap();
    let hosting = Arc::new(HostingService::new("/unused", store));
    let membership: Arc<dyn MembershipStore> = stores.memberships.clone();
    let svc = ReadService::new(hosting, membership, Arc::new(NullAuditSink)).with_clock(|| 0);
    (svc, owner)
}

#[test]
fn anonymous_read_of_private_is_notfound_indistinguishable_from_missing() {
    let (svc, owner) = service_with_repo(Visibility::Private);
    // Private repo, anonymous: denied → NotFound (never opens prikk, path is bogus).
    let denied = svc.history(
        &Principal::Anonymous,
        &owner,
        "app",
        None,
        None,
        CallLimits::NONE,
    );
    assert!(matches!(denied, Err(ReadError::NotFound)));
    // A genuinely missing repo: also NotFound. The two are indistinguishable (T-7).
    let missing = svc.history(
        &Principal::Anonymous,
        &owner,
        "does-not-exist",
        None,
        None,
        CallLimits::NONE,
    );
    assert!(matches!(missing, Err(ReadError::NotFound)));
}

#[test]
fn anonymous_read_of_internal_is_denied() {
    let (svc, owner) = service_with_repo(Visibility::Internal);
    assert!(matches!(
        svc.history(
            &Principal::Anonymous,
            &owner,
            "app",
            None,
            None,
            CallLimits::NONE
        ),
        Err(ReadError::NotFound)
    ));
}
