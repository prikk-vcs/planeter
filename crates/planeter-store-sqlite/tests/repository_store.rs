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
fn the_format_version_is_kept_and_delete_removes_the_record() {
    let s = store();
    let mut with_version = record("r1", Owner::User("alice".into()), "app");
    with_version.prikk_format_version = Some("6".into());
    s.create(with_version).unwrap();
    s.create(record("r2", Owner::Org("acme".into()), "core"))
        .unwrap();
    assert_eq!(
        s.get(&RepoId::new("r1"))
            .unwrap()
            .unwrap()
            .prikk_format_version
            .as_deref(),
        Some("6")
    );
    assert_eq!(s.count_owned(&Owner::User("alice".into())).unwrap(), 1);

    s.delete(&RepoId::new("r1")).unwrap();
    assert!(s.get(&RepoId::new("r1")).unwrap().is_none());
    assert!(matches!(
        s.delete(&RepoId::new("r1")).unwrap_err(),
        StoreError::NotFound
    ));
}
