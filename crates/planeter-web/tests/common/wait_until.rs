//! The test's side of a held moment (IS-72: a transient state is held, never caught by timing): wait until the held code says it is in. The guard
//! is the limit of a broken test, not a time the test depends on.

#![allow(dead_code)]

use std::time::{Duration, Instant};

pub async fn wait_until(guard: Duration, what: &str, ready: impl Fn() -> bool) {
    let end = Instant::now() + guard;
    while !ready() {
        assert!(Instant::now() < end, "{what}: not reached within {guard:?}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}
