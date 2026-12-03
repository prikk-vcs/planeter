//! **Which tests of a binary may run at once**, for the tests that assert that recovery ran by itself.
//!
//! A server recovers a flagged repository unattended only when every witness agrees, and one witness is the host's processes: a `prikk`
//! or `bwrap` that is not the server's own and may not be inspected stops the run (`processes_uninspected`). A sandbox of **another
//! test's** server that is just exiting reads so on a Linux runner, and the one unattended try at start is then spent (seen in CI run
//! 47129936643: the process named was another test's `bwrap`). So a test that asserts unattended recovery takes [`alone`], and every
//! other test of its binary takes [`shared`]: the host it asserts about then holds its own servers only. Binaries run one at a time.

use std::sync::{PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

static HOST: RwLock<()> = RwLock::new(());

/// Held by a test that may run beside others of its kind.
pub fn shared() -> RwLockReadGuard<'static, ()> {
    HOST.read().unwrap_or_else(PoisonError::into_inner)
}

/// Held by a test that asserts what the server's unattended recovery did: nothing else of this binary runs meanwhile.
pub fn alone() -> RwLockWriteGuard<'static, ()> {
    HOST.write().unwrap_or_else(PoisonError::into_inner)
}
