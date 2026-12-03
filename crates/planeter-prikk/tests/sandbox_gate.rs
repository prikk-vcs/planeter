//! No test skips for want of the sandbox where it is required (RFC 010 Amendment 3, C). The first test runs this binary again with no
//! `bwrap` to be found, with the requirement and without it; the second holds every test file of the workspace to the one module that
//! decides. Nothing here needs `bwrap`, so nothing here skips.

#[path = "common/sandbox_gate.rs"]
mod sandbox_gate;

use std::path::{Path, PathBuf};
use std::process::Command;

const CHILD: &str = "SANDBOX_GATE_CHILD";
const NAME: &str = "where_the_sandbox_is_required_a_test_without_it_fails_and_does_not_skip";

#[test]
fn where_the_sandbox_is_required_a_test_without_it_fails_and_does_not_skip() {
    if std::env::var_os(CHILD).is_some() {
        // The child: a sandboxed test on a machine where nothing can be started. It reaches the end only by skipping.
        assert!(!sandbox_gate::sandbox_works());
        return;
    }
    let me = std::env::current_exe().unwrap();
    let run = |required: &str| {
        let out = Command::new(&me)
            .args(["--exact", NAME, "--nocapture"])
            .env(CHILD, "1")
            .env("PATH", "/nonexistent")
            .env(sandbox_gate::REQUIRE, required)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        (out.status.success(), said)
    };
    let (passed, said) = run("1");
    assert!(
        !passed,
        "it must fail where the sandbox is required: {said}"
    );
    assert!(said.contains("no test may skip"), "{said}");
    assert!(said.contains("cannot be started"), "{said}");
    let (passed, said) = run("");
    assert!(passed, "elsewhere it skips: {said}");
    assert!(
        said.contains("skipping: the sandbox cannot run here"),
        "{said}"
    );
    assert!(
        sandbox_gate::decide(Ok(()), true),
        "a sandbox that runs is not a failure"
    );
}

fn test_files() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(read) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in read.map(Result::unwrap) {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut out = Vec::new();
    for krate in std::fs::read_dir(crates).unwrap().map(Result::unwrap) {
        walk(&krate.path().join("tests"), &mut out);
    }
    out.sort();
    out
}

#[test]
fn no_test_file_decides_for_itself_whether_the_sandbox_works() {
    let files = test_files();
    assert!(
        files.len() > 100,
        "the walk found only {} files: it looks in the wrong place",
        files.len()
    );
    // Spelled in two halves, so that this file does not find itself.
    let own_probe = [
        ["Command::new(\"bw", "rap\")"].concat(),
        ["runs(\"bw", "rap\")"].concat(),
        ["fn bwrap", "_works"].concat(),
        ["fn sandbox", "_available"].concat(),
    ];
    let mut wrong = Vec::new();
    for path in files {
        let name = path.display().to_string();
        if name.ends_with("sandbox_gate.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for needle in &own_probe {
            if text.contains(needle.as_str()) {
                wrong.push(format!("{name}: {needle}"));
            }
        }
        if text.contains("fn sandbox_works") {
            wrong.push(format!("{name}: its own sandbox_works"));
        }
        // A skip that names the sandbox is only for a file that asks the gate: the gate is what refuses to let it happen in CI.
        let names_it = text.lines().any(|l| {
            let l = l.to_ascii_lowercase();
            l.contains("skipp")
                && l.contains('"')
                && ["bwrap", "bubblewrap", "sandbox"]
                    .iter()
                    .any(|w| l.contains(w))
        });
        if names_it && !text.contains("sandbox_gate::sandbox_works()") {
            wrong.push(format!(
                "{name}: skips for the sandbox without asking the gate"
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "ask `sandbox_gate::sandbox_works()` (planeter-prikk/tests/common/sandbox_gate.rs):\n{}",
        wrong.join("\n")
    );
}
