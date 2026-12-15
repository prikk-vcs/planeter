//! **A sign-in and a password change are granted only while the account is still as it was verified** (IS-117; release 0.12.2). The real
//! router over SQLite stores; no prikk. Verifying a password takes time, and the other act (a password set, a disable, another sign-in)
//! can happen inside it: here **the test's hasher performs that act inside `verify`**, so it lands exactly in the gap, with no thread race
//! and no luck.

#[path = "common/account_world.rs"]
mod account_world;

use std::sync::{Arc, Mutex};

use account_world::{
    CSRF, Caller, NOW, Reply, World, request, send, sign_in, world, world_with_hasher,
};
use planeter_auth::password::check_new_password;
use planeter_auth::{Account, EventBy, PasswordHash, PasswordHasher};
use planeter_auth::{AccountStore as _, SessionStore as _};
use planeter_store::UserId;

type Act = Box<dyn FnOnce() + Send>;

/// [`account_world::Plain`] with one act armed for the next `verify`. A hash that starts `old:` wants rehashing.
#[derive(Default)]
struct Racing {
    act: Mutex<Option<Act>>,
}

impl Racing {
    fn arm(&self, act: impl FnOnce() + Send + 'static) {
        *self.act.lock().unwrap() = Some(Box::new(act));
    }

    fn done(&self) -> bool {
        self.act.lock().unwrap().is_none()
    }
}

impl PasswordHasher for Racing {
    fn hash(&self, password: &str) -> PasswordHash {
        PasswordHash(format!("h:{password}"))
    }

    fn verify(&self, password: &str, hash: &PasswordHash) -> bool {
        let act = self.act.lock().unwrap().take();
        if let Some(act) = act {
            act();
        }
        hash.0 == format!("h:{password}") || hash.0 == format!("old:{password}")
    }

    fn needs_rehash(&self, hash: &PasswordHash) -> bool {
        hash.0.starts_with("old:")
    }
}

fn racing_world(name: &str) -> (World, Arc<Racing>) {
    let hasher = Arc::new(Racing::default());
    (world_with_hasher(name, hasher.clone()), hasher)
}

fn login_form(username: &str, password: &str) -> String {
    format!("csrf={CSRF}&username={username}&password={password}")
}

async fn log_in(w: &World, username: &str, password: &str) -> Reply {
    let body = login_form(username, password);
    send(
        w,
        request(
            "POST",
            "/login",
            &Caller::Anonymous,
            Some(&body),
            Some("en"),
        ),
    )
    .await
}

fn alice() -> UserId {
    UserId::new("alice")
}

/// How many live sign-ins alice has.
fn sign_ins(w: &World) -> usize {
    w.sessions.list(&alice(), NOW).unwrap().len()
}

fn stored(w: &World) -> String {
    w.accounts
        .get(&alice())
        .unwrap()
        .unwrap()
        .password
        .unwrap()
        .0
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_password_set_during_a_sign_in_leaves_no_session() {
    let (w, hasher) = racing_world("stale-signin-password");
    let service = w.service.clone();
    hasher.arm(move || {
        let new = check_new_password("the-operators-password-42", "alice").unwrap();
        service
            .set_password("alice", &new, EventBy::Operator, NOW)
            .unwrap();
    });
    let r = log_in(&w, "alice", "pw").await;
    assert!(hasher.done(), "the password was set during the sign-in");
    assert_eq!(sign_ins(&w), 0, "no session: {}", r.status);
    assert_eq!(r.status.as_u16(), 401, "it answers as a wrong password");
    assert!(r.body.contains("The username or password was not correct."));
    assert!(
        r.header("set-cookie")
            .is_none_or(|c| !c.starts_with("planeter_session="))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_disable_during_a_sign_in_leaves_no_session_even_after_enable() {
    let (w, hasher) = racing_world("stale-signin-disable");
    let service = w.service.clone();
    hasher.arm(move || {
        assert!(
            service
                .disable("alice", "gone", EventBy::Operator, NOW)
                .unwrap()
                .is_some()
        );
    });
    let r = log_in(&w, "alice", "pw").await;
    assert!(hasher.done(), "the account was disabled during the sign-in");
    assert_eq!(sign_ins(&w), 0, "no session while disabled: {}", r.status);
    assert_eq!(r.status.as_u16(), 401);
    assert!(
        w.service
            .enable("alice", EventBy::Operator, NOW)
            .unwrap()
            .is_some()
    );
    assert_eq!(sign_ins(&w), 0, "and none comes back with enable");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_operators_reset_during_a_self_service_change_stands() {
    let (w, hasher) = racing_world("stale-change");
    let me = Caller::Session(sign_in(&w, "alice"));
    let service = w.service.clone();
    hasher.arm(move || {
        let new = check_new_password("the-operators-password-42", "alice").unwrap();
        service
            .set_password("alice", &new, EventBy::Operator, NOW)
            .unwrap();
    });
    let body = format!(
        "csrf={CSRF}&current=pw&new=a-new-password-of-the-person-7&again=a-new-password-of-the-person-7"
    );
    let r = send(
        &w,
        request("POST", "/account/password", &me, Some(&body), Some("en")),
    )
    .await;
    assert!(hasher.done(), "the reset happened during the change");
    assert_eq!(
        stored(&w),
        "h:the-operators-password-42",
        "the operator's password stands: {}",
        r.status
    );
    assert_eq!(r.status.as_u16(), 422);
    assert!(r.body.contains("The current password is not right."));
    assert_eq!(sign_ins(&w), 0, "the reset ended every sign-in");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_sign_ins_interleaved_over_a_rehash_both_end_signed_in() {
    let (w, hasher) = racing_world("stale-rehash");
    w.accounts
        .upsert(Account::local(
            "alice",
            "alice the person",
            Some(PasswordHash("old:pw".into())),
        ))
        .unwrap();
    // The second sign-in runs, whole, while the first is verifying: it rehashes, and the first still has the old hash in its hand.
    let router = w.router.clone();
    let second = Arc::new(Mutex::new(None));
    let answered = second.clone();
    hasher.arm(move || {
        let body = login_form("alice", "pw");
        let req = request(
            "POST",
            "/login",
            &Caller::Anonymous,
            Some(&body),
            Some("en"),
        );
        let reply = tokio::runtime::Handle::current()
            .block_on(tower::ServiceExt::oneshot(router, req))
            .unwrap();
        *answered.lock().unwrap() = Some(reply.status().as_u16());
    });
    let first = log_in(&w, "alice", "pw").await;
    assert_eq!(*second.lock().unwrap(), Some(303), "the second signed in");
    assert_eq!(first.status.as_u16(), 303, "and so did the first");
    assert_eq!(sign_ins(&w), 2);
    assert_eq!(stored(&w), "h:pw");
}

/// Both ways of enabling: the account service's (the operator's command) and the store's.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn enable_leaves_no_sign_in_that_a_disabled_account_still_held() {
    for by_service in [true, false] {
        let w = world(&format!("stale-enable-{by_service}"));
        assert!(
            w.service
                .disable("alice", "gone", EventBy::Operator, NOW)
                .unwrap()
                .is_some()
        );
        // written directly, as a sign-in that slipped past the disable was in 0.12.1
        sign_in(&w, "alice");
        assert_eq!(sign_ins(&w), 1);
        let enabled = if by_service {
            w.service
                .enable("alice", EventBy::Operator, NOW)
                .unwrap()
                .is_some()
        } else {
            w.accounts.enable(&alice()).unwrap()
        };
        assert!(enabled);
        assert_eq!(sign_ins(&w), 0, "by the service: {by_service}");
    }
}

/// A database that cannot be read is not a wrong password: the server says it failed, and nobody is locked out for it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_store_that_cannot_be_read_is_a_server_error_and_is_not_counted() {
    let w = world("stale-store-down");
    w.db.connection()
        .execute_batch("ALTER TABLE accounts RENAME TO accounts_away")
        .unwrap();
    for n in 1..=planeter_auth::DEFAULT_MAX_FAILURES + 1 {
        let r = log_in(&w, "alice", "pw").await;
        assert_eq!(r.status.as_u16(), 500, "attempt {n}");
    }
    assert!(w.login_throttle.check("alice", NOW).is_ok());
}

/// Every line of every `.rs` file under `dir`, white space removed (a call broken over lines is still one).
fn source_without_space(dir: &std::path::Path, out: &mut String) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            source_without_space(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            out.extend(text.chars().filter(|c| !c.is_whitespace()));
        }
    }
}

/// `SessionStore::create` opens a session without asking about the account. It is for tests: the server signs a person in through
/// `Authenticator::sign_in_password` and `sign_in_provider`, and through nothing else.
#[test]
fn the_server_never_opens_a_session_without_a_proof() {
    let web = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let binary = web.join("../planeter/src");
    // a published `planeter-web` has no binary beside it
    for dir in [web.join("src"), binary].into_iter().filter(|d| d.is_dir()) {
        let mut text = String::new();
        source_without_space(&dir, &mut text);
        for call in ["sessions.create_unchecked(", "SessionStore::create("] {
            assert!(!text.contains(call), "{}: {call}", dir.display());
        }
    }
}
