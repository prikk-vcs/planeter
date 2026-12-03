//! **The one place where a test decides whether it may skip for want of the sandbox** (RFC 010 Amendment 3, C; IS-87). Shared by the
//! test binaries of several crates with `#[path]`.
//!
//! A test that goes through `bwrap` asks [`sandbox_works`]. Where the sandbox cannot run, a developer's machine skips and says why; in
//! CI, which sets [`REQUIRE`], the test **fails** with the same reason. The sandboxed tests skipped on CI for as long as its runner had no
//! `bwrap`, and so nobody learned that on Debian and Ubuntu neither `prikk` nor `curl` started. `tests/sandbox_gate.rs` of this crate
//! shows the failure, and holds every test file to this module.

#![allow(dead_code)]

use std::ffi::OsStr;
use std::path::Path;

use planeter_prikk::Sandbox;
use planeter_prikk::sandbox::CallLimits;

/// Set (to anything but nothing) where no test may skip for want of the sandbox.
pub const REQUIRE: &str = "PLANETER_REQUIRE_SANDBOX";

/// Does the **production** sandbox run a program here? The default policy, with a memory ceiling so that `prlimit` is in front, as in a
/// call of the server's: the layout, the flags and the programs are the ones the server uses, not a copy of them.
pub fn probe() -> Result<(), String> {
    let out = Sandbox::default()
        .run(
            OsStr::new("/usr/bin/true"),
            Path::new(env!("CARGO_TARGET_TMPDIR")),
            &[],
            CallLimits::data_ceiling(512 << 20),
        )
        .map_err(|e| format!("prlimit or bwrap cannot be started: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    Err(format!(
        "{}: {}",
        out.status,
        said.lines().next().unwrap_or("nothing on stderr")
    ))
}

/// `true`: go on. `false`: the caller skips, and the reason has been said. Where [`REQUIRE`] is set there is no `false`: it panics.
pub fn sandbox_works() -> bool {
    decide(
        probe(),
        std::env::var_os(REQUIRE).is_some_and(|v| !v.is_empty()),
    )
}

/// What [`sandbox_works`] does with what the probe found.
pub fn decide(found: Result<(), String>, required: bool) -> bool {
    match found {
        Ok(()) => true,
        Err(why) if required => {
            panic!(
                "{REQUIRE} is set, so no test may skip for want of the sandbox, and it cannot run here: {why}"
            )
        }
        Err(why) => {
            eprintln!("skipping: the sandbox cannot run here: {why}");
            false
        }
    }
}
