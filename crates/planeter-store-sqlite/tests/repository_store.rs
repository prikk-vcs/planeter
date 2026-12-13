//! The repository store: create, get and resolve; the one `owner/name`; rename and transfer keep the id and the path; a rename into a taken
//! name conflicts; the format version, the listing and the delete. They were unit tests of `planeter-store`'s `memory.rs`, over the in-memory
//! repository store; that store is gone (RFC 016 stage 1 step D1) and they run here over the SQLite one, which had no test of these.

use std::path::PathBuf;

use planeter_store::{Owner, RepoId, RepositoryRecord, RepositoryStore, StoreError, Visibility};
use planeter_store_sqlite::{SqliteDb, SqliteRepositoryStore};

fn store() -> SqliteRepositoryStore {
    SqliteRepositoryStore::new(SqliteDb::open_in_memory().unwrap())
}

fn record(id: &str, owner: Owner, name: &str) -> RepositoryRecord {
    RepositoryRecord {
        repo_id: RepoId::new(id),
        owner,
        name: name.to_owned(),
        visibility: Visibility::Private,
        created_at: 0,
        prikk_format_version: None,
        proposals: Default::default(),
        path: PathBuf::from(format!("/repos/{id}/.prikk")),
    }
}

#[test]
fn create_get_resolve() {
    let s = store();
    s.create(record("r1", Owner::User("alice".into()), "app"))
        .unwrap();
    let got = s.get(&RepoId::new("r1")).unwrap().unwrap();
    assert_eq!(got.name, "app");
    let id = s
        .resolve(&Owner::User("alice".into()), "app")
        .unwrap()
        .unwrap();
    assert_eq!(id, RepoId::new("r1"));
    assert!(s.get(&RepoId::new("nope")).unwrap().is_none());
}

#[test]
fn duplicate_owner_name_conflicts() {
    let s = store();
    s.create(record("r1", Owner::User("alice".into()), "app"))
        .unwrap();
    let err = s
        .create(record("r2", Owner::User("alice".into()), "app"))
        .unwrap_err();
    assert!(matches!(err, StoreError::Conflict(_)));
}

#[test]
fn rename_and_transfer_keep_repo_id_and_path() {
    let s = store();
    s.create(record("r1", Owner::User("alice".into()), "app"))
        .unwrap();
    let before = s.get(&RepoId::new("r1")).unwrap().unwrap();

    // rename + transfer to an org
    s.rename(&RepoId::new("r1"), Owner::Org("acme".into()), "core".into())
        .unwrap();
    let after = s.get(&RepoId::new("r1")).unwrap().unwrap();

    assert_eq!(after.repo_id, before.repo_id); // id unchanged
    assert_eq!(after.path, before.path); // no bytes move
    assert_eq!(after.owner, Owner::Org("acme".into()));
    assert_eq!(after.name, "core");

    // old owner/name no longer resolves; the new one does
    assert!(
        s.resolve(&Owner::User("alice".into()), "app")
            .unwrap()
            .is_none()
    );
    assert_eq!(
        s.resolve(&Owner::Org("acme".into()), "core").unwrap(),
        Some(RepoId::new("r1"))
    );
}

#[test]
fn rename_into_a_taken_name_conflicts() {
    let s = store();
    s.create(record("r1", Owner::User("alice".into()), "app"))
        .unwrap();
    s.create(record("r2", Owner::User("alice".into()), "lib"))
        .unwrap();
    let err = s
        .rename(
            &RepoId::new("r2"),
            Owner::User("alice".into()),
            "app".into(),
        )
        .unwrap_err();
    assert!(matches!(err, StoreError::Conflict(_)));
}

#[test]
fn set_format_version_delete_and_list() {
    let s = store();
    s.create(record("r1", Owner::User("alice".into()), "app"))
        .unwrap();
    s.create(record("r2", Owner::Org("acme".into()), "core"))
        .unwrap();

    s.set_prikk_format_version(&RepoId::new("r1"), "6".into())
        .unwrap();
    assert_eq!(
        s.get(&RepoId::new("r1"))
            .unwrap()
            .unwrap()
            .prikk_format_version
            .as_deref(),
        Some("6")
    );

    let alice = s.list_by_owner(&Owner::User("alice".into())).unwrap();
    assert_eq!(alice.len(), 1);

    s.delete(&RepoId::new("r1")).unwrap();
    assert!(s.get(&RepoId::new("r1")).unwrap().is_none());
    assert!(matches!(
        s.delete(&RepoId::new("r1")).unwrap_err(),
        StoreError::NotFound
    ));
}
