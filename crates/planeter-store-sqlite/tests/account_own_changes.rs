//! RFC 014 Amendment 2, D 6–9 (the handoff `account-pages-rest-handoff-v1`, decisions 2 and 3): what a person's own password change and their own
//! ending of sign-ins stand on. A person's change of password ends **every other** sign-in and **keeps the one making it** (the operator's
//! command still ends all of them); one sign-in is ended by its public handle **scoped to the account** (another account's handle, an ended
//! one and an unknown one answer alike and change nothing); all the others are ended with one event that counts them; the form that changes a
//! password has its own limit, and the sign-in's throttle is not what feeds it.

use std::sync::Arc;

use planeter_auth::password::check_new_password;
use planeter_auth::{
    Account, AccountEventKind, AccountEventStore, AccountService, AccountStore, Authenticator,
    EventBy, PASSWORD_FORM_USES_PER_HOUR, PasswordHash, PasswordHasher, PasswordProof, SessionId,
    SessionStore, Sha256TokenHasher,
};
use planeter_store::UserId;
use planeter_store_sqlite::{
    SqliteAccountEventStore, SqliteAccountOps, SqliteAccountStore, SqliteSessionStore,
};
use planeter_store_sqlite::{SqliteCredentialStore, SqliteDb};

const NOW: u64 = 5_000;

/// A hasher that is not one (a test does not pay for Argon2id): `h:` and the password.
struct Plain;
impl PasswordHasher for Plain {
    fn hash(&self, password: &str) -> PasswordHash {
        PasswordHash(format!("h:{password}"))
    }
    fn verify(&self, password: &str, hash: &PasswordHash) -> bool {
        hash.0 == format!("h:{password}")
    }
}

struct World {
    db: SqliteDb,
    service: AccountService,
    accounts: Arc<SqliteAccountStore>,
    events: SqliteAccountEventStore,
    sessions: SqliteSessionStore,
}

fn world() -> World {
    let db = SqliteDb::open_in_memory().unwrap();
    let service = AccountService::new(
        Arc::new(SqliteAccountOps::new(db.clone()).unwrap()),
        Arc::new(Plain),
        Arc::new(|_: &str| false),
    );
    let accounts = Arc::new(SqliteAccountStore::new(db.clone()).unwrap());
    for h in ["alice", "bob"] {
        accounts
            .upsert(Account::local(h, h, Some(Plain.hash("old-password-one"))))
            .unwrap();
    }
    World {
        events: SqliteAccountEventStore::new(db.clone()).unwrap(),
        sessions: SqliteSessionStore::new(db.clone()).unwrap(),
        accounts,
        service,
        db,
    }
}

/// What verifying `password` for `handle` hands on (the self-service change is made for this, IS-117).
fn proof(w: &World, handle: &str, password: &str) -> PasswordProof {
    Authenticator::new(
        w.accounts.clone(),
        Arc::new(SqliteCredentialStore::new(w.db.clone()).unwrap()),
        Arc::new(Plain),
        Arc::new(Sha256TokenHasher),
    )
    .verify_password(handle, password)
    .unwrap()
}

fn pw(text: &str) -> planeter_auth::password::NormalizedPassword {
    check_new_password(text, "someone-else").unwrap()
}

fn live(w: &World, id: &SessionId) -> bool {
    w.sessions.get(id, NOW + 1).unwrap().is_some()
}

fn last_event(w: &World, handle: &str) -> (AccountEventKind, EventBy, String) {
    let e = w.events.recent(handle, 1).unwrap().remove(0);
    (e.kind, e.by, e.detail)
}

/// Every table's rows as text: what "changes nothing" compares.
fn dump(db: &SqliteDb) -> Vec<String> {
    let conn = db.lock().unwrap();
    let names: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    names
        .into_iter()
        .map(|t| {
            let mut stmt = conn
                .prepare(&format!("SELECT * FROM {t} ORDER BY rowid"))
                .unwrap();
            let n = stmt.column_count();
            let rows: Vec<String> = stmt
                .query_map([], |r| {
                    (0..n)
                        .map(|i| {
                            r.get::<_, rusqlite::types::Value>(i)
                                .map(|v| format!("{v:?}"))
                        })
                        .collect::<rusqlite::Result<Vec<_>>>()
                        .map(|v| v.join("|"))
                })
                .unwrap()
                .map(Result::unwrap)
                .collect();
            format!("{t}: {}", rows.join(" ;; "))
        })
        .collect()
}

#[test]
fn a_change_of_password_by_the_holder_ends_every_other_sign_in_and_keeps_the_one_that_made_it() {
    let w = world();
    let mine = w
        .sessions
        .create_unchecked(UserId::new("alice"), 10, 99_999)
        .unwrap();
    let other1 = w
        .sessions
        .create_unchecked(UserId::new("alice"), 11, 99_999)
        .unwrap();
    let other2 = w
        .sessions
        .create_unchecked(UserId::new("alice"), 12, 99_999)
        .unwrap();
    let bobs = w
        .sessions
        .create_unchecked(UserId::new("bob"), 13, 99_999)
        .unwrap();
    let ended = w
        .service
        .change_password(
            &proof(&w, "alice", "old-password-one"),
            &pw("a-brand-new-password-9"),
            NOW,
            Some(&mine.id.hash()),
        )
        .unwrap();
    assert_eq!(ended, Some(2));
    assert!(live(&w, &mine.id), "the sign-in that changed it stays");
    assert!(
        !live(&w, &other1.id) && !live(&w, &other2.id),
        "every other one of the account ends"
    );
    assert!(
        live(&w, &bobs.id),
        "another account's sign-in is not touched"
    );
    // The event is the holder's, and counts the two that ended (not the kept one).
    assert_eq!(
        last_event(&w, "alice"),
        (
            AccountEventKind::PasswordChanged,
            EventBy::SelfService,
            "2".to_owned()
        )
    );
    let a = w.accounts.get(&UserId::new("alice")).unwrap().unwrap();
    assert_eq!(a.password.unwrap().0, "h:a-brand-new-password-9");
    assert_eq!(a.password_changed_at, Some(NOW));
}

#[test]
fn the_operators_set_password_still_ends_all_of_them_and_a_kept_one_is_the_only_difference() {
    let w = world();
    let s1 = w
        .sessions
        .create_unchecked(UserId::new("alice"), 10, 99_999)
        .unwrap();
    let s2 = w
        .sessions
        .create_unchecked(UserId::new("alice"), 11, 99_999)
        .unwrap();
    w.service
        .set_password(
            "alice",
            &pw("operator-chose-this-1"),
            EventBy::Operator,
            NOW,
        )
        .unwrap();
    assert!(!live(&w, &s1.id) && !live(&w, &s2.id), "all end, none kept");
    assert_eq!(
        last_event(&w, "alice"),
        (
            AccountEventKind::PasswordSet,
            EventBy::Operator,
            "2".to_owned()
        )
    );
    // The same, said as the holder's but with nothing kept: it is `None` that ends all, not the actor.
    let s3 = w
        .sessions
        .create_unchecked(UserId::new("alice"), 12, 99_999)
        .unwrap();
    w.service
        .change_password(
            &proof(&w, "alice", "operator-chose-this-1"),
            &pw("holder-chose-this-22"),
            NOW,
            None,
        )
        .unwrap()
        .expect("the password was as verified");
    assert!(!live(&w, &s3.id));
}

#[test]
fn a_change_with_no_other_sign_in_says_none_ended_and_an_unknown_account_changes_nothing() {
    let w = world();
    let mine = w
        .sessions
        .create_unchecked(UserId::new("alice"), 10, 99_999)
        .unwrap();
    let changed = w
        .service
        .change_password(
            &proof(&w, "alice", "old-password-one"),
            &pw("a-brand-new-password-9"),
            NOW,
            Some(&mine.id.hash()),
        )
        .unwrap();
    assert_eq!(changed, Some(0));
    assert_eq!(last_event(&w, "alice").2, "0");
    assert!(live(&w, &mine.id));
    let before = dump(&w.db);
    assert_eq!(
        w.service.set_password(
            "ghost",
            &pw("a-brand-new-password-9"),
            EventBy::Operator,
            NOW
        ),
        Err(planeter_auth::AccountError::NoSuchAccount)
    );
    assert_eq!(dump(&w.db), before, "nothing was written");
}

/// IS-117: a change is made only while the account is as the proof says. A password set since, or a disable, and nothing is written.
#[test]
fn a_change_for_a_proof_that_no_longer_holds_changes_nothing() {
    let w = world();
    let mine = w
        .sessions
        .create_unchecked(UserId::new("alice"), 10, 99_999)
        .unwrap();
    let stale = proof(&w, "alice", "old-password-one");
    w.service
        .set_password(
            "alice",
            &pw("operator-chose-this-1"),
            EventBy::Operator,
            NOW,
        )
        .unwrap();
    let before = dump(&w.db);
    let change = |p: &PasswordProof| {
        w.service
            .change_password(p, &pw("a-brand-new-password-9"), NOW, Some(&mine.id.hash()))
    };
    assert_eq!(change(&stale), Ok(None));
    assert_eq!(dump(&w.db), before, "after a reset");

    let good = proof(&w, "alice", "operator-chose-this-1");
    assert!(
        w.service
            .disable("alice", "gone", EventBy::Operator, NOW)
            .unwrap()
            .is_some()
    );
    let before = dump(&w.db);
    assert_eq!(change(&good), Ok(None));
    assert_eq!(dump(&w.db), before, "of a disabled account");
}

#[test]
fn one_other_sign_in_is_ended_by_its_handle_with_one_event_and_the_one_asking_is_never_ended() {
    let w = world();
    let mine = w
        .sessions
        .create_unchecked(UserId::new("alice"), 10, 99_999)
        .unwrap();
    let other = w
        .sessions
        .create_unchecked(UserId::new("alice"), 11, 99_999)
        .unwrap();
    let third = w
        .sessions
        .create_unchecked(UserId::new("alice"), 12, 99_999)
        .unwrap();
    // Its own handle: that is signing out, which is not this. Nothing ends, no event.
    let before = dump(&w.db);
    assert!(
        !w.service
            .end_session(
                "alice",
                &mine.handle,
                &mine.id.hash(),
                EventBy::SelfService,
                NOW
            )
            .unwrap()
    );
    assert_eq!(dump(&w.db), before);
    assert!(live(&w, &mine.id));
    // Another of the account's: ended, one event, by the holder, counting one.
    assert!(
        w.service
            .end_session(
                "alice",
                &other.handle,
                &mine.id.hash(),
                EventBy::SelfService,
                NOW
            )
            .unwrap()
    );
    assert!(!live(&w, &other.id) && live(&w, &third.id) && live(&w, &mine.id));
    assert_eq!(
        last_event(&w, "alice"),
        (
            AccountEventKind::SessionEnded,
            EventBy::SelfService,
            "1".to_owned()
        )
    );
}

#[test]
fn a_handle_of_another_account_an_ended_one_and_an_unknown_one_are_answered_alike_and_change_nothing()
 {
    let w = world();
    let mine = w
        .sessions
        .create_unchecked(UserId::new("alice"), 10, 99_999)
        .unwrap();
    let ended = w
        .sessions
        .create_unchecked(UserId::new("alice"), 11, 99_999)
        .unwrap();
    let bobs = w
        .sessions
        .create_unchecked(UserId::new("bob"), 12, 99_999)
        .unwrap();
    w.sessions.delete(&ended.id).unwrap();
    let before = dump(&w.db);
    for handle in [
        bobs.handle.as_str(),
        ended.handle.as_str(),
        "no-such-handle-0123456",
        "",
        "' OR 1=1 --",
    ] {
        let answer = w
            .service
            .end_session("alice", handle, &mine.id.hash(), EventBy::SelfService, NOW)
            .unwrap();
        assert!(!answer, "{handle:?}: the same answer: nothing ended");
        assert_eq!(dump(&w.db), before, "{handle:?}: nothing changed, no event");
    }
    assert!(live(&w, &bobs.id), "bob's sign-in is still there");
}

#[test]
fn all_the_others_are_ended_with_one_event_that_counts_them_and_none_when_there_are_none() {
    let w = world();
    let mine = w
        .sessions
        .create_unchecked(UserId::new("alice"), 10, 99_999)
        .unwrap();
    let o1 = w
        .sessions
        .create_unchecked(UserId::new("alice"), 11, 99_999)
        .unwrap();
    let o2 = w
        .sessions
        .create_unchecked(UserId::new("alice"), 12, 99_999)
        .unwrap();
    let bobs = w
        .sessions
        .create_unchecked(UserId::new("bob"), 13, 99_999)
        .unwrap();
    assert_eq!(
        w.service
            .end_other_sessions("alice", &mine.id.hash(), EventBy::SelfService, NOW)
            .unwrap(),
        2
    );
    assert!(live(&w, &mine.id), "the one asking is kept");
    assert!(!live(&w, &o1.id) && !live(&w, &o2.id));
    assert!(live(&w, &bobs.id));
    assert_eq!(
        last_event(&w, "alice"),
        (
            AccountEventKind::SessionEnded,
            EventBy::SelfService,
            "2".to_owned()
        )
    );
    // Again: none left, so nothing is written (not an event that says zero).
    let before = dump(&w.db);
    assert_eq!(
        w.service
            .end_other_sessions("alice", &mine.id.hash(), EventBy::SelfService, NOW + 1)
            .unwrap(),
        0
    );
    assert_eq!(dump(&w.db), before);
}

#[test]
fn the_password_form_has_its_own_limit_of_ten_an_hour_per_account_and_a_refused_one_is_not_counted_twice()
 {
    let w = world();
    assert_eq!(PASSWORD_FORM_USES_PER_HOUR, 10);
    for i in 0..10 {
        assert!(
            w.service.allow_password_form("alice", NOW + i).is_ok(),
            "{i}"
        );
    }
    let refused = w.service.allow_password_form("alice", NOW + 10);
    assert!(refused.is_err(), "the eleventh is refused");
    assert!(refused.unwrap_err() >= 1);
    // Per account, and the case of the handle does not make a second count.
    assert!(w.service.allow_password_form("bob", NOW + 10).is_ok());
    assert!(w.service.allow_password_form("ALICE", NOW + 11).is_err());
    // Its own count: the tokens form's is another one.
    assert!(w.service.allow_token_creation("alice", NOW + 12).is_ok());
    // An hour later it opens again.
    assert!(w.service.allow_password_form("alice", NOW + 3_700).is_ok());
}

#[test]
fn an_account_with_a_password_says_so_and_one_without_does_not() {
    let w = world();
    w.accounts
        .upsert(Account::local("carol", "carol", None))
        .unwrap();
    let auth = Authenticator::new(
        w.accounts.clone(),
        Arc::new(SqliteCredentialStore::new(w.db.clone()).unwrap()),
        Arc::new(Plain),
        Arc::new(Sha256TokenHasher),
    );
    assert!(auth.has_password(&UserId::new("alice")));
    assert!(!auth.has_password(&UserId::new("carol")));
    assert!(!auth.has_password(&UserId::new("nobody")));
    // Passwords off changes what a password can do, not whether one is stored.
    let off = Authenticator::new(
        w.accounts.clone(),
        Arc::new(SqliteCredentialStore::new(w.db.clone()).unwrap()),
        Arc::new(Plain),
        Arc::new(Sha256TokenHasher),
    )
    .with_local_passwords(false);
    assert!(off.has_password(&UserId::new("alice")));
    assert!(!off.local_passwords());
}
