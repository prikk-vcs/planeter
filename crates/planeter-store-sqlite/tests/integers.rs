//! **The integer rule** (RFC 016 Amendment 1 R-4), one test for each kind of site of the engine:
//!
//! * a `u64` above `i64::MAX` handed to a **write** is `Invalid`, and nothing is written (never wrapped, never saturated);
//! * a **negative stored value** read as unsigned is a `Backend` fault (never zero), whether the read is a record's decode, a row closure
//!   or a counter.
//!
//! Sites of one kind share the helper (`src/ints.rs`); each kind of site is shown here once, over the store that has it.

use planeter_store::{
    ChangeRecord, ChangeState, ChangeStore, CommentRecord, DeliveryRecord, DeliveryState,
    DeliveryStore, HolderRecord, KeyEvent, KeyEventStore, KeySource, LeaseRecordStore, Owner,
    ProposalPolicy, RecoveryStore, RepoId, RepositoryRecord, RepositoryStore, ReviewStore,
    RevisionStore, StageLimits, StageRecord, StageState, StageStore, StoreError, Visibility,
};
use planeter_store_sqlite::{
    SqliteChangeStore, SqliteDb, SqliteDeliveryStore, SqliteKeyEventStore, SqliteLeaseRecords,
    SqliteRecoveries, SqliteRepositoryStore, SqliteReviewStore, SqliteRevisions, SqliteStageStore,
};

const TOO_BIG: u64 = u64::MAX;

fn invalid<T: std::fmt::Debug>(r: Result<T, StoreError>, what: &str) {
    match r {
        Err(StoreError::Invalid(_)) => {}
        other => panic!("{what}: a value above i64::MAX must be Invalid, got {other:?}"),
    }
}

fn backend<T: std::fmt::Debug>(r: Result<T, StoreError>, what: &str) {
    match r {
        Err(StoreError::Backend(_)) => {}
        other => panic!("{what}: a negative stored value must be a Backend fault, got {other:?}"),
    }
}

/// A statement behind the store's back. Some columns have a CHECK that keeps them non-negative (a good thing; the engine's own writes
/// never break it); the check is switched off for this connection, because the question here is what a read does with a value that is there.
fn raw(db: &SqliteDb, sql: &str) {
    let conn = db.lock().unwrap();
    conn.execute_batch("PRAGMA ignore_check_constraints = ON")
        .unwrap();
    conn.execute(sql, []).unwrap();
}

fn stage(created_at: u64) -> StageRecord {
    StageRecord {
        stage_id: "s1".into(),
        principal: "alice".into(),
        owner: Owner::User("alice".into()),
        name: "app".into(),
        visibility: Visibility::Private,
        proposals: ProposalPolicy::Members,
        archive_digest: "a".repeat(64),
        archive_bytes: 10,
        created_at,
        expires_at: 9_000,
        state: StageState::Staged,
        report: "{}".into(),
    }
}

fn delivery(created_at: u64) -> DeliveryRecord {
    DeliveryRecord {
        delivery_id: "d1".into(),
        repo_id: RepoId::new("r1"),
        principal: "alice".into(),
        state: DeliveryState::Staged,
        archive_digest: "d".into(),
        archive_bytes: 10,
        stage_dir: "d1".into(),
        old_tip: None,
        new_tip: None,
        report_json: None,
        reason: None,
        created_at,
        updated_at: 10,
        finished_at: None,
    }
}

fn change(opened_at: u64) -> ChangeRecord {
    ChangeRecord {
        change_id: "c1".into(),
        repo_id: RepoId::new("r1"),
        title: "t".into(),
        description: "d".into(),
        target_ref: None,
        state: ChangeState::Open,
        closed_reason: None,
        opened_by: "alice".into(),
        opened_at,
        updated_at: 10,
        retain_until: None,
    }
}

fn comment(created_at: u64) -> CommentRecord {
    CommentRecord {
        comment_id: "m1".into(),
        change_id: "c1".into(),
        revision_seq: 1,
        patch_id: None,
        path: None,
        line_from: None,
        line_to: None,
        parent: None,
        author: "bob".into(),
        body: "b".into(),
        created_at,
        hidden: None,
    }
}

fn repository(created_at: u64) -> RepositoryRecord {
    RepositoryRecord {
        repo_id: RepoId::new("r1"),
        owner: Owner::User("alice".into()),
        name: "app".into(),
        visibility: Visibility::Private,
        created_at,
        prikk_format_version: None,
        proposals: Default::default(),
        path: "/repos/r1/.prikk".into(),
    }
}

fn key_event(recorded_at: u64) -> KeyEvent {
    KeyEvent {
        repo_id: RepoId::new("r1"),
        key_id: "k".into(),
        public_key: "ab".repeat(32),
        source: KeySource::Creation,
        detail: String::new(),
        delivery_id: None,
        recorded_at,
        backfilled: false,
    }
}

const LIMITS: StageLimits = StageLimits {
    per_principal: 2,
    total_bytes: u64::MAX,
};

// ------------------------------------------------------------------------------------------------ writes

#[test]
fn a_write_of_a_value_above_i64_max_is_invalid_and_writes_nothing() {
    // A record's own columns (stage, delivery, change, repository, key event, lease record, recovery run, comment).
    let db = SqliteDb::open_in_memory().unwrap();

    let stages = SqliteStageStore::new(db.clone()).unwrap();
    invalid(stages.put(stage(TOO_BIG), LIMITS), "stage created_at");
    assert!(stages.get("s1").unwrap().is_none(), "nothing was written");
    // …even where the limits are the widest: a byte count above i64::MAX is a value the database cannot keep.
    let mut big = stage(1);
    big.archive_bytes = TOO_BIG;
    invalid(stages.put(big, LIMITS), "stage archive_bytes");
    assert!(stages.all().unwrap().is_empty());

    let deliveries = SqliteDeliveryStore::new(db.clone()).unwrap();
    invalid(
        deliveries.start(delivery(TOO_BIG), LIMITS),
        "delivery created_at",
    );
    assert!(deliveries.non_final().unwrap().is_empty());

    let changes = SqliteChangeStore::new(db.clone()).unwrap();
    invalid(changes.create_change(&change(TOO_BIG)), "change opened_at");
    assert!(changes.get_change("c1").unwrap().is_none());

    let repositories = SqliteRepositoryStore::new(db.clone());
    invalid(
        repositories.create(repository(TOO_BIG)),
        "repository created_at",
    );
    assert!(repositories.get(&RepoId::new("r1")).unwrap().is_none());

    let key_events = SqliteKeyEventStore::new(db.clone()).unwrap();
    invalid(
        key_events.record(&key_event(TOO_BIG)),
        "key event recorded_at",
    );
    assert!(key_events.events(&RepoId::new("r1")).unwrap().is_empty());

    let leases = SqliteLeaseRecords::new(db.clone()).unwrap();
    invalid(
        leases.record(&HolderRecord {
            repo_id: RepoId::new("r1"),
            class: "W".into(),
            operation: "x".into(),
            holder_id: "h1".into(),
            boot_id: "b".into(),
            since_unix: TOO_BIG,
        }),
        "lease since_unix",
    );
    assert!(leases.list().unwrap().is_empty());

    let recoveries = SqliteRecoveries::new(db.clone()).unwrap();
    invalid(
        recoveries.begin("x1", &RepoId::new("r1"), "op", TOO_BIG),
        "recovery started_at",
    );
    assert!(recoveries.get("x1").unwrap().is_none());
}

#[test]
fn a_comment_above_i64_max_is_invalid_where_the_review_store_writes_it() {
    let db = SqliteDb::open_in_memory().unwrap();
    let changes = SqliteChangeStore::new(db.clone()).unwrap();
    let reviews = SqliteReviewStore::new(db.clone()).unwrap();
    changes.create_change(&change(1)).unwrap();
    invalid(reviews.add_comment(&comment(TOO_BIG)), "comment created_at");
    assert!(reviews.get_comment("m1").unwrap().is_none());
    // The largest value that does fit is kept, and read back as it was.
    let max = i64::MAX as u64;
    reviews.add_comment(&comment(max)).unwrap();
    assert_eq!(reviews.get_comment("m1").unwrap().unwrap().created_at, max);
}

#[test]
fn a_query_bound_above_i64_max_is_invalid_not_wrapped() {
    // The bound of a read (`since`) is an integer too: wrapped, it would have meant "everything".
    let db = SqliteDb::open_in_memory().unwrap();
    let changes = SqliteChangeStore::new(db.clone()).unwrap();
    let reviews = SqliteReviewStore::new(db.clone()).unwrap();
    changes.create_change(&change(1)).unwrap();
    reviews.add_comment(&comment(5)).unwrap();
    invalid(
        reviews.comment_times("c1", "bob", TOO_BIG),
        "comment_times since",
    );
    invalid(
        reviews.decision_times("c1", "bob", TOO_BIG),
        "decision_times since",
    );
    // …and so is the time of a comment cursor (handoff 4b F1; the transport refuses such a cursor before it gets here): wrapped, it would
    // have meant "from the first comment".
    invalid(
        reviews.comment_threads("c1", Some((TOO_BIG, "")), 10),
        "comment_threads after",
    );
    invalid(
        reviews.comment_threads("c1", Some((i64::MAX as u64 + 1, "m1")), 10),
        "comment_threads after",
    );
    assert!(
        reviews
            .comment_threads("c1", Some((i64::MAX as u64, "")), 10)
            .unwrap()
            .is_empty()
    );
    assert_eq!(reviews.comment_threads("c1", None, 10).unwrap().len(), 1);
}

// ------------------------------------------------------------------------------------------------ reads

#[test]
fn a_negative_stored_value_is_a_fault_not_a_zero() {
    let db = SqliteDb::open_in_memory().unwrap();

    // A record's decode (stage, delivery, change, repository).
    let stages = SqliteStageStore::new(db.clone()).unwrap();
    stages.put(stage(1), LIMITS).unwrap();
    raw(&db, "UPDATE repo_stages SET archive_bytes = -1");
    backend(stages.get("s1"), "stage archive_bytes");
    backend(stages.all(), "stage listing");

    let deliveries = SqliteDeliveryStore::new(db.clone()).unwrap();
    deliveries.start(delivery(1), LIMITS).unwrap();
    raw(&db, "UPDATE deliveries SET created_at = -1");
    backend(deliveries.get("d1"), "delivery created_at");

    let changes = SqliteChangeStore::new(db.clone()).unwrap();
    changes.create_change(&change(1)).unwrap();
    raw(&db, "UPDATE changes SET opened_at = -1");
    backend(changes.get_change("c1"), "change opened_at");

    let repositories = SqliteRepositoryStore::new(db.clone());
    repositories.create(repository(1)).unwrap();
    raw(&db, "UPDATE repositories SET created_at = -1");
    backend(
        repositories.get(&RepoId::new("r1")),
        "repository created_at",
    );

    // A row closure (the review store's comment, the lease record, the recovery step): the failure is the column's.
    let reviews = SqliteReviewStore::new(db.clone()).unwrap();
    raw(&db, "UPDATE changes SET opened_at = 1");
    // (A comment cannot be updated, by a trigger: the row with the negative value is inserted.)
    raw(
        &db,
        "INSERT INTO comments (comment_id, change_id, revision_seq, author, body, created_at) VALUES ('m1', 'c1', 1, 'bob', 'b', -1)",
    );
    backend(reviews.get_comment("m1"), "comment created_at");

    let leases = SqliteLeaseRecords::new(db.clone()).unwrap();
    leases
        .record(&HolderRecord {
            repo_id: RepoId::new("r1"),
            class: "W".into(),
            operation: "x".into(),
            holder_id: "h1".into(),
            boot_id: "b".into(),
            since_unix: 1,
        })
        .unwrap();
    raw(&db, "UPDATE lease_holders SET since_unix = -1");
    backend(leases.list(), "lease since_unix");

    let recoveries = SqliteRecoveries::new(db.clone()).unwrap();
    recoveries.begin("x1", &RepoId::new("r1"), "op", 1).unwrap();
    recoveries.begin_step("x1", 1, "step", 1).unwrap();
    raw(&db, "UPDATE recovery_steps SET started_at = -1");
    backend(recoveries.get("x1"), "recovery step started_at");
    raw(&db, "UPDATE recovery_steps SET started_at = 1");
    raw(&db, "UPDATE recoveries SET started_at = -1");
    backend(recoveries.get("x1"), "recovery started_at");

    // A counter (the revision number of a repository): negative is a fault, and a bump does not hide it.
    let revisions = SqliteRevisions::new(db.clone()).unwrap();
    revisions.bump(&RepoId::new("r1")).unwrap();
    raw(&db, "UPDATE repo_revisions SET revision = -1");
    backend(revisions.get(&RepoId::new("r1")), "revision counter");

    // A key event's time.
    let key_events = SqliteKeyEventStore::new(db.clone()).unwrap();
    key_events.record(&key_event(1)).unwrap();
    raw(&db, "UPDATE repo_key_events SET recorded_at = -1");
    backend(
        key_events.events(&RepoId::new("r1")),
        "key event recorded_at",
    );
}

#[test]
fn a_u32_column_out_of_range_is_a_fault_too() {
    // The attempts of an intent are a `u32` in the record: a stored 2^32 is not one.
    let db = SqliteDb::open_in_memory().unwrap();
    let changes = SqliteChangeStore::new(db.clone()).unwrap();
    let repo = RepoId::new("r1");
    changes
        .open_or_resume_intent("i1", &repo, "sha256:aa", 1, &[], "alice", 1)
        .unwrap();
    raw(&db, "UPDATE intents SET attempts = 4294967296");
    backend(changes.get_intent("i1"), "intent attempts");
}
