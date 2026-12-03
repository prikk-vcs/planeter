//! The sandbox's system layout is read from the host (RFC 010 Amendment 3, A; IS-87): fixture roots stand in for the layouts that
//! exist, and a source test holds both sandboxes to the one function. Nothing here runs `bwrap`, so nothing here skips.

use std::ffi::OsString;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use planeter_prikk::system_layout;

/// What a root holds under one of the four names.
enum Entry {
    Link(&'static str),
    Dir,
    File,
}

fn root(case: &str, entries: &[(&str, Entry)]) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("system-layout-{case}"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("usr/lib")).unwrap();
    for (name, entry) in entries {
        let at = root.join(name);
        match entry {
            Entry::Link(target) => symlink(target, &at).unwrap(),
            Entry::Dir => std::fs::create_dir(&at).unwrap(),
            Entry::File => std::fs::write(&at, b"").unwrap(),
        }
    }
    root
}

fn args(root: &Path) -> Vec<String> {
    system_layout(root)
        .into_iter()
        .map(|a| a.into_string().unwrap())
        .collect()
}

fn links(pairs: &[(&str, &str)]) -> Vec<String> {
    pairs
        .iter()
        .flat_map(|(target, name)| ["--symlink", target, name])
        .map(str::to_owned)
        .collect()
}

#[test]
fn debian_and_ubuntu_keep_the_loader_under_usr_lib64() {
    let r = root(
        "debian",
        &[
            ("lib", Entry::Link("usr/lib")),
            ("lib64", Entry::Link("usr/lib64")),
            ("bin", Entry::Link("usr/bin")),
            ("sbin", Entry::Link("usr/sbin")),
        ],
    );
    assert_eq!(
        args(&r),
        links(&[
            ("usr/lib", "/lib"),
            ("usr/lib64", "/lib64"),
            ("usr/bin", "/bin"),
            ("usr/sbin", "/sbin"),
        ])
    );
}

#[test]
fn an_arch_like_system_links_lib64_to_usr_lib() {
    let r = root(
        "arch",
        &[
            ("lib", Entry::Link("usr/lib")),
            ("lib64", Entry::Link("usr/lib")),
            ("bin", Entry::Link("usr/bin")),
            ("sbin", Entry::Link("usr/bin")),
        ],
    );
    assert_eq!(
        args(&r),
        links(&[
            ("usr/lib", "/lib"),
            ("usr/lib", "/lib64"),
            ("usr/bin", "/bin"),
            ("usr/bin", "/sbin"),
        ])
    );
}

#[test]
fn an_absolute_link_into_usr_is_recreated_with_its_own_text() {
    let r = root("absolute", &[("lib64", Entry::Link("/usr/lib64"))]);
    assert_eq!(args(&r), links(&[("/usr/lib64", "/lib64")]));
}

#[test]
fn without_a_merged_usr_the_real_directories_are_bound_read_only() {
    let r = root(
        "unmerged",
        &[
            ("lib", Entry::Dir),
            ("lib64", Entry::Dir),
            ("bin", Entry::Dir),
            ("sbin", Entry::Dir),
        ],
    );
    let want: Vec<String> = ["lib", "lib64", "bin", "sbin"]
        .iter()
        .flat_map(|n| {
            [
                "--ro-bind".to_owned(),
                r.join(n).to_str().unwrap().to_owned(),
                format!("/{n}"),
            ]
        })
        .collect();
    assert_eq!(args(&r), want);
}

#[test]
fn a_system_without_lib64_gets_none() {
    // arm64: the loader is `/lib/ld-linux-aarch64.so.1`.
    let r = root(
        "arm64",
        &[
            ("lib", Entry::Link("usr/lib")),
            ("bin", Entry::Link("usr/bin")),
            ("sbin", Entry::Link("usr/sbin")),
        ],
    );
    assert_eq!(
        args(&r),
        links(&[
            ("usr/lib", "/lib"),
            ("usr/bin", "/bin"),
            ("usr/sbin", "/sbin"),
        ])
    );
}

#[test]
fn a_link_that_leads_out_of_usr_and_a_plain_file_add_nothing() {
    for (case, target) in [
        ("elsewhere", "opt/lib64"),
        ("absolute-elsewhere", "/nix/store/lib64"),
        ("dot-dot", "usr/../etc"),
        ("usr-itself", "usr"),
        ("prefix-only", "usrx/lib"),
        ("climbs", "../usr/lib"),
    ] {
        let r = root(case, &[("lib64", Entry::Link(target))]);
        assert_eq!(args(&r), Vec::<String>::new(), "{target}");
    }
    let r = root("file", &[("lib64", Entry::File)]);
    assert_eq!(args(&r), Vec::<String>::new());
}

#[test]
fn a_root_with_nothing_adds_nothing_and_the_arguments_are_os_strings() {
    let r = root("empty", &[]);
    assert_eq!(system_layout(&r), Vec::<OsString>::new());
}

/// Every `.rs` file under `crates/<one crate>/<part>`.
fn sources(part: &str) -> Vec<PathBuf> {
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
        walk(&krate.path().join(part), &mut out);
    }
    out.sort();
    out
}

#[test]
fn no_other_source_file_links_a_system_directory_into_a_sandbox() {
    // The tests' own helpers had a copy of the list each, and so asked a different question than the sandbox answers.
    let mut all = sources("src");
    all.extend(sources("tests"));
    assert!(
        all.len() > 150,
        "the walk found only {} files: it looks in the wrong place",
        all.len()
    );
    let naming: Vec<String> = all
        .iter()
        .filter(|p| !p.ends_with("src/system_layout.rs") && !p.ends_with("tests/system_layout.rs"))
        .filter(|p| {
            std::fs::read_to_string(p)
                .unwrap()
                .contains(r#""--symlink""#)
        })
        .map(|p| p.display().to_string())
        .collect();
    assert_eq!(
        naming,
        Vec::<String>::new(),
        "a second copy of the layout: ask `planeter_prikk::system_layout`"
    );
    // And both sandboxes call it.
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for file in [
        "planeter-prikk/src/sandbox.rs",
        "planeter-core/src/fetch.rs",
    ] {
        assert!(
            std::fs::read_to_string(crates.join(file))
                .unwrap()
                .contains("system_layout(Path::new(\"/\"))"),
            "{file} does not read the host's layout"
        );
    }
}
