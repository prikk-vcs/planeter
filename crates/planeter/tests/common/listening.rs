//! **A server that does not listen says why** (IS-98). Where a test waits for a server's "listening" line and the server ends, or stays
//! silent, without it, the failure prints **the exit status and the end of what the server said**. Nothing is retried here.
//!
//! Shared by the test binaries that start a server (`#[path = "common/listening.rs"] mod listening;`, with `#[allow(dead_code)]` because
//! each file uses part of it). Its own test is `listening_failure.rs`.
//!
//! The server's stderr is read on a thread to its end, whatever happens, so that a running server never blocks on a full pipe or writes
//! into a closed one.

use std::collections::VecDeque;
use std::fmt;
use std::io::{BufRead, BufReader};
use std::process::{Child, ExitStatus};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The line the `planeter` server prints once it is bound.
pub const LISTENING: &str = "planeter listening on ";

/// How many of the last lines a failure shows.
pub const TAIL: usize = 40;

/// The line did not come.
pub struct NoLine {
    wanted: String,
    /// The exit status, or `None` for a server that was still running (it has been stopped since).
    status: Option<ExitStatus>,
    waited: Duration,
    /// The last [`TAIL`] lines, and how many lines there were.
    tail: Vec<String>,
    said: usize,
}

impl fmt::Display for NoLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the server did not say {:?}: ", self.wanted)?;
        match self.status {
            Some(status) => write!(f, "it ended ({status})")?,
            None => write!(f, "it was still running (stopped now)")?,
        }
        writeln!(f, " after {:.1} s", self.waited.as_secs_f64())?;
        write!(
            f,
            "the end of what it said (last {} of {} lines):",
            self.tail.len(),
            self.said
        )?;
        for line in &self.tail {
            write!(f, "\n  {line}")?;
        }
        Ok(())
    }
}

/// Wait up to `within` for a line of `child`'s stderr that starts with `wanted`. `each` sees every line, before and after that one, on the
/// reading thread (the handle returned joins it: it ends when the server's stderr does). A server that did not say the line is stopped.
pub fn try_wait_for(
    child: &mut Child,
    wanted: &str,
    within: Duration,
    mut each: impl FnMut(&str) + Send + 'static,
) -> Result<JoinHandle<()>, NoLine> {
    let stderr = child.stderr.take().expect("the server's stderr is piped");
    let tail = Arc::new(Mutex::new((VecDeque::new(), 0usize)));
    let (tx, rx) = channel();
    let (kept, prefix) = (Arc::clone(&tail), wanted.to_owned());
    let started = Instant::now();
    let reader = std::thread::spawn(move || {
        let mut found = false;
        for line in BufReader::new(stderr).split(b'\n').map_while(Result::ok) {
            let line = String::from_utf8_lossy(&line).into_owned();
            {
                let mut kept = kept.lock().unwrap();
                kept.0.push_back(line.clone());
                if kept.0.len() > TAIL {
                    kept.0.pop_front();
                }
                kept.1 += 1;
            }
            // before the waiter is woken: what `each` collects holds the wanted line when the wait returns
            each(&line);
            if !found && line.starts_with(&prefix) {
                found = true;
                let _ = tx.send(());
            }
        }
    });
    let failure = match rx.recv_timeout(within) {
        Ok(()) => return Ok(reader),
        Err(e) => e,
    };
    let waited = started.elapsed();
    // A pipe can close a moment before the process can be waited for.
    let grace = Instant::now()
        + match failure {
            RecvTimeoutError::Disconnected => Duration::from_secs(5),
            RecvTimeoutError::Timeout => Duration::ZERO,
        };
    let mut status = child.try_wait().ok().flatten();
    while status.is_none() && Instant::now() < grace {
        std::thread::sleep(Duration::from_millis(10));
        status = child.try_wait().ok().flatten();
    }
    if status.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let kept = tail.lock().unwrap();
    Err(NoLine {
        wanted: wanted.to_owned(),
        status,
        waited,
        tail: kept.0.iter().cloned().collect(),
        said: kept.1,
    })
}

/// [`try_wait_for`], failing the test with the reason.
#[track_caller]
pub fn wait_for(
    child: &mut Child,
    wanted: &str,
    within: Duration,
    each: impl FnMut(&str) + Send + 'static,
) -> JoinHandle<()> {
    match try_wait_for(child, wanted, within, each) {
        Ok(reader) => reader,
        Err(why) => panic!("{why}"),
    }
}

/// The lines up to and including the one that starts with `wanted`; fails the test with the reason if it does not come.
#[track_caller]
pub fn lines_up_to(child: &mut Child, wanted: &str, within: Duration) -> Vec<String> {
    let lines = Arc::new(Mutex::new(Vec::new()));
    let (sink, prefix) = (Arc::clone(&lines), wanted.to_owned());
    let mut complete = false;
    wait_for(child, wanted, within, move |line| {
        if !complete {
            complete = line.starts_with(&prefix);
            sink.lock().unwrap().push(line.to_owned());
        }
    });
    let lines = lines.lock().unwrap();
    lines.clone()
}
