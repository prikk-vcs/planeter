//! RFC 014 T3: the schema, idempotent, nothing existing touched. A database as 0.9.0 left it (its exact tables, filled) is opened by this
//! code: every account gets a case-insensitive key, every token a public id and a placeholder name, the events table appears, a second
//! start changes nothing, and two accounts whose handles differ only by case do not stop the start and are not renamed.

#![allow(clippy::type_complexity)]
use std::path::{Path, PathBuf};
use std::sync::Arc;

use planeter_auth::{
    AccountEvent, AccountEventKind, AccountEventStore, AccountOps, AccountStore, Argon2idHasher,
    Authenticator, CredentialStore, EventBy, LEGACY_TOKEN_NAME, Sha256TokenHasher, TokenHasher,
};
use planeter_store::UserId;
use planeter_store_sqlite::SqliteDb;
use planeter_store_sqlite::{
    SqliteAccountEventStore, SqliteAccountStore, SqliteCredentialStore, SqliteSessionStore,
};
use rusqlite::Connection;

/// The auth tables exactly as 0.9.0 created them (no new column, no events table).
const SCHEMA_0_9_0: &str = "
CREATE TABLE accounts (user TEXT PRIMARY KEY, display_name TEXT NOT NULL, email TEXT, password_hash TEXT);
CREATE TABLE tokens (hash TEXT PRIMARY KEY, user TEXT NOT NULL, access TEXT NOT NULL, repos TEXT, expires_at INTEGER);
CREATE TABLE ssh_keys (fingerprint TEXT PRIMARY KEY, user TEXT NOT NULL, access TEXT NOT NULL, repos TEXT, expires_at INTEGER);
CREATE TABLE oidc_links (issuer TEXT NOT NULL, subject TEXT NOT NULL, user TEXT NOT NULL, PRIMARY KEY (issuer, subject));
CREATE TABLE sessions (id TEXT PRIMARY KEY, user TEXT NOT NULL, created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL);
CREATE TABLE deploy_keys (fingerprint TEXT PRIMARY KEY, registrant TEXT NOT NULL, repo_id TEXT NOT NULL, write INTEGER NOT NULL);
";

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("schema-migration-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("db.sqlite")
}

fn token_hash(secret: &str) -> String {
    Sha256TokenHasher.hash(secret).0
}

/// A 0.9.0 database with the given handles, three tokens, a session, an OIDC link and an SSH key.
fn database_of_0_9_0(path: &Path, handles: &[&str]) {
    let c = Connection::open(path).unwrap();
    c.execute_batch("PRAGMA journal_mode = WAL;").unwrap();
    c.execute_batch(SCHEMA_0_9_0).unwrap();
    let hasher = Argon2idHasher;
    for h in handles {
        c.execute(
            "INSERT INTO accounts (user, display_name, email, password_hash) VALUES (?1, ?2, NULL, ?3)",
            rusqlite::params![h, format!("{h} name"), planeter_auth::PasswordHasher::hash(&hasher, "correct horse battery staple").0],
        )
        .unwrap();
    }
    for (secret, user, access, repos, exp) in [
        ("tok-one", "alice", "full", None, None::<i64>),
        (
            "tok-two",
            "alice",
            "read-only",
            Some("r1\nr2"),
            Some(4_000_000_000),
        ),
        ("tok-three", "bob", "write", None, Some(1)),
    ] {
        c.execute(
            "INSERT INTO tokens (hash, user, access, repos, expires_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![token_hash(secret), user, access, repos, exp],
        )
        .unwrap();
    }
    c.execute(
        "INSERT INTO sessions VALUES ('sess-1', 'alice', 10, 4000000000)",
        [],
    )
    .unwrap();
    c.execute(
        "INSERT INTO oidc_links VALUES ('https://idp.example', 'sub-1', 'alice')",
        [],
    )
    .unwrap();
    c.execute(
        "INSERT INTO ssh_keys VALUES ('SHA256:x', 'alice', 'full', NULL, NULL)",
        [],
    )
    .unwrap();
}

fn dump(path: &Path, table: &str, order: &str) -> Vec<Vec<String>> {
    let c = Connection::open(path).unwrap();
    let mut stmt = c
        .prepare(&format!("SELECT * FROM {table} ORDER BY {order}"))
        .unwrap();
    let n = stmt.column_count();
    stmt.query_map([], |r| {
        (0..n)
            .map(|i| {
                r.get::<_, rusqlite::types::Value>(i)
                    .map(|v| format!("{v:?}"))
            })
            .collect::<rusqlite::Result<Vec<_>>>()
    })
    .unwrap()
    .map(Result::unwrap)
    .collect()
}

fn tables(path: &Path) -> Vec<String> {
    let c = Connection::open(path).unwrap();
    let mut stmt = c
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .unwrap();
    stmt.query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

thread_local! {
    /// What the act of the last `open_all` counted (an open of a current file counts nothing: the work is the act's).
    static ACT: std::cell::Cell<planeter_store_sqlite::AccountsMigration> = std::cell::Cell::new(Default::default());
}

/// The report of the last `open_all`: the counts of the act that brought the file up, and the state (`colliding_accounts`) the open read.
fn report_of(accounts: &SqliteAccountStore) -> planeter_store_sqlite::AccountsMigration {
    let mut r = ACT.with(std::cell::Cell::get);
    r.colliding_accounts = accounts.migration().colliding_accounts;
    r
}

/// **The act first** (the production registry: a file of an old release is refused by an open until it has been run), then the server's open.
fn open_all(path: &Path) -> (SqliteAccountStore, SqliteCredentialStore) {
    ACT.with(|a| {
        a.set(planeter_store_sqlite::testing::bring_to_current_reporting(
            path,
        ))
    });
    let db = SqliteDb::open(path).unwrap();
    (
        // the server's constructor: it is the one that rewrites the file (IS-111)
        SqliteAccountStore::new_observing(db.clone(), &mut |_| {}).unwrap(),
        SqliteCredentialStore::new(db).unwrap(),
    )
}

#[test]
fn a_0_9_0_database_is_migrated_once_and_nothing_existing_changes() {
    let path = scratch("upgrade");
    database_of_0_9_0(&path, &["alice", "bob", "carol"]);
    assert!(!tables(&path).contains(&"account_events".to_owned()));
    let before_accounts = dump(&path, "accounts", "user");
    let before_tokens = dump(&path, "tokens", "hash");
    let before_sessions = dump(&path, "sessions", "id");
    let before_links = dump(&path, "oidc_links", "subject");

    let (accounts, creds) = open_all(&path);
    let report = report_of(&accounts);
    assert_eq!(report.handles_keyed, 3);
    assert_eq!(report.tokens_identified, 3);
    assert_eq!(report.colliding_accounts, 0);
    assert!(tables(&path).contains(&"account_events".to_owned()));

    // Accounts: the original four columns are exactly as they were; each has its case-insensitive key; the state columns are empty.
    let c = Connection::open(&path).unwrap();
    let rows: Vec<(String, String, String, Option<i64>, Option<i64>, Option<String>, Option<i64>, i64)> = c
        .prepare("SELECT user, display_name, handle_key, created_at, disabled_at, disabled_reason, password_changed_at, handle_collides FROM accounts ORDER BY user")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(rows.len(), 3);
    for (user, name, key, created, disabled, reason, changed, collides) in &rows {
        assert_eq!(name, &format!("{user} name"));
        assert_eq!(key, user);
        assert!(created.is_none() && disabled.is_none() && reason.is_none() && changed.is_none());
        assert_eq!(*collides, 0);
    }
    let after_accounts_old_columns: Vec<Vec<String>> = {
        let mut stmt = c
            .prepare("SELECT user, display_name, email, password_hash FROM accounts ORDER BY user")
            .unwrap();
        stmt.query_map([], |r| {
            (0..4)
                .map(|i| {
                    r.get::<_, rusqlite::types::Value>(i)
                        .map(|v| format!("{v:?}"))
                })
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .unwrap()
        .map(Result::unwrap)
        .collect()
    };
    assert_eq!(
        after_accounts_old_columns,
        before_accounts
            .iter()
            .map(|r| r[..4].to_vec())
            .collect::<Vec<_>>(),
        "the four columns an account had are byte for byte what they were"
    );

    // Tokens: each has a unique 16-character lowercase hex id and the placeholder name; hash, user, access, repos and expiry are untouched.
    let token_rows: Vec<(String, String, String, String, Option<String>, Option<i64>, Option<i64>, Option<i64>)> = c
        .prepare("SELECT hash, user, access, id, name, expires_at, created_at, last_used_at FROM tokens ORDER BY hash")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let mut ids = std::collections::BTreeSet::new();
    for (_, _, _, id, name, _, created, used) in &token_rows {
        assert_eq!(id.len(), 16, "{id}");
        assert!(
            id.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "{id}"
        );
        assert!(ids.insert(id.clone()), "ids are unique");
        assert_eq!(name.as_deref(), Some(LEGACY_TOKEN_NAME));
        assert!(created.is_none() && used.is_none());
    }
    let after_tokens_old: Vec<Vec<String>> = {
        let mut stmt = c
            .prepare("SELECT hash, user, access, repos, expires_at FROM tokens ORDER BY hash")
            .unwrap();
        stmt.query_map([], |r| {
            (0..5)
                .map(|i| {
                    r.get::<_, rusqlite::types::Value>(i)
                        .map(|v| format!("{v:?}"))
                })
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .unwrap()
        .map(Result::unwrap)
        .collect()
    };
    assert_eq!(
        after_tokens_old,
        before_tokens
            .iter()
            .map(|r| r[..5].to_vec())
            .collect::<Vec<_>>()
    );
    // Links are byte for byte what they were. **Sessions are the one thing that is not kept** (RFC 014 Amendment 2, A): the table that held
    // the cookies' own values in plain text is gone, with its rows, which the report counts; the table that replaced it is empty; so
    // nobody's old cookie is a session, and no plain id is left in the file.
    assert_eq!(dump(&path, "oidc_links", "subject"), before_links);
    assert_eq!(report.old_sign_ins_ended, before_sessions.len());
    assert_eq!(before_sessions.len(), 1);
    assert!(!tables(&path).contains(&"sessions".to_owned()));
    assert!(tables(&path).contains(&"login_sessions".to_owned()));
    assert!(dump(&path, "login_sessions", "rowid").is_empty());

    // Existing tokens still authenticate (the live one) and an expired one is still refused; existing passwords still verify.
    let auth = Authenticator::new(
        Arc::new(accounts.clone()),
        Arc::new(creds.clone()),
        Arc::new(Argon2idHasher),
        Arc::new(Sha256TokenHasher),
    );
    assert!(auth.authenticate_token("tok-one").is_ok());
    assert!(auth.authenticate_token("tok-two").is_ok());
    assert!(
        auth.authenticate_token("tok-three").is_err(),
        "expired at 1"
    );
    assert!(
        auth.authenticate_password("alice", "correct horse battery staple")
            .is_ok()
    );
    assert!(
        creds
            .find_token(&Sha256TokenHasher.hash("tok-one"))
            .unwrap()
            .is_some()
    );

    // The older tokens are listed with the placeholder name and their new ids, and a token is revoked by its id and holder only (`AccountOps::revoke_token`).
    let listed = creds.list_tokens(&UserId::new("alice")).unwrap();
    assert_eq!(listed.len(), 2);
    assert!(
        listed
            .iter()
            .all(|t| t.name == LEGACY_TOKEN_NAME && t.created_at.is_none())
    );
    let ops = planeter_store_sqlite::SqliteAccountOps::new(SqliteDb::open(&path).unwrap()).unwrap();
    assert_eq!(
        ops.revoke_token("bob", &listed[0].id, EventBy::Operator, 100),
        Err(planeter_auth::AccountRefusal::NoSuchToken),
        "not bob's token"
    );
    assert!(
        creds
            .find_token(&Sha256TokenHasher.hash("tok-one"))
            .unwrap()
            .is_some()
    );

    // A second start does nothing: no work counted, every table identical.
    let all = [
        "accounts",
        "tokens",
        "login_sessions",
        "oidc_links",
        "ssh_keys",
        "account_events",
    ];
    let snapshot = |p: &Path| all.map(|t| dump(p, t, "rowid"));
    let first = snapshot(&path);
    let (accounts2, _) = open_all(&path);
    let r2 = report_of(&accounts2);
    assert_eq!(
        (
            r2.handles_keyed,
            r2.tokens_identified,
            r2.colliding_accounts
        ),
        (0, 0, 0)
    );
    assert_eq!(snapshot(&path), first, "a second start changes nothing");
    let _ = SqliteSessionStore::new(SqliteDb::open(&path).unwrap()).unwrap();
    assert_eq!(
        snapshot(&path),
        first,
        "and neither does the session store's"
    );
}

#[test]
fn two_accounts_that_differ_only_by_case_do_not_stop_the_start_and_are_not_renamed() {
    let path = scratch("collision");
    database_of_0_9_0(&path, &["Alice", "alice", "ALICE", "bob"]);
    let (accounts, _) = open_all(&path);
    let report = report_of(&accounts);
    assert_eq!(
        report.colliding_accounts, 3,
        "the three that share a key, and only those"
    );
    let c = Connection::open(&path).unwrap();
    let handles: Vec<String> = c
        .prepare("SELECT user FROM accounts ORDER BY user")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        handles,
        ["ALICE", "Alice", "alice", "bob"],
        "nobody was renamed"
    );
    // The index exists and leaves the colliding accounts out: its SQL says so.
    let sql: String = c
        .query_row(
            "SELECT sql FROM sqlite_master WHERE name = 'accounts_handle_key'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(
        sql.contains("UNIQUE") && sql.contains("WHERE handle_collides = 0"),
        "{sql}"
    );
    // ... and it holds the rule for everybody else: a second non-colliding row with the same key is refused by the database.
    let dup = c.execute(
        "INSERT INTO accounts (user, display_name, handle_key, handle_collides) VALUES ('BOB', 'x', 'bob', 0)",
        [],
    );
    assert!(
        dup.is_err(),
        "the unique index holds for accounts that do not collide"
    );
    // Everyone still signs in, including each of the three.
    let auth = Authenticator::new(
        Arc::new(accounts.clone()),
        Arc::new(SqliteCredentialStore::new(SqliteDb::open(&path).unwrap()).unwrap()),
        Arc::new(Argon2idHasher),
        Arc::new(Sha256TokenHasher),
    );
    for h in ["Alice", "alice", "ALICE", "bob"] {
        assert!(
            auth.authenticate_password(h, "correct horse battery staple")
                .is_ok(),
            "{h}"
        );
    }
    // A second start finds the same collision, changes nothing, and still does not fail.
    let before = dump(&path, "accounts", "user");
    let (again, _) = open_all(&path);
    assert_eq!(again.migration().colliding_accounts, 3);
    assert_eq!(dump(&path, "accounts", "user"), before);
    // The legacy write path still works for a colliding handle (nothing here refuses an existing account's update).
    accounts
        .upsert(planeter_auth::Account::local(
            "Alice",
            "Alice renamed",
            None,
        ))
        .unwrap();
    assert_eq!(
        accounts
            .get(&UserId::new("Alice"))
            .unwrap()
            .unwrap()
            .display_name,
        "Alice renamed"
    );
}

#[test]
fn the_events_table_takes_only_its_closed_set_and_keeps_text_display_safe() {
    let db = SqliteDb::open_in_memory().unwrap();
    let store = SqliteAccountEventStore::new(db.clone()).unwrap();
    // The closed set of kinds and of actors: the database refuses any other word.
    {
        let conn = db.lock().unwrap();
        assert!(conn.execute("INSERT INTO account_events (account, kind, \"by\", detail, at) VALUES ('a', 'deleted', 'self', '', 1)", []).is_err());
        assert!(conn.execute("INSERT INTO account_events (account, kind, \"by\", detail, at) VALUES ('a', 'created', 'admin', '', 1)", []).is_err());
    }
    for (i, kind) in AccountEventKind::ALL.into_iter().enumerate() {
        assert_eq!(AccountEventKind::parse(kind.as_str()), Some(kind));
        store
            .record(&AccountEvent::new(
                "alice",
                kind,
                EventBy::Operator,
                "x",
                i as u64,
            ))
            .unwrap();
    }
    assert_eq!(AccountEventKind::ALL.len(), 13);
    assert_eq!(store.all("alice").unwrap().len(), 13);
    // A disguise character is shown as an escape; an overlong text is cut, never refused.
    let long = "あ".repeat(500);
    store
        .record(&AccountEvent::new(
            "bob",
            AccountEventKind::Disabled,
            EventBy::Operator,
            &long,
            1,
        ))
        .unwrap();
    store
        .record(&AccountEvent::new(
            "bob",
            AccountEventKind::Disabled,
            EventBy::Operator,
            "x\u{202E}y\nz",
            2,
        ))
        .unwrap();
    // A caller that builds the struct by hand cannot write a disguise or a long text either.
    store
        .record(&AccountEvent {
            account: "bob".into(),
            kind: AccountEventKind::Enabled,
            by: EventBy::Provider,
            detail: format!("raw\u{202E}{}", "b".repeat(500)),
            at: 3,
        })
        .unwrap();
    let all = store.all("bob").unwrap();
    assert_eq!(all[0].detail.chars().count(), 200);
    assert_eq!(all[1].detail, "x\\u{202E}y\\u{A}z");
    assert!(all[2].detail.chars().count() <= 200 && all[2].detail.starts_with("raw\\u{202E}"));
    for e in &all {
        assert!(!e.detail.contains('\u{202E}') && !e.detail.contains('\n'));
    }
}

#[test]
fn recent_is_newest_first_and_never_more_than_200() {
    let store = SqliteAccountEventStore::new(SqliteDb::open_in_memory().unwrap()).unwrap();
    for i in 0..250u64 {
        store
            .record(&AccountEvent::new(
                "a",
                AccountEventKind::SessionEnded,
                EventBy::SelfService,
                &format!("n{i}"),
                i,
            ))
            .unwrap();
    }
    store
        .record(&AccountEvent::new(
            "other",
            AccountEventKind::Created,
            EventBy::Operator,
            "",
            1,
        ))
        .unwrap();
    let five = store.recent("a", 5).unwrap();
    assert_eq!(
        five.iter().map(|e| e.detail.as_str()).collect::<Vec<_>>(),
        ["n249", "n248", "n247", "n246", "n245"]
    );
    assert_eq!(store.recent("a", 10_000).unwrap().len(), 200, "capped");
    assert_eq!(store.recent("a", 0).unwrap().len(), 0);
    assert_eq!(store.all("a").unwrap().len(), 250);
    assert_eq!(store.all("other").unwrap().len(), 1);
    assert_eq!(store.recent("nobody", 10).unwrap().len(), 0);
}

/// IS-125 e: the files of the crate's `src/` that **can hold the SQL of a write of the events table**, by name. Since 0.15.0 the SQL of the schema is in
/// `baseline.rs` (the table's `CREATE`, through `EVENTS_SCHEMA`, and the runner `migrate.rs` that runs it); the writes are `events.rs` (the store's own
/// `INSERT`s) and the callers that name the table or its schema constant: `account_ops.rs`, `auth.rs`, and `stores.rs` (where the stores are built); and, since migration 2, `handle_keys.rs`, which **names the table to refuse writes to it**: its two triggers.
/// The scan reads **every** file of `src/` (so a new file is scanned without being named), **and** fails if one of these named files is missing, **and**
/// fails if a file that mentions `account_events` is not in this list: the list is then to be read again.
const FILES_THAT_CAN_HOLD_AN_EVENTS_WRITE: [&str; 7] = [
    "events.rs",
    "baseline.rs",
    "handle_keys.rs",
    "migrate.rs",
    "account_ops.rs",
    "auth.rs",
    "stores.rs",
];

#[test]
fn no_code_deletes_or_rewrites_an_event() {
    // The store has no delete and no update, and nothing in the crate's source says DELETE or UPDATE of the table: not on one line, and not in a
    // statement broken over lines (the text of each file is read without its comment lines and with its white space made single spaces).
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let forbidden = [
        "delete from account_events",
        "update account_events",
        "drop table account_events",
    ];
    let mut seen: Vec<String> = Vec::new();
    let mut mention: Vec<String> = Vec::new();
    for entry in std::fs::read_dir(&src).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&path).unwrap();
            let code: Vec<String> = text
                .lines()
                .map(str::to_ascii_lowercase)
                .filter(|l| !l.trim_start().starts_with("//"))
                .collect();
            for (n, l) in code.iter().enumerate() {
                for f in forbidden {
                    assert!(!l.contains(f), "{}:{}: {l}", path.display(), n + 1);
                }
            }
            // The statement broken over lines (a Rust string continued with `\`, or a batch of lines): the white space is made single spaces.
            let flat = code
                .join(" ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .replace("\\ ", "");
            for f in forbidden {
                assert!(!flat.contains(f), "{name}: {f} (over lines)");
            }
            if flat.contains("account_events") {
                mention.push(name.clone());
            }
            seen.push(name);
        }
    }
    // The files that can hold a write were read (a count alone would pass if three other files went missing).
    for needed in FILES_THAT_CAN_HOLD_AN_EVENTS_WRITE {
        assert!(
            seen.iter().any(|f| f == needed),
            "the scan did not read {needed}: {seen:?}"
        );
    }
    // A file that names the table and is not in the list is a file nobody has read for this: add it to the list after reading it.
    for f in &mention {
        assert!(
            FILES_THAT_CAN_HOLD_AN_EVENTS_WRITE.contains(&f.as_str()),
            "{f} names `account_events` and is not in FILES_THAT_CAN_HOLD_AN_EVENTS_WRITE: {mention:?}"
        );
    }
    assert!(
        mention.iter().any(|f| f == "events.rs"),
        "the store's own file names its table: {mention:?}"
    );
    assert!(
        seen.len() >= 10,
        "the scan read the crate's sources: {seen:?}"
    );
}

#[test]
fn the_legacy_writer_never_refuses_a_case_collision_and_marks_both_accounts() {
    // `upsert` is how tests and hand-seeded data write an account: it must keep working for a handle that differs only by case from
    // another (the unique index leaves colliding accounts out), and mark both.
    let db = SqliteDb::open_in_memory().unwrap();
    let store = SqliteAccountStore::new(db.clone()).unwrap();
    store
        .upsert(planeter_auth::Account::local("Alice", "Alice", None))
        .unwrap();
    store
        .upsert(planeter_auth::Account::local("alice", "alice", None))
        .unwrap();
    store
        .upsert(planeter_auth::Account::local("ALICE", "ALICE", None))
        .unwrap();
    store
        .upsert(planeter_auth::Account::local("bob", "bob", None))
        .unwrap();
    let conn = db.lock().unwrap();
    let marks: Vec<(String, i64)> = conn
        .prepare("SELECT user, handle_collides FROM accounts ORDER BY user")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        marks,
        [
            ("ALICE".to_owned(), 1),
            ("Alice".to_owned(), 1),
            ("alice".to_owned(), 1),
            ("bob".to_owned(), 0)
        ]
    );
}

/// How many times `needle` occurs in any file whose name begins with the database's (the file, its write-ahead log, its shared memory).
fn occurrences_in_files(path: &Path, needle: &str) -> usize {
    let dir = path.parent().unwrap();
    let stem = path.file_name().unwrap().to_str().unwrap().to_owned();
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.file_name().unwrap().to_str().unwrap().starts_with(&stem))
        .map(|p| {
            let blob = std::fs::read(&p).unwrap();
            blob.windows(needle.len())
                .filter(|w| *w == needle.as_bytes())
                .count()
        })
        .sum()
}

#[test]
fn no_id_of_the_old_table_is_left_in_any_file_after_the_first_start() {
    let path = scratch("erased");
    {
        let c = Connection::open(&path).unwrap();
        c.execute_batch("PRAGMA journal_mode = WAL;").unwrap();
        c.execute_batch(SCHEMA_0_9_0).unwrap();
        // 300 sessions, a third of them deleted again (as logouts did): their text sits in free pages, and every write is in the log.
        for i in 0..300 {
            c.execute(
                "INSERT INTO sessions VALUES (?1, 'alice', 10, 4000000000)",
                rusqlite::params![format!(
                    "plain-cookie-value-{i:04}-xxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"
                )],
            )
            .unwrap();
        }
        c.execute("DELETE FROM sessions WHERE rowid % 3 = 0", [])
            .unwrap();
    }
    assert!(
        occurrences_in_files(&path, "plain-cookie-value-") > 100,
        "the fixture does hold plain ids, live and deleted"
    );
    let (accounts, _creds) = open_all(&path);
    assert_eq!(report_of(&accounts).old_sign_ins_ended, 200);
    assert_eq!(
        occurrences_in_files(&path, "plain-cookie-value-"),
        0,
        "no id of the old table is in the database file, its log or its shared memory"
    );
    // A second start: nothing to remove, nothing said, nothing changed.
    let (again, _) = open_all(&path);
    assert_eq!(report_of(&again).old_sign_ins_ended, 0);
}
