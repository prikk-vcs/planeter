//! **The server proves its sandbox before it listens** (RFC 010 Amendment 3, B; IS-87). A deployment where `bwrap` cannot start its
//! program is found at start, by the operator, and not by the first person who asks for a page.
//!
//! What is run is `--version`, **through the command builder of the calls themselves**: the policy's own `prlimit`, `bwrap`, layout and
//! flags for prikk ([`prikk`]), and the fetcher's for curl (`planeter_core::CurlFetcher::self_check`). Bounded in time and output.

use std::ffi::OsStr;
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use crate::sandbox::{CallLimits, OutputLimit, Sandbox, run_command_capped};

/// Where an operator reads how to run planeter so that its sandbox works.
pub const DOCUMENT: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/docs/container.md");

/// The longest a check waits. A `--version` takes milliseconds.
pub const DEADLINE: Duration = Duration::from_secs(30);

/// The most a check reads of either pipe.
const OUTPUT: u64 = 64 * 1024;

/// The most of one line that a refusal repeats, in characters.
const LINE_MAX: usize = 300;

/// A sandbox that cannot run its program: which program, and what was said about it (one printable line).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxFault {
    pub program: &'static str,
    pub said: String,
}

impl std::fmt::Display for SandboxFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the sandbox cannot run `{}` ({}); what it needs is described in {DOCUMENT}",
            self.program, self.said
        )
    }
}

impl std::error::Error for SandboxFault {}

/// Run `command` (a sandboxed `--version` of `program`) to its end, within `deadline`; anything but success is the fault.
pub fn run(
    program: &'static str,
    command: Command,
    deadline: Duration,
) -> Result<(), SandboxFault> {
    let fault = |said: String| {
        Err(SandboxFault {
            program,
            said: printable(&said),
        })
    };
    let started = command.get_program().to_string_lossy().into_owned();
    let out = match run_command_capped(command, Some(deadline), OutputLimit::new(OUTPUT, OUTPUT)) {
        Ok(out) => out,
        Err(e) => return fault(format!("`{started}` cannot be started: {e}")),
    };
    if out.timed_out {
        return fault(format!("it did not finish in {} s", deadline.as_secs()));
    }
    if out.exceeded.is_some() {
        return fault(format!("it printed more than {OUTPUT} bytes"));
    }
    if out.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    match said.lines().find(|l| !l.trim().is_empty()) {
        Some(line) => fault(line.trim().to_owned()),
        None => fault(format!("it ended with {} and said nothing", out.status)),
    }
}

/// `prikk --version` through `sandbox`, exactly as a call is made: with a memory ceiling (so that `prlimit` is in front) and a
/// directory of its own as the repository, made for this and removed.
pub fn prikk(sandbox: &Sandbox, binary: &OsStr) -> Result<(), SandboxFault> {
    let dir = scratch().map_err(|e| SandboxFault {
        program: "prikk",
        said: printable(&format!(
            "no directory could be made under {} to check it in: {e}",
            std::env::temp_dir().display()
        )),
    })?;
    let command = sandbox.command_with(
        binary,
        &dir,
        &["--version"],
        CallLimits::data_ceiling(512 << 20),
    );
    let result = run("prikk", command, DEADLINE);
    // Empty: `--version` writes nothing. A failure to remove it costs an empty directory.
    let _ = std::fs::remove_dir(&dir);
    result
}

/// A new directory under the temporary directory, readable by this user only. Never one that was already there.
fn scratch() -> std::io::Result<PathBuf> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let dir =
        std::env::temp_dir().join(format!("planeter-selfcheck-{}-{nanos}", std::process::id()));
    std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
    Ok(dir)
}

/// One line for a terminal: control characters made visible, never obeyed, and no longer than [`LINE_MAX`] characters.
fn printable(text: &str) -> String {
    let mut out = String::new();
    for (n, c) in text.chars().enumerate() {
        if n == LINE_MAX {
            out.push('…');
            break;
        }
        if c.is_control() {
            out.push_str(&format!("\\u{{{:x}}}", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}
