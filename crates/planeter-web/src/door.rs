//! **The door** (RFC 016 D-6): the one place `planeter-web` hands work to the blocking pool.
//!
//! A store call blocks (a lock, a file, a statement), so a request handler never makes one on the thread that polls it: the work goes through
//! here, onto a thread of the blocking pool, and the handler awaits it. Every call of `tokio::task::spawn_blocking` in this crate is in this
//! file, and `tests/door_source.rs` fails if one appears anywhere else (a planted call turns it red). The work that used to be done *off* the
//! pool (a list of titles read on the handler's own thread; a guard that dropped on a runtime thread and wrote a delivery's state) goes through
//! the door as well.
//!
//! * [`spawn`] runs a job on the pool and returns its handle. The job is counted while it is in flight ([`in_flight`], [`drained`]).
//! * [`handoff`] is for work that nobody awaits (a drop that has something left to write): it goes through the door, or, when the runtime is
//!   shutting down or there is none, it is **done in place** (the start-up sweep finishes it if the process dies before).
//! * [`in_door`] says whether the calling thread is running a job of the door: the test guard (`tests/door_guard.rs`, through the engine's
//!   connection hook) fails a store call that is made on a runtime thread outside it.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use tokio::task::JoinHandle;

thread_local! {
    /// How many jobs of the door the current thread is inside (a job may be run in place inside another).
    static DEPTH: Cell<u32> = const { Cell::new(0) };
}

static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

/// Marks the thread as inside the door until dropped.
struct Inside;

impl Inside {
    fn enter() -> Self {
        DEPTH.with(|d| d.set(d.get() + 1));
        Inside
    }
}

impl Drop for Inside {
    fn drop(&mut self) {
        DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
    }
}

/// Counts a job from the moment it is handed over until it ends **or is dropped without running** (a pool that is shut down).
struct Counted;

impl Counted {
    fn start() -> Self {
        IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
        Counted
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Run `job` on the blocking pool. The one `spawn_blocking` of this crate.
pub fn spawn<T, F>(job: F) -> JoinHandle<T>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    let counted = Counted::start();
    tokio::task::spawn_blocking(move || {
        let _counted = counted;
        let _inside = Inside::enter();
        job()
    })
}

/// Whether the calling thread is inside a job of the door.
pub fn in_door() -> bool {
    DEPTH.with(|d| d.get() > 0)
}

/// How many jobs of the door are in flight (handed over and not yet ended).
pub fn in_flight() -> usize {
    IN_FLIGHT.load(Ordering::SeqCst)
}

/// Say that the process is shutting down: from now on a [`handoff`] is done in place (a job handed to a pool that is closing may never run).
pub fn begin_shutdown() {
    SHUTTING_DOWN.store(true, Ordering::SeqCst);
}

/// Wait until no job of the door is in flight, for at most `longest`; whether that happened. (Shutdown: the last write, the clearing of this
/// process's lease records, is made after the work in flight has ended.)
pub async fn drained(longest: Duration) -> bool {
    let until = Instant::now() + longest;
    while in_flight() > 0 {
        if Instant::now() >= until {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    true
}

/// Hand `job` to the door **without waiting for it** (the work a drop has left to do). With no runtime, or once [`begin_shutdown`] was
/// called, the job is done here and now (and counts as inside the door while it runs).
pub fn handoff(job: Box<dyn FnOnce() + Send + 'static>) {
    if SHUTTING_DOWN.load(Ordering::SeqCst) || tokio::runtime::Handle::try_current().is_err() {
        let _inside = Inside::enter();
        job();
    } else {
        drop(spawn(job));
    }
}
