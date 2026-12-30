//! A repository keeps its format (prikk 0.61.0 to 0.63.0; ledger PK-98 to PK-101; the 0.12.0 packages `prikk-0-62-0-floor` and `prikk-0-63-0-floor`).
//!
//! Stand-in prikk programs, so that the argv the driver builds and what it does with `format show`'s answers are shown on any machine (the CI
//! runner included): `init` always names the format; a new repository takes [`NEW_REPOSITORY_FORMAT`] whatever prikk's own default is (the stand-in
//! makes a format **11** when it is not asked, as a later prikk may); `format show` is read as `format-show-v1` and nothing else; and no
//! source of the workspace runs `prikk format upgrade`. The real prikk's behaviour is in `crates/planeter-transport/tests/delivery_format.rs`.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use planeter_prikk::cli::CliPrikkRepo;
use planeter_prikk::{NEW_REPOSITORY_FORMAT, PrikkError, RepositoryFormat, Sandbox};

/// A stand-in prikk: `--version` says the floor; `init . [--repository-format N]` writes the format into `.prikk/FORMAT` (**11 when it is not
/// asked**: the default a later prikk may have, and not what planeter names); `format show` prints `show` (a whole JSON document, or empty) and exits `show_exit`.
fn stand_in(name: &str, show: &str, show_exit: i32) -> (PathBuf, PathBuf, PathBuf) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("repository-format-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("repo")).unwrap();
    let log = dir.join("argv.log");
    let bin = dir.join("prikk");
    let script = format!(
        r#"#!/bin/sh
if [ "$1" = --version ]; then echo 'prikk 0.71.0'; exit 0; fi
echo "$*" >> {log}
if [ "$1" = init ]; then
  n=11
  if [ "$3" = --repository-format ]; then n="$4"; fi
  mkdir -p .prikk && echo "$n" > .prikk/FORMAT
  exit 0
fi
if [ "$1 $2" = "format show" ]; then
  cat <<'DOC'
{show}
DOC
  exit {show_exit}
fi
exit 0
"#,
        log = log.display()
    );
    std::fs::write(&bin, script).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    for _ in 0..200 {
        match std::process::Command::new(&bin).arg("--version").output() {
            Err(e) if e.raw_os_error() == Some(26) => {
                std::thread::sleep(std::time::Duration::from_millis(10))
            }
            _ => break,
        }
    }
    (dir.join("repo"), bin, log)
}

fn driver(repo: PathBuf, bin: PathBuf) -> CliPrikkRepo {
    CliPrikkRepo::with_binary(repo, bin).with_sandbox(Sandbox::Unconfined)
}

fn marker(repo: &Path) -> String {
    std::fs::read_to_string(repo.join(".prikk/FORMAT"))
        .unwrap()
        .trim()
        .to_owned()
}

#[test]
fn the_format_of_a_new_repository_is_the_named_one_whatever_prikks_default_is() {
    let (repo, bin, log) = stand_in("new", "", 0);
    driver(repo.clone(), bin)
        .init_configured(NEW_REPOSITORY_FORMAT)
        .unwrap();
    // the stand-in makes 11 when it is not asked: it was asked, and it was asked for 10
    assert_eq!(marker(&repo), "10");
    assert_eq!(
        std::fs::read_to_string(log).unwrap().trim(),
        "init . --repository-format 10"
    );
    assert_eq!(NEW_REPOSITORY_FORMAT.number(), 10);
}

#[test]
fn init_always_names_the_format_and_never_leaves_it_to_prikk() {
    for (format, want) in [
        (RepositoryFormat::V8, "8"),
        (RepositoryFormat::V9, "9"),
        (RepositoryFormat::V10, "10"),
    ] {
        let (repo, bin, log) = stand_in(&format!("named-{want}"), "", 0);
        driver(repo.clone(), bin).init_configured(format).unwrap();
        assert_eq!(marker(&repo), want);
        assert_eq!(
            std::fs::read_to_string(log).unwrap().trim(),
            format!("init . --repository-format {want}")
        );
    }
}

#[test]
fn format_show_is_read_as_format_show_v1() {
    let doc = r#"{"schema_version": "format-show-v1", "format": 8, "current": 9}"#;
    let (repo, bin, log) = stand_in("show-ok", doc, 0);
    assert_eq!(driver(repo, bin).format_show().unwrap(), 8);
    assert_eq!(
        std::fs::read_to_string(log).unwrap().trim(),
        "format show --format json"
    );
    // a format planeter makes nothing at is still *read*: the caller decides (`RepositoryFormat::from_number`)
    let doc = r#"{"schema_version":"format-show-v1","format":11,"current":11}"#;
    let (repo, bin, _) = stand_in("show-11", doc, 0);
    let n = driver(repo, bin).format_show().unwrap();
    assert_eq!(n, 11);
    assert_eq!(RepositoryFormat::from_number(n), None);
    assert_eq!(RepositoryFormat::from_number(8), Some(RepositoryFormat::V8));
    assert_eq!(RepositoryFormat::from_number(9), Some(RepositoryFormat::V9));
    assert_eq!(
        RepositoryFormat::from_number(10),
        Some(RepositoryFormat::V10)
    );
    for other in [0, 7, 11, 12] {
        assert_eq!(RepositoryFormat::from_number(other), None, "{other}");
    }
}

#[test]
fn format_show_refuses_another_schema_and_a_document_it_cannot_read() {
    for (name, doc) in [
        (
            "v2",
            r#"{"schema_version":"format-show-v2","format":9,"current":9}"#,
        ),
        ("no-schema", r#"{"format":9,"current":9}"#),
        (
            "no-format",
            r#"{"schema_version":"format-show-v1","current":9}"#,
        ),
        (
            "text-format",
            r#"{"schema_version":"format-show-v1","format":"9","current":9}"#,
        ),
        ("prose", "repository format: 9"),
        ("empty", ""),
    ] {
        let (repo, bin, _) = stand_in(&format!("show-bad-{name}"), doc, 0);
        let err = driver(repo, bin).format_show().unwrap_err();
        assert!(matches!(err, PrikkError::Parse(_)), "{name}: {err:?}");
    }
}

#[test]
fn a_format_show_that_fails_is_a_command_failure_and_not_a_format() {
    let doc =
        r#"{"schema_version":"refusal-v1","refusal":"not-a-repository","message":"no repository"}"#;
    let (repo, bin, _) = stand_in("show-refused", doc, 1);
    let err = driver(repo, bin).format_show().unwrap_err();
    assert!(
        matches!(err, PrikkError::Command { code: Some(1), .. }),
        "{err:?}"
    );
}

/// The source of the workspace, without the tests.
fn sources() -> Vec<(PathBuf, String)> {
    fn walk(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&p).unwrap();
                out.push((p, text));
            }
        }
    }
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut out = Vec::new();
    for c in std::fs::read_dir(&crates).unwrap().flatten() {
        let src = c.path().join("src");
        if src.is_dir() {
            walk(&src, &mut out);
        }
    }
    out
}

/// The lines of `text` (outside a `//` comment) that name `"upgrade"` as a string, **but** the one legitimate line: `planeter operator database upgrade`
/// (RFC 016 Amendment 3, S-4) is the operator's own command, and its parser compares the word the person typed, exactly
/// `|| line.words[1] != "upgrade"`, **in `crates/planeter/src/operator_database.rs`** (a file that spawns no process: `the_upgrade_command_spawns_no_process`).
/// An exact-line match in one file: a second `"upgrade"` there (an argv for prikk, say) and the same line in any other file are findings.
fn upgrade_findings(path: &Path, text: &str) -> Vec<String> {
    text.lines()
        .enumerate()
        .filter(|(_, l)| {
            let code = l.split("//").next().unwrap_or("");
            let operators_own_word = path.ends_with("planeter/src/operator_database.rs")
                && code.trim() == "|| line.words[1] != \"upgrade\"";
            !operators_own_word && code.contains("\"upgrade\"")
        })
        .map(|(i, l)| format!("{}:{}: {}", path.display(), i + 1, l.trim()))
        .collect()
}

/// **planeter never runs `prikk format upgrade`** (RFC 013 addendum): it is the operator's act on a stopped server. No source builds the word.
#[test]
fn no_source_of_the_workspace_runs_format_upgrade() {
    let found: Vec<String> = sources()
        .iter()
        .flat_map(|(p, t)| upgrade_findings(p, t))
        .collect();
    assert!(found.is_empty(), "{found:#?}");
    // the scan sees a planted one
    assert_eq!(
        upgrade_findings(
            Path::new("x.rs"),
            "    repo.run(&[\"format\", \"upgrade\"])?;\n    // \"upgrade\" in a comment\n"
        )
        .len(),
        1
    );
}

/// The exemption is **one exact line in one file**: the operator command's own parser line is no finding there; a second `"upgrade"` in that file
/// (a real argv for prikk, on one line or on several), the same line in any other file, and a changed line are findings.
#[test]
fn the_exemption_for_the_operators_own_upgrade_word_is_one_exact_line_in_one_file() {
    let ours = Path::new("crates/planeter/src/operator_database.rs");
    let the_line = "        || line.words[1] != \"upgrade\"\n";
    assert!(upgrade_findings(ours, the_line).is_empty());
    for planted in [
        "    repo.run(&[\"format\", \"upgrade\"])?;\n",
        "    let argv = [\n        \"format\",\n        \"upgrade\",\n    ];\n",
        "        || line.words[2] != \"upgrade\"\n",
    ] {
        let found = upgrade_findings(ours, &format!("{the_line}{planted}"));
        assert!(!found.is_empty(), "{planted:?}");
        assert!(found.iter().all(|f| !f.contains(":1:")), "{found:?}");
    }
    assert_eq!(
        upgrade_findings(Path::new("crates/planeter-prikk/src/cli.rs"), the_line).len(),
        1
    );
    assert_eq!(
        upgrade_findings(Path::new("crates/planeter/src/operator.rs"), the_line).len(),
        1
    );
}

/// What makes the exemption safe: **the upgrade command's file runs no process at all.** It names no `Command`, no `CliPrikkRepo` and no `run(&[` (outside
/// comments); the scan that finds them sees a planted one.
fn spawns(text: &str) -> Vec<&'static str> {
    let code: String = text
        .lines()
        .map(|l| l.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");
    ["Command", "CliPrikkRepo", "run(&["]
        .into_iter()
        .filter(|n| code.contains(n))
        .collect()
}

#[test]
fn the_upgrade_command_spawns_no_process() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../planeter/src/operator_database.rs");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.contains("|| line.words[1] != \"upgrade\""),
        "the exempted line is not there: the exemption is stale"
    );
    assert_eq!(spawns(&text), Vec::<&str>::new(), "{}", path.display());
    for planted in [
        "    let out = std::process::Command::new(\"prikk\");\n",
        "    let r = CliPrikkRepo::new(p);\n",
        "    repo.run(&[\"format\", \"x\"])?;\n",
    ] {
        assert_eq!(spawns(planted).len(), 1, "{planted:?}");
    }
    assert!(spawns("    // a Command in a comment\n").is_empty());
}

/// The one place that builds an `init` argv for what a **server** hosts is the driver, and it names the format: no source of the server runs `init` with
/// a bare `"."`. (`planeter-client` makes a person's own working copy on the person's own machine with the person's own prikk, whose default is theirs;
/// it never touches a hosted repository, and its clone and fetch are not in this scan.)
#[test]
fn no_source_of_the_workspace_runs_init_without_a_format() {
    let bare = |text: &str| {
        text.lines()
            .filter(|l| {
                l.split("//")
                    .next()
                    .unwrap_or("")
                    .contains("[\"init\", \".\"]")
            })
            .count()
    };
    let found: Vec<String> = sources()
        .iter()
        .filter(|(p, t)| !p.components().any(|c| c.as_os_str() == "planeter-client") && bare(t) > 0)
        .map(|(p, _)| p.display().to_string())
        .collect();
    assert!(found.is_empty(), "{found:#?}");
    assert_eq!(bare("    run(&[\"init\", \".\"]);\n"), 1);
}
