//! The delivery store's contract, run against the in-memory store and the SQLite store (moved whole from the unit tests of
//! `planeter-store`'s `delivery.rs`, where they ran in the same crate as both stores; the in-memory half now runs from here until the
//! conformance suite of the next handoff).

use planeter_store::{
    DeliveryRecord, DeliveryState, DeliveryStore, DeliveryUpdate, InMemoryDeliveryStore, RepoId,
    StageLimits, StartRefusal, TransitionError, transition,
};
use planeter_store_sqlite::{SqliteDb, SqliteDeliveryStore};

fn limits() -> StageLimits {
    StageLimits {
        per_principal: 2,
        total_bytes: 1000,
    }
}

fn rec(id: &str, repo: &str, who: &str, bytes: u64) -> DeliveryRecord {
    DeliveryRecord {
        delivery_id: id.into(),
        repo_id: RepoId::new(repo),
        principal: who.into(),
        state: DeliveryState::Staged,
        archive_digest: "d".into(),
        archive_bytes: bytes,
        stage_dir: id.into(),
        old_tip: None,
        new_tip: None,
        report_json: None,
        reason: None,
        created_at: 10,
        updated_at: 10,
        finished_at: None,
    }
}

fn up() -> DeliveryUpdate {
    DeliveryUpdate::default()
}

/// Every property of the store, over any implementation.
fn contract(s: &dyn DeliveryStore) {
    assert_eq!(s.start(rec("a", "r1", "u", 10), limits()).unwrap(), Ok(()));
    // one in flight per repository
    assert_eq!(
        s.start(rec("b", "r1", "v", 10), limits()).unwrap(),
        Err(StartRefusal::RepoBusy)
    );
    // an id is not reused
    assert_eq!(
        s.start(rec("a", "r2", "u", 10), limits()).unwrap(),
        Err(StartRefusal::IdTaken)
    );
    // another repository is free
    assert_eq!(s.start(rec("c", "r2", "u", 10), limits()).unwrap(), Ok(()));
    // the principal's limit
    assert_eq!(
        s.start(rec("d", "r3", "u", 10), limits()).unwrap(),
        Err(StartRefusal::TooManyForPrincipal { limit: 2 })
    );
    // the byte budget
    assert_eq!(
        s.start(rec("e", "r3", "w", 981), limits()).unwrap(),
        Err(StartRefusal::BudgetExceeded { limit: 1000 })
    );
    assert_eq!(s.non_final().unwrap().len(), 2);
    assert_eq!(
        s.in_flight(&RepoId::new("r1"))
            .unwrap()
            .unwrap()
            .delivery_id,
        "a"
    );
    // the upload's digest is kept while staged, and only then
    assert!(s.set_archive("a", "sha", 77).unwrap());
    assert_eq!(s.get("a").unwrap().unwrap().archive_bytes, 77);
    assert!(!s.set_archive("zz", "sha", 1).unwrap());
    // an illegal step is refused and changes nothing
    assert_eq!(
        s.advance("a", DeliveryState::Staged, DeliveryState::Done, up(), 11)
            .unwrap(),
        Err(TransitionError::Illegal {
            from: DeliveryState::Staged,
            to: DeliveryState::Done
        })
    );
    // a stale view is refused
    assert_eq!(
        s.advance(
            "a",
            DeliveryState::Reported,
            DeliveryState::Confirmed,
            up(),
            11
        )
        .unwrap(),
        Err(TransitionError::Changed {
            actual: DeliveryState::Staged
        })
    );
    assert_eq!(
        s.advance(
            "zz",
            DeliveryState::Staged,
            DeliveryState::Reported,
            up(),
            11
        )
        .unwrap(),
        Err(TransitionError::NotFound)
    );
    // the whole road
    let steps = [
        (DeliveryState::Staged, DeliveryState::Reported),
        (DeliveryState::Reported, DeliveryState::Confirmed),
        (DeliveryState::Confirmed, DeliveryState::Exchanged),
        (DeliveryState::Exchanged, DeliveryState::Reaccepting),
        (DeliveryState::Reaccepting, DeliveryState::Done),
    ];
    for (n, (from, to)) in steps.into_iter().enumerate() {
        let update = if n == 0 {
            DeliveryUpdate {
                old_tip: Some("o".into()),
                new_tip: Some("n".into()),
                report_json: Some("{}".into()),
                reason: None,
            }
        } else {
            up()
        };
        let got = s
            .advance("a", from, to, update, 20 + n as u64)
            .unwrap()
            .unwrap();
        assert_eq!(got.state, to);
        assert_eq!(got.finished_at.is_some(), to.is_final());
    }
    let done = s.get("a").unwrap().unwrap();
    assert_eq!(done.old_tip.as_deref(), Some("o"));
    assert_eq!(done.new_tip.as_deref(), Some("n"));
    assert_eq!(done.finished_at, Some(24));
    assert!(!s.set_archive("a", "other", 1).unwrap(), "not after staged");
    // a final state is final
    assert_eq!(
        s.advance("a", DeliveryState::Done, DeliveryState::Failed, up(), 30)
            .unwrap(),
        Err(TransitionError::Illegal {
            from: DeliveryState::Done,
            to: DeliveryState::Failed
        })
    );
    // the repository is free again, and the last done delivery is readable
    assert_eq!(s.in_flight(&RepoId::new("r1")).unwrap(), None);
    assert_eq!(
        s.last_done(&RepoId::new("r1"))
            .unwrap()
            .unwrap()
            .delivery_id,
        "a"
    );
    assert_eq!(s.last_done(&RepoId::new("r2")).unwrap(), None);
    assert_eq!(s.start(rec("f", "r1", "u", 10), limits()).unwrap(), Ok(()));
    let failed = s
        .advance(
            "f",
            DeliveryState::Staged,
            DeliveryState::Failed,
            DeliveryUpdate {
                reason: Some("not_a_successor".into()),
                ..up()
            },
            40,
        )
        .unwrap()
        .unwrap();
    assert_eq!(failed.reason.as_deref(), Some("not_a_successor"));
    // a failed delivery is not "done"
    assert_eq!(
        s.last_done(&RepoId::new("r1"))
            .unwrap()
            .unwrap()
            .delivery_id,
        "a"
    );
    assert_eq!(s.all().unwrap().len(), 3);
}

#[test]
fn the_in_memory_store_keeps_the_contract() {
    contract(&InMemoryDeliveryStore::new());
}

#[test]
fn the_sqlite_store_keeps_the_contract() {
    contract(&SqliteDeliveryStore::new(SqliteDb::open_in_memory().unwrap()).unwrap());
}

#[test]
fn the_schema_is_idempotent_and_the_index_alone_keeps_one_in_flight() {
    let db = SqliteDb::open_in_memory().unwrap();
    let s = SqliteDeliveryStore::new(db.clone()).unwrap();
    let again = SqliteDeliveryStore::new(db.clone()).unwrap();
    s.start(rec("a", "r1", "u", 1), limits()).unwrap().unwrap();
    // behind the store's back: a second in-flight row for the repository is refused by the index
    let conn = db.lock().unwrap();
    let r = conn.execute(
        "INSERT INTO deliveries (delivery_id, repo_id, principal, state, archive_digest, archive_bytes, stage_dir, created_at, updated_at) \
         VALUES ('x', 'r1', 'u', 'staged', 'd', 1, 'x', 1, 1)",
        [],
    );
    assert!(r.is_err());
    drop(conn);
    assert_eq!(again.all().unwrap().len(), 1);
}

#[test]
fn the_diagram_is_the_function() {
    use DeliveryState as S;
    let mut legal = 0;
    for from in S::ALL {
        for to in S::ALL {
            if transition(from, to).is_ok() {
                legal += 1;
                assert!(!from.is_final(), "{from:?} is final");
            }
        }
    }
    assert_eq!(legal, 4 + 4 + 3 + 2 + 2);
    for s in S::ALL {
        assert_eq!(S::parse(s.as_str()).unwrap(), s);
    }
    assert!(S::parse("nope").is_err());
    // exchanged and later are never abandoned: nothing after the exchange is rolled back
    assert!(transition(S::Exchanged, S::Abandoned).is_err());
    assert!(transition(S::Reaccepting, S::Abandoned).is_err());
}
