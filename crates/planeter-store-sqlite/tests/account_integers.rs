//! **The integer rule in the accounts' files** (RFC 016 Amendment 1 R-4; handoff 5, T1), one test for each kind of site:
//!
//! * a `u64` above `i64::MAX` handed to a **write** writes nothing (the whole transaction is rolled back, the event with it) and is the
//!   `Backend` answer: `Invalid` is not an answer a person gets from an account operation. **No value a person sends reaches these sites**:
//!   a token's expiry is bounded before the store by `check_new_token` (`ExpiryTooFar`, shown here), its name by the same function, and
//!   every other value is the server's clock or a constant;
//! * a **negative stored value** read as unsigned is a `Backend` fault, **never `0`**, whether it is an account's time, a token's, a
//!   session's, an event's or a listing's.

use planeter_auth::hashing::{PasswordHash, Sha256TokenHasher, TokenHasher as _};
use planeter_auth::{
    AccountEventStore as _, AccountOps, AccountRefusal, AccountStore as _, AuthError,
    CredentialStore as _, EventBy, RepoRole, SessionId, SessionStore as _, TokenError, TokenSpec,
};
use planeter_core::{RepoScope, Scope, ScopeAccess};
use planeter_store::UserId;
use planeter_store_sqlite::{
    SqliteAccountEventStore, SqliteAccountOps, SqliteAccountStore, SqliteCredentialStore, SqliteDb,
    SqliteSessionStore,
};

const TOO_BIG: u64 = u64::MAX;
const ABOVE: u64 = (i64::MAX as u64) + 1;

struct W {
    db: SqliteDb,
    ops: SqliteAccountOps,
    accounts: SqliteAccountStore,
    creds: SqliteCredentialStore,
    sessions: SqliteSessionStore,
    events: SqliteAccountEventStore,
}

fn world() -> W {
    let db = SqliteDb::open_in_memory().unwrap();
    W {
        ops: SqliteAccountOps::new(db.clone()).unwrap(),
        accounts: SqliteAccountStore::new(db.clone()).unwrap(),
        creds: SqliteCredentialStore::new(db.clone()).unwrap(),
        sessions: SqliteSessionStore::new(db.clone()).unwrap(),
        events: SqliteAccountEventStore::new(db.clone()).unwrap(),
        db,
    }
}

fn dump(db: &SqliteDb) -> Vec<String> {
    let conn = db.lock().unwrap();
    let names: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let mut out = Vec::new();
    for name in names {
        let mut stmt = conn.prepare(&format!("SELECT * FROM \"{name}\"")).unwrap();
        let n = stmt.column_count();
        let rows: Vec<String> = stmt
            .query_map([], |r| {
                Ok((0..n)
                    .map(|i| format!("{:?}", r.get_ref(i).unwrap()))
                    .collect::<Vec<_>>()
                    .join("|"))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        out.push(format!("{name}: {rows:?}"));
    }
    out
}

/// A statement behind the store's back, with the CHECK constraints off (the question is what a read does with a value that is there).
fn raw(db: &SqliteDb, sql: &str) {
    let conn = db.lock().unwrap();
    conn.execute_batch("PRAGMA ignore_check_constraints = ON")
        .unwrap();
    conn.execute(sql, []).unwrap();
}

fn make(w: &W, handle: &str) {
    w.ops
        .create_account(
            handle,
            "Name",
            &handle.to_ascii_lowercase(),
            Some("$argon2id$stored".into()),
            10,
            EventBy::Operator,
            10,
        )
        .unwrap();
}

fn backend<T: std::fmt::Debug>(r: Result<T, AccountRefusal>, what: &str) {
    match r {
        Err(AccountRefusal::Backend(_)) => {}
        other => panic!("{what}: a value above i64::MAX must be the Backend answer, got {other:?}"),
    }
}

fn spec<'a>(handle: &'a str, name: &'a str, expires_at: u64) -> TokenSpec<'a> {
    TokenSpec {
        handle,
        hash: Sha256TokenHasher.hash(name),
        name,
        access: ScopeAccess::Full,
        repos: &[],
        expires_at,
        from_session: None,
    }
}

/// Kind 1 — an operation's own time (`now`, the event's time) above `i64::MAX`: the event cannot be written, so **the act is rolled back with it**.
#[test]
fn a_time_above_i64_max_in_an_account_operation_writes_nothing() {
    let w = world();
    make(&w, "alice");
    let before = dump(&w.db);
    backend(
        w.ops
            .create_account("bob", "Bob", "bob", None, 10, EventBy::Operator, TOO_BIG),
        "create_account",
    );
    backend(
        w.ops
            .disable("alice", "x".into(), 10, EventBy::Operator, ABOVE),
        "disable",
    );
    backend(
        w.ops
            .link_oidc("alice", "https://idp", "sub", EventBy::Operator, ABOVE),
        "link_oidc",
    );
    backend(
        w.ops.write_password(
            "alice",
            "$argon2id$new",
            10,
            planeter_auth::AccountEventKind::PasswordSet,
            EventBy::Operator,
            ABOVE,
            None,
            None,
        ),
        "write_password",
    );
    assert_eq!(
        dump(&w.db),
        before,
        "nothing was written, the events included"
    );
}

/// Kind 2 — a token's expiry above `i64::MAX`: **bounded before the store** by `check_new_token` (the person's path), and refused by the
/// engine if a caller skips the bound; no token and no event.
#[test]
fn a_token_expiry_above_i64_max_is_bounded_before_the_store_and_writes_nothing_in_it() {
    let w = world();
    make(&w, "alice");
    let before = dump(&w.db);
    // The bound a person meets (the service applies it before the store).
    let probe = planeter_auth::NewToken {
        hash: Sha256TokenHasher.hash("t"),
        user: UserId::new("alice"),
        name: "t".into(),
        scope: Scope {
            access: ScopeAccess::Full,
            repos: RepoScope::All,
            expires_at: Some(TOO_BIG),
        },
    };
    assert_eq!(
        planeter_auth::check_new_token(&probe, 1_000),
        Err(TokenError::ExpiryTooFar)
    );
    // The engine on its own, when a caller does not apply it.
    backend(
        w.ops
            .create_token(spec("alice", "t", TOO_BIG), EventBy::Operator, 1_000),
        "create_token",
    );
    assert_eq!(dump(&w.db), before, "no token, no event");
}

/// Kind 3 — a hand-made record (a fixture) with a time above `i64::MAX`: refused, nothing stored.
#[test]
fn a_record_with_a_time_above_i64_max_is_refused_by_the_credential_writer() {
    let w = world();
    let before = dump(&w.db);
    let rec = planeter_auth::TokenRecord {
        hash: Sha256TokenHasher.hash("t"),
        user: UserId::new("alice"),
        scope: Scope {
            access: ScopeAccess::Full,
            repos: RepoScope::All,
            expires_at: Some(10),
        },
        id: "i".into(),
        name: "t".into(),
        created_at: Some(TOO_BIG),
        last_used_at: None,
    };
    assert!(matches!(w.creds.add_token(rec), Err(AuthError::Backend(_))));
    assert_eq!(dump(&w.db), before);
}

/// Kind 4 — a time handed to a read or a touch: an error, not a saturated bound.
#[test]
fn a_time_above_i64_max_handed_to_a_read_or_a_touch_is_an_error() {
    let w = world();
    make(&w, "alice");
    assert!(matches!(
        w.creds.list_live_tokens(&UserId::new("alice"), TOO_BIG),
        Err(AuthError::Backend(_))
    ));
    assert!(matches!(
        w.creds.touch_token(&Sha256TokenHasher.hash("t"), ABOVE),
        Err(AuthError::Backend(_)) | Ok(false)
    ));
    assert!(matches!(
        w.sessions.get(&SessionId("x".into()), TOO_BIG),
        Err(AuthError::Backend(_))
    ));
    assert!(matches!(
        w.sessions.list(&UserId::new("alice"), TOO_BIG),
        Err(AuthError::Backend(_))
    ));
}

/// Kind 5 — a session's own times above `i64::MAX`: no session, nothing written.
#[test]
fn a_session_with_a_time_above_i64_max_is_refused_and_writes_nothing() {
    let w = world();
    make(&w, "alice");
    let before = dump(&w.db);
    assert!(matches!(
        w.sessions
            .create_unchecked(UserId::new("alice"), 10, TOO_BIG),
        Err(AuthError::Backend(_))
    ));
    assert!(matches!(
        w.sessions
            .create_unchecked(UserId::new("alice"), ABOVE, ABOVE),
        Err(AuthError::Backend(_))
    ));
    assert_eq!(dump(&w.db), before);
}

/// Kind 6 — a **stored negative** read as unsigned is a fault, never zero (an account's time, a listing's, a token's, a session's, an event's).
#[test]
fn a_negative_stored_value_is_a_backend_fault_never_zero() {
    let w = world();
    make(&w, "alice");
    let alice = UserId::new("alice");

    // an account's `created_at` (the record's decode and the list's row)
    raw(
        &w.db,
        "UPDATE accounts SET created_at = -5 WHERE user = 'alice'",
    );
    assert!(
        matches!(w.accounts.get(&alice), Err(AuthError::Backend(_))),
        "account.created_at"
    );
    backend(w.ops.list_accounts(10), "list_accounts row");
    backend(w.ops.show_account("alice", 10), "show_account row");
    raw(
        &w.db,
        "UPDATE accounts SET created_at = 10, password_changed_at = -1 WHERE user = 'alice'",
    );
    backend(
        w.ops.show_account("alice", 10),
        "show_account password_changed_at",
    );
    assert!(
        matches!(w.accounts.get(&alice), Err(AuthError::Backend(_))),
        "account.password_changed_at"
    );
    raw(
        &w.db,
        "UPDATE accounts SET password_changed_at = 10 WHERE user = 'alice'",
    );
    assert!(
        w.accounts.get(&alice).unwrap().is_some(),
        "the control: a sound row reads"
    );

    // a token's `last_used_at`, `created_at` and `expires_at`
    let made = w
        .ops
        .create_token(spec("alice", "t", 100_000), EventBy::Operator, 1_000)
        .unwrap();
    let hash = Sha256TokenHasher.hash("t");
    assert!(w.creds.find_token(&hash).unwrap().is_some());
    raw(
        &w.db,
        &format!(
            "UPDATE tokens SET last_used_at = -7 WHERE id = '{}'",
            made.id
        ),
    );
    assert!(
        matches!(w.creds.find_token(&hash), Err(AuthError::Backend(_))),
        "token.last_used_at"
    );
    assert!(
        matches!(w.creds.list_tokens(&alice), Err(AuthError::Backend(_))),
        "listing.last_used_at"
    );
    raw(
        &w.db,
        &format!(
            "UPDATE tokens SET last_used_at = NULL, expires_at = -7 WHERE id = '{}'",
            made.id
        ),
    );
    assert!(
        matches!(w.creds.find_token(&hash), Err(AuthError::Backend(_))),
        "token.expires_at"
    );

    // a session's times
    let s = w
        .sessions
        .create_unchecked(alice.clone(), 10, 5_000)
        .unwrap();
    assert!(w.sessions.get(&s.id, 20).unwrap().is_some());
    raw(&w.db, "UPDATE login_sessions SET created_at = -3");
    assert!(
        matches!(w.sessions.get(&s.id, 20), Err(AuthError::Backend(_))),
        "session.created_at"
    );
    assert!(
        matches!(w.sessions.list(&alice, 20), Err(AuthError::Backend(_))),
        "listing.created_at"
    );

    // an event's time
    assert!(w.events.recent("alice", 5).is_ok());
    // The log is append-only (migration 2's triggers refuse an UPDATE), so the bad value is a row **inserted** behind the store's back: never a
    // `DROP TRIGGER`, which would test a file nobody has (D-254).
    raw(
        &w.db,
        "INSERT INTO account_events (account, kind, \"by\", detail, at) VALUES ('alice', 'created', 'operator', '', -9)",
    );
    assert!(
        matches!(w.events.recent("alice", 50), Err(AuthError::Backend(_))),
        "event.at"
    );
    assert!(
        matches!(w.events.all("alice"), Err(AuthError::Backend(_))),
        "event.at (all)"
    );
    // unused: keep the imports honest
    let _ = (RepoRole::Read, PasswordHash("x".into()));
}
