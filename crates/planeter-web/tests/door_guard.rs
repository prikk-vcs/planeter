//! **No store call is made on a thread that polls a request** (RFC 016 D-6): every store call of a handler goes through the door
//! (`planeter_web::door`), onto a thread of the blocking pool.
//!
//! The mechanism (a test of this crate, nothing in the product): the storage engine, built with its `test-support` feature, calls a hook at every
//! store call, before the call takes its connection (`planeter_store_sqlite::set_call_hook`). The hook here says a **violation** when the calling
//! thread is a thread of the runtime (`Handle::try_current` succeeds there; it also does on a blocking-pool thread) **and** is not running a job of
//! the door (`door::in_door`). A thread that is not the runtime's at all (a test's own `std::thread`) is not a thread that polls a request.
//!
//! * `a_direct_call_on_a_runtime_thread_is_caught_and_a_call_through_the_door_is_not` shows that the guard sees, with a call planted in the test.
//! * The two real-handler tests drive the real router over real SQLite stores and fail if **any** store call of any request was made outside the door.
//! * The red run, with a direct call planted **in a handler**, is kept as a log of the review request; this file is the green side.
//!
//! The hook is process-wide, so the tests of this file take one lock and run one after the other.

#[path = "common/account_world.rs"]
mod account_world;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use account_world::{CSRF, Caller, World, request, send, sign_in, world};
use planeter_auth::AccountStore as _;
use planeter_store::UserId;
use planeter_store_sqlite::set_call_hook;
use planeter_web::door;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
static ARMED: AtomicBool = AtomicBool::new(false);
static VIOLATIONS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// How many store calls the hook saw while armed (a green run over handlers that made none would prove nothing).
static CALLS: AtomicUsize = AtomicUsize::new(0);

fn hook() {
    if ARMED.load(Ordering::SeqCst) {
        CALLS.fetch_add(1, Ordering::SeqCst);
    }
    if ARMED.load(Ordering::SeqCst)
        && tokio::runtime::Handle::try_current().is_ok()
        && !door::in_door()
    {
        let here = std::backtrace::Backtrace::force_capture().to_string();
        // The frames of this workspace's code only, so that the line names the call that was made.
        let ours: Vec<&str> = here
            .lines()
            .filter(|l| l.contains("planeter_"))
            .take(6)
            .map(str::trim)
            .collect();
        VIOLATIONS.lock().unwrap().push(format!(
            "thread {:?}: {}",
            std::thread::current().name(),
            ours.join(" <- ")
        ));
    }
}

/// The lock that keeps the other tests of this file out: taken **before a test builds its world**, because the store calls of another test's
/// set-up are on a thread of its runtime and would be seen as the handlers' own.
fn alone() -> std::sync::MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

/// Watch the store calls until the guard is dropped.
struct Watch {
    _one: std::sync::MutexGuard<'static, ()>,
}

fn watch(one: std::sync::MutexGuard<'static, ()>) -> Watch {
    VIOLATIONS.lock().unwrap().clear();
    CALLS.store(0, Ordering::SeqCst);
    set_call_hook(Some(hook));
    ARMED.store(true, Ordering::SeqCst);
    Watch { _one: one }
}

impl Watch {
    /// The violations so far and the number of store calls seen; the watch stops.
    fn finish(self) -> (Vec<String>, usize) {
        ARMED.store(false, Ordering::SeqCst);
        set_call_hook(None);
        let seen = std::mem::take(&mut *VIOLATIONS.lock().unwrap());
        (seen, CALLS.load(Ordering::SeqCst))
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        ARMED.store(false, Ordering::SeqCst);
        set_call_hook(None);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_direct_call_on_a_runtime_thread_is_caught_and_a_call_through_the_door_is_not() {
    let one = alone();
    let w = world("door-guard-self");
    let accounts = w.accounts.clone();
    let watch = watch(one);
    // Through the door: the job runs on the blocking pool, inside the door.
    let through = door::spawn({
        let accounts = accounts.clone();
        move || accounts.get(&UserId::new("alice")).unwrap().is_some()
    })
    .await
    .unwrap();
    assert!(through);
    assert!(
        std::mem::take(&mut *VIOLATIONS.lock().unwrap()).is_empty(),
        "a store call through the door is not a violation"
    );
    // Directly, on the thread that runs this test: a violation.
    assert!(accounts.get(&UserId::new("alice")).unwrap().is_some());
    // On a thread of the test's own, with no runtime: not a thread that polls a request.
    let off = std::thread::spawn({
        let accounts = accounts.clone();
        move || accounts.get(&UserId::new("bob")).unwrap().is_some()
    })
    .join()
    .unwrap();
    assert!(off);
    // Handed over without waiting (the work of a drop): it runs on the pool, inside the door.
    door::handoff(Box::new({
        let accounts = accounts.clone();
        move || {
            let _ = accounts.get(&UserId::new("alice"));
        }
    }));
    assert!(door::drained(std::time::Duration::from_secs(10)).await);
    let (seen, calls) = watch.finish();
    assert_eq!(seen.len(), 1, "exactly the one direct call: {seen:?}");
    assert_eq!(calls, 4, "the four store calls of this test were all seen");
}

/// Every request of `calls` as `who`, none of them an error of the server, and no store call outside the door.
async fn drive(w: &World, calls: &[(&str, &str, Option<String>)], who: &Caller) {
    for (method, uri, form) in calls {
        let reply = send(w, request(method, uri, who, form.as_deref(), Some("en"))).await;
        assert!(
            reply.status.as_u16() < 500,
            "{method} {uri}: {} {}",
            reply.status,
            reply.body
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_pages_of_a_signed_in_person_make_no_store_call_off_the_door() {
    let one = alone();
    let w = world("door-guard-pages");
    let cookie = sign_in(&w, "alice");
    let who = Caller::Session(cookie);
    let watch = watch(one);
    drive(
        &w,
        &[
            ("GET", "/account", None),
            ("GET", "/account/tokens", None),
            ("GET", "/account/password", None),
            ("GET", "/account/sessions", None),
            ("GET", "/account/log", None),
            (
                "POST",
                "/account/sessions/end-others",
                Some(format!("csrf={CSRF}")),
            ),
            (
                "POST",
                "/account/password",
                Some(format!(
                    "csrf={CSRF}&current=pw&new=a-new-password-of-the-person-7&again=a-new-password-of-the-person-7"
                )),
            ),
        ],
        &who,
    )
    .await;
    let (seen, calls) = watch.finish();
    println!(
        "store calls seen: {calls}, outside the door: {}",
        seen.len()
    );
    assert!(
        calls >= 5,
        "the handlers made store calls and the guard saw them ({calls})"
    );
    assert!(
        seen.is_empty(),
        "store calls made on a thread that polls a request, outside the door ({} of {calls}): {seen:#?}",
        seen.len()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sign_in_a_token_and_an_anonymous_visit_make_no_store_call_off_the_door() {
    let one = alone();
    let w = world("door-guard-signin");
    let watch = watch(one);
    drive(
        &w,
        &[
            ("GET", "/login", None),
            (
                "POST",
                "/login",
                Some(format!("csrf={CSRF}&username=alice&password=pw")),
            ),
            (
                "POST",
                "/login",
                Some(format!("csrf={CSRF}&username=alice&password=wrong")),
            ),
            ("GET", "/", None),
        ],
        &Caller::Anonymous,
    )
    .await;
    drive(
        &w,
        &[("GET", "/api/v1/repos/alice/app/history", None)],
        &Caller::Token(account_world::token_secret("alice", "read-only")),
    )
    .await;
    let (seen, calls) = watch.finish();
    println!(
        "store calls seen: {calls}, outside the door: {}",
        seen.len()
    );
    assert!(
        calls >= 5,
        "the handlers made store calls and the guard saw them ({calls})"
    );
    assert!(
        seen.is_empty(),
        "store calls made on a thread that polls a request, outside the door ({} of {calls}): {seen:#?}",
        seen.len()
    );
}
