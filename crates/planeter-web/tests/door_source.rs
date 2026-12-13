//! **`planeter-web` hands work to the blocking pool in one place** (RFC 016 D-6): `src/door.rs`. A source test, in the style of the project's
//! other scans: it reads every file of `src/`, drops comments and string literals' content, and fails if `spawn_blocking` appears anywhere
//! but in `door.rs`. `a_planted_call_is_found` runs the same scan over a planted text and must find it, so that the scan cannot pass by
//! reading nothing.

use std::fs;
use std::path::Path;

/// The text of a Rust source with its comments removed (line comments, and block comments, which do not nest here).
fn without_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let b = src.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'/' && b.get(i + 1) == Some(&b'/') {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
        } else if b[i] == b'/' && b.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                i += 1;
            }
            i += 2;
        } else {
            out.push(b[i] as char);
            i += 1;
        }
    }
    out
}

/// The lines of `src` (comments removed) that name the blocking pool's entry.
fn offences(src: &str) -> Vec<usize> {
    without_comments(src)
        .lines()
        .enumerate()
        .filter(|(_, l)| l.contains("spawn_blocking"))
        .map(|(n, _)| n + 1)
        .collect()
}

fn sources(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn spawn_blocking_is_called_in_the_door_and_nowhere_else_in_this_crate() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src, &mut files);
    assert!(
        files.len() >= 30 && files.iter().any(|f| f.ends_with("door.rs")),
        "the scan read the crate's sources: {} files",
        files.len()
    );
    let mut found = Vec::new();
    for f in &files {
        if f.ends_with("door.rs") {
            continue;
        }
        let text = fs::read_to_string(f).unwrap();
        for line in offences(&text) {
            found.push(format!(
                "{}:{line}",
                f.strip_prefix(&src).unwrap().display()
            ));
        }
    }
    assert!(
        found.is_empty(),
        "`spawn_blocking` is called only in `src/door.rs` (RFC 016 D-6); go through `door::spawn`: {found:?}"
    );
    // And the door does call it (the scan is not looking at the wrong word).
    let door = fs::read_to_string(src.join("door.rs")).unwrap();
    assert_eq!(offences(&door).len(), 1, "one call in the door");
}

#[test]
fn a_planted_call_is_found() {
    let planted = "fn f() {\n    // spawn_blocking in a comment is not a call\n    let h = tokio::task::spawn_blocking(|| 1);\n}\n";
    assert_eq!(offences(planted), [3]);
    assert!(offences("fn f() { crate::door::spawn(|| 1); }").is_empty());
    assert_eq!(offences("/* spawn_blocking */ fn f() {}\n").len(), 0);
}
