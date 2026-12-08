//! IS-111: the workspace has **one** `unsafe` block, in `planeter-store/src/space.rs` (one call, to ask the filesystem for its free room).
//! A second one anywhere fails the build, and every other crate root still forbids it.

use std::path::{Path, PathBuf};

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("the workspace root")
        .to_path_buf()
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The places where the keyword `unsafe` opens something: a block, a function, an impl, a trait, an extern block. A comment, a string or the
/// name `unsafe_code` is not one.
fn unsafe_openings(source: &str) -> usize {
    let mut found = 0;
    for line in source.lines() {
        let code = line.split("//").next().unwrap_or("");
        let mut rest = code;
        while let Some(at) = rest.find("unsafe") {
            let before = rest[..at].chars().next_back();
            let after = &rest[at + "unsafe".len()..];
            let alone = !before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '"')
                && !after.starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '"');
            let next = after.trim_start();
            if alone
                && ["{", "fn ", "impl", "trait", "extern"]
                    .iter()
                    .any(|w| next.starts_with(w))
            {
                found += 1;
            }
            rest = after;
        }
    }
    found
}

#[test]
fn there_is_one_unsafe_block_in_the_workspace_and_it_is_in_the_store_space_module() {
    let mut files = Vec::new();
    for crate_dir in std::fs::read_dir(workspace().join("crates")).unwrap() {
        let src = crate_dir.unwrap().path().join("src");
        if src.is_dir() {
            sources(&src, &mut files);
        }
    }
    assert!(files.len() > 50, "the scan found {} files", files.len());
    let allowed = workspace().join("crates/planeter-store/src/space.rs");
    for file in &files {
        let n = unsafe_openings(&std::fs::read_to_string(file).unwrap());
        if *file == allowed {
            assert_eq!(n, 1, "{} holds exactly one `unsafe`", file.display());
        } else {
            assert_eq!(n, 0, "`unsafe` in {}", file.display());
        }
    }
}

#[test]
fn every_crate_root_but_the_stores_still_forbids_unsafe_code_and_the_stores_denies_it() {
    let mut roots = 0;
    for crate_dir in std::fs::read_dir(workspace().join("crates")).unwrap() {
        let dir = crate_dir.unwrap().path();
        for root in ["lib.rs", "main.rs"] {
            let file = dir.join("src").join(root);
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            roots += 1;
            let wanted = if dir.ends_with("planeter-store") {
                "#![deny(unsafe_code)]"
            } else {
                "#![forbid(unsafe_code)]"
            };
            assert!(text.contains(wanted), "{} lacks {wanted}", file.display());
        }
    }
    assert!(roots >= 12, "{roots} crate roots found");
}
