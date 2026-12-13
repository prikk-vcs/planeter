#![forbid(unsafe_code)]
//! `planeter-pin-check` — the build-chain pin gate (RFC 010 D-5, threat model C-5d / C-11 / INV-7).
//!
//! It fails on any reference that a third party can move under us:
//!
//! - a workflow `uses:` that is not `owner/repo[/path]@<40-hex commit SHA>` (a local `./` action is
//!   allowed; `docker://` must carry `@sha256:`);
//! - a workflow `image:` without `@sha256:`;
//! - a Dockerfile `FROM` without `@sha256:<64 hex>` (`scratch` and an earlier stage's alias are fine);
//! - a toolchain named by channel (`stable`, `beta`, `nightly`, `latest`) rather than by `X.Y.Z`: the
//!   `toolchain:` input, the version argument of a `rustup toolchain install` / `rustup default` /
//!   `rustup install` / `rustup update` / `rustup override set` command line, or the `channel` of a
//!   `rust-toolchain` file;
//! - toolchain versions (the `toolchain:` input or the `rustup` command's argument) that are not one and the
//!   same version across the workflows (CI and release must build with one compiler, RFC 010 D-5);
//! - the one named exception to "one compiler": a job whose id is `msrv` builds with the workspace's
//!   declared minimum, so its `toolchain:` must equal `rust-version` in the root `Cargo.toml` (as
//!   `X.Y.Z`; `1.88` means `1.88.0`), and that job must exist whenever `rust-version` is declared (IS-32);
//! - a runner image named by a moving label: any `runs-on` or matrix `os` value ending in `-latest`;
//! - a workflow `uses:` whose owner is not `actions` (RFC 010 D-11: the release chain trusts GitHub-owned
//!   actions only; everything else is a shell step in the repository);
//! - an image the workflow runs or builds with that is not referenced by `sha256:` digest: a `docker run` or
//!   `docker pull` line without one, and a `docker buildx create` step without `image=<ref>@sha256:<64 hex>`
//!   in its `--driver-opt` (the BuildKit image of a `docker-container` builder);
//! - a registry credential on a command line: a `docker login` step without `--password-stdin` or with
//!   `--password`/`-p`, a `docker login` that runs outside a tag push or a rehearsal, and a `secrets.*` /
//!   `github.token` expression anywhere in a `run:` script (it belongs in `env:` or `with:`);
//! - a release path that can reach the real image from a rehearsal (RFC 010 D-10, "the rehearsal cannot
//!   reach the real package, structurally"): a workflow step that names the real image
//!   `ghcr.io/prikk-vcs/planeter` (not `-rehearsal`) without `github.event_name == 'push'` in its (or its
//!   job's) `if`; a step that names both the real image and the rehearsal package; a step that names the
//!   rehearsal package without `inputs.mode == 'rehearsal'`, or a rehearsal-conditioned step that can also
//!   run on a tag push (`github.event_name == 'push'` or `||` in its condition); a rehearsal-conditioned
//!   step that pushes to anything but the rehearsal package; and a rehearsal-conditioned step that names a
//!   release, tag or crates.io command;
//! - an image that is pushed or attested before it has been run (D-51): a step that pushes an image or attests
//!   one (`ghcr.io` in a push, an `actions/attest` of an image) must be preceded, in its job or in a job it
//!   `needs`, by a step that **runs the image the job built** (its own entrypoint) (`docker run … "${IMAGE_ID}"`, the id read from the
//!   build's `--iidfile` and checked to be `sha256:<64 hex>` in the same step) and by a step that runs
//!   `planeter-glibc-check`. A `docker run` of that locally built image id is the one `docker run` that needs no
//!   `@sha256:` in its line;
//! - a release workflow that can give the image's gate other options (IS-93): `release.yml` names `GATE_FLAGS` or
//!   `CONTAINER_ENGINE`, which `tools/image-gate/run.sh` reads, anywhere (a workflow, job or step `env`, a command line, a line
//!   written to `$GITHUB_ENV`, a comment), so that the gate runs with the options a person is told to use and no others;
//! - a pushed image that was not checked to be the image that was run (D-51, identity): in a job that pushes an image **by digest**
//!   (`push-by-digest` to `ghcr.io`), a step that runs `planeter-image-identity … same` must come after each such push and before the
//!   next push or the upload of the digest (`actions/upload-artifact`), so the digest is not handed on unchecked;
//! - a gate tool that is not pinned (IS-58): the tools that gate every push and every release are installed with a **closed** form,
//!   `cargo install cargo-deny --version X.Y.Z --locked` and `cargo install cargo-audit --version A.B.C --locked` (one crate per
//!   command; an exact `X.Y.Z`, no range, `^`, `~`, `*`, `=` or `latest`; `--locked`; no other flag). Any other `cargo install` in a workflow
//!   fails (there is none: the list is closed, as the others are), and the three workflows must name **the same** version of each tool. A
//!   tool update is a reviewed change at the pins review of each release (`docs/RELEASING.md`, step 5), because an update that is
//!   loud (a gate goes red) is safe and one that is silent (a changed verdict) is exactly what the gate exists to prevent.
//!
//! - a pipe from `docker` into `head` in a step whose shell has `pipefail` (IS-67): `docker run … | head -n 1` under `set -o pipefail` (or an explicit
//!   `shell: bash`, which runs with `-eo pipefail`) fails the step by a broken pipe when `docker` still has output to write after `head`
//!   has read its line, and it does so at random (the 0.8.0 tag run's arm64 glibc step). The output is read **whole**, then the first line is taken
//!   from the variable.
//!
//! - a member manifest that declares a dependency's source or version itself (IS-89): any `Cargo.toml` but the root's whose dependency entry, in any
//!   kind of table (`dependencies`, `dev-dependencies`, `build-dependencies`, each also under `target.<cfg>`), has a `version`, a `path` or a `git`
//!   of its own, in whatever TOML form it is written. A dependency is declared once, in the root's `[workspace.dependencies]`, and a member says
//!   `workspace = true`.
//!
//! - a prikk binary that is not checked against the tree's own value (IS-102). `prikk.sha256`, at the root, holds the expected SHA-256 of every
//!   prikk archive a workflow or a Dockerfile downloads, and says for which version (`# prikk X.Y.Z`). It fails on: any mention of
//!   `prikk-vcs/prikk` that is not `curl` of a release archive of `${PRIKK_VERSION}`; a download whose step (or `RUN`) does not then check it in
//!   the one closed form, `want="$(… grep -F "  <archive>" …prikk.sha256)"` followed by `echo "$want" | sha256sum -c -` (or `shasum -a 256 -c -`),
//!   under `set -e`, without `||`, before anything is unpacked; an archive (each `T=` target, with its `EXT=`) with no value in the list; and a
//!   list made for another version than the `PRIKK_VERSION` of any workflow or Dockerfile.
//!
//! - an internal crate whose `version` in the root's `[workspace.dependencies]` is not `[workspace.package]`'s (IS-103): a release changes both,
//!   and a forgotten one would still resolve and be published asking for the older version.
//!
//! It has no allow-list. It reads text only, so it understands the shapes this repository uses, and
//! says so: `cargo install` is read only in the closed form above, and the tools' own dependencies are
//! covered by `--locked` (the tool's own `Cargo.lock`), not by this check.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// One mutable reference.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    /// Repository-relative path, `/`-separated.
    pub file: String,
    pub line: usize,
    pub message: String,
}

/// Everything found under a root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub files_scanned: usize,
    pub findings: Vec<Finding>,
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for x in &self.findings {
            writeln!(f, "{}:{}: {}", x.file, x.line, x.message)?;
        }
        if self.findings.is_empty() {
            writeln!(
                f,
                "pin-check: OK — no mutable reference in {} file(s)",
                self.files_scanned
            )
        } else {
            writeln!(
                f,
                "pin-check: FAILED — {} mutable reference(s) in {} file(s) scanned",
                self.findings.len(),
                self.files_scanned
            )
        }
    }
}

/// Scan `root` for workflows, Dockerfiles, toolchain files and manifests, and `prikk.sha256`.
pub fn check(root: &Path) -> io::Result<Report> {
    if !root.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("{} is not a directory", root.display()),
        ));
    }
    let mut files = Vec::new();
    walk(root, root, &mut files)?;
    files.sort();

    let mut report = Report {
        files_scanned: 0,
        findings: Vec::new(),
    };
    let mut workflows: Vec<PathBuf> = Vec::new();
    let mut dockerfiles: Vec<PathBuf> = Vec::new();
    for rel in files {
        let name = rel.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let rel_str = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        let is_workflow = rel_str.starts_with(".github/workflows/")
            && (name.ends_with(".yml") || name.ends_with(".yaml"));
        let is_docker = name == "Dockerfile"
            || name.starts_with("Dockerfile.")
            || name.ends_with(".Dockerfile");
        let is_toolchain = name == "rust-toolchain" || name == "rust-toolchain.toml";
        // every manifest but the workspace's own
        let is_member = name == "Cargo.toml" && rel_str != "Cargo.toml";
        let is_root_manifest = rel_str == "Cargo.toml";
        if !(is_workflow || is_docker || is_toolchain || is_member || is_root_manifest) {
            continue;
        }
        let text = fs::read_to_string(root.join(&rel))?;
        report.files_scanned += 1;
        if is_workflow {
            workflows.push(rel.clone());
        }
        if is_docker {
            dockerfiles.push(rel.clone());
        }
        let found = if is_workflow {
            let mut hits = scan_workflow(&text);
            hits.extend(scan_release_paths(&text));
            hits.extend(scan_image_gate(&text));
            if matches!(name, "release.yml" | "release.yaml") {
                hits.extend(scan_image_gate_options(&text));
            }
            hits.extend(scan_image_identity(&text));
            hits.extend(scan_pipes(&text));
            hits.extend(
                parse_tool_installs(&text)
                    .into_iter()
                    .filter_map(|(n, r)| r.err().map(|m| (n, m))),
            );
            hits
        } else if is_docker {
            scan_dockerfile(&text)
        } else if is_member {
            scan_member_manifest(&text)
        } else if is_root_manifest {
            scan_root_manifest(&text)
        } else {
            scan_toolchain_file(&text)
        };
        report
            .findings
            .extend(found.into_iter().map(|(line, message)| Finding {
                file: rel_str.clone(),
                line,
                message,
            }));
    }
    report
        .findings
        .extend(toolchain_disagreements(root, &workflows)?);
    report
        .findings
        .extend(tool_version_disagreements(root, &workflows)?);
    report
        .findings
        .extend(prikk_pins(root, &workflows, &dockerfiles)?);
    report.findings.sort();
    Ok(report)
}

/// The tables that declare dependencies (the underscore spellings are cargo's older ones).
const DEPENDENCY_TABLES: [&str; 5] = [
    "dependencies",
    "dev-dependencies",
    "build-dependencies",
    "dev_dependencies",
    "build_dependencies",
];

/// The keys of a dependency entry that name its source or version: the root's to say (IS-89).
const SOURCE_KEYS: [&str; 3] = ["version", "path", "git"];

/// The statements of a TOML document as `(first line, text)`: comments removed, and a value that runs over lines (an array, an inline table, a
/// multi-line string) kept in one statement.
fn toml_statements(text: &str) -> Vec<(usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut current = String::new();
    let (mut line, mut start, mut depth) = (1usize, 1usize, 0i32);
    // inside a string: its quote character, and whether it is a triple-quoted one
    let mut quote: Option<(char, bool)> = None;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let triple = |q: char| {
            chars
                .get(i..i + 3)
                .is_some_and(|s| s.iter().all(|&x| x == q))
        };
        if current.trim().is_empty() {
            start = line;
        }
        let mut taken = 1;
        match quote {
            Some((q, long)) => {
                current.push(c);
                if c == '\\' && q == '"' {
                    if let Some(&next) = chars.get(i + 1) {
                        current.push(next);
                        line += usize::from(next == '\n');
                        taken = 2;
                    }
                } else if long && triple(q) {
                    current.push(q);
                    current.push(q);
                    quote = None;
                    taken = 3;
                } else if !long && c == q {
                    quote = None;
                }
            }
            None => match c {
                '#' => {
                    while chars.get(i + taken).is_some_and(|&x| x != '\n') {
                        taken += 1;
                    }
                }
                '"' | '\'' => {
                    let long = triple(c);
                    quote = Some((c, long));
                    taken = if long { 3 } else { 1 };
                    current.extend(std::iter::repeat_n(c, taken));
                }
                '\n' if depth <= 0 => {
                    if !current.trim().is_empty() {
                        out.push((start, current.trim().to_owned()));
                    }
                    current.clear();
                    depth = 0;
                }
                _ => {
                    depth += i32::from(matches!(c, '[' | '{')) - i32::from(matches!(c, ']' | '}'));
                    current.push(c);
                }
            },
        }
        line += usize::from(c == '\n');
        i += taken;
    }
    if !current.trim().is_empty() {
        out.push((start, current.trim().to_owned()));
    }
    out
}

/// `text` split at every `separator` that is not inside a string, a bracket or a brace.
fn split_outside(text: &str, separator: char) -> Vec<&str> {
    let (mut out, mut from, mut depth, mut quote) = (Vec::new(), 0, 0i32, None);
    for (i, c) in text.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '[' || c == '{' => depth += 1,
            None if c == ']' || c == '}' => depth -= 1,
            None if c == separator && depth == 0 => {
                out.push(&text[from..i]);
                from = i + c.len_utf8();
            }
            None => {}
        }
    }
    out.push(&text[from..]);
    out
}

/// A dotted key as its parts, unquoted (`target.'cfg(unix)'.dependencies` is three).
fn key_path(key: &str) -> Vec<String> {
    split_outside(key, '.')
        .into_iter()
        .map(|part| part.trim().trim_matches(['"', '\'']).to_owned())
        .collect()
}

/// Every value that `key = value` under `table` sets, by its full key path: an inline table is read key by key.
fn toml_leaves(table: &[String], assignment: &str, out: &mut Vec<(Vec<String>, String)>) {
    let parts = split_outside(assignment, '=');
    let Some((key, rest)) = parts.split_first() else {
        return;
    };
    if rest.is_empty() {
        return;
    }
    let mut path = table.to_vec();
    path.extend(key_path(key));
    let value = rest.join("=");
    let value = value.trim();
    match value.strip_prefix('{').and_then(|v| v.strip_suffix('}')) {
        Some(inner) => {
            for item in split_outside(inner, ',') {
                toml_leaves(&path, item, out);
            }
        }
        None => out.push((path, value.to_owned())),
    }
}

/// `(table, dependency name, key of its own)` when the value at `path` gives a dependency a source or a version; the table is the kind of
/// dependency table the entry is in (`dependencies`, `dev-dependencies`, `target.…`, …) as its path spells it.
fn own_source<'a>(path: &'a [String], value: &str) -> Option<(String, &'a str, &'a str)> {
    let is_table = |t: &String| DEPENDENCY_TABLES.contains(&t.as_str());
    let (table, entry) = match path {
        [t, rest @ ..] if is_table(t) => (t.clone(), rest),
        [target, cfg, t, rest @ ..] if target == "target" && is_table(t) => {
            (format!("target.{cfg}.{t}"), rest)
        }
        _ => return None,
    };
    match entry {
        // `name = "1"`: a version
        [name] if value.starts_with(['"', '\'']) => Some((table, name, "version")),
        [name, key] if SOURCE_KEYS.contains(&key.as_str()) => Some((table, name, key)),
        _ => None,
    }
}

/// **The one entry that may name its own path** (IS-89): a crate's dependency on **itself**, in `[dev-dependencies]` and nowhere else,
/// whose only source key is `path = "."`. IS-89 makes the root the one place that says where a dependency comes from, so that no member can
/// drift from the crate it names; a crate cannot drift from itself, and the workspace form would carry a `version`, which `cargo package` keeps
/// (it would ask the registry for the unpublished version of the crate being packaged), while a path-only dev-dependency is dropped by it.
/// The crate's own tests use it to switch on a feature of their own crate.
fn is_own_path_dev_dependency(
    package: Option<&str>,
    table: &str,
    name: &str,
    keys: &[(String, String)],
) -> bool {
    package == Some(name)
        && table == "dev-dependencies"
        && keys.len() == 1
        && keys[0].0 == "path"
        && keys[0].1.trim_matches(['"', '\'']) == "."
}

/// The dependency entries of a member manifest that name a source or a version themselves (IS-89).
fn scan_member_manifest(text: &str) -> Hits {
    // (line of the key, dependency table, dependency, key, its value), in the order they are written
    let mut raw: Vec<(usize, String, String, String, String)> = Vec::new();
    let mut package: Option<String> = None;
    let mut table: Vec<String> = Vec::new();
    for (line, statement) in toml_statements(text) {
        if statement.starts_with('[') {
            table = key_path(statement.trim_matches(['[', ']']));
            continue;
        }
        let mut leaves = Vec::new();
        toml_leaves(&table, &statement, &mut leaves);
        for (path, value) in leaves {
            if path.len() == 2 && path[0] == "package" && path[1] == "name" {
                package = Some(value.trim_matches(['"', '\'']).to_owned());
                continue;
            }
            let Some((dependency_table, name, key)) = own_source(&path, &value) else {
                continue;
            };
            raw.push((
                line,
                dependency_table,
                name.to_owned(),
                key.to_owned(),
                value,
            ));
        }
    }
    // The exception is decided per entry (a table and a name), over all the keys that entry has.
    let exempt: Vec<(String, String)> = raw
        .iter()
        .map(|(_, t, n, _, _)| (t.clone(), n.clone()))
        .filter(|(t, n)| {
            let keys: Vec<(String, String)> = raw
                .iter()
                .filter(|(_, t2, n2, _, _)| t2 == t && n2 == n)
                .map(|(_, _, _, k, v)| (k.clone(), v.clone()))
                .collect();
            is_own_path_dev_dependency(package.as_deref(), t, n, &keys)
        })
        .collect();
    // (line of the first such key, dependency, the keys)
    let mut found: Vec<(usize, String, Vec<String>)> = Vec::new();
    for (line, t, name, key, _) in raw {
        if exempt.contains(&(t, name.clone())) {
            continue;
        }
        match found.iter_mut().find(|(_, n, _)| *n == name) {
            Some((_, _, keys)) => keys.push(key),
            None => found.push((line, name, vec![key])),
        }
    }
    found
        .into_iter()
        .map(|(line, name, keys)| {
            let keys = keys.join("`, `");
            (
                line,
                format!(
                    "the dependency `{name}` has its own `{keys}`: declare it in the root's [workspace.dependencies] and say `workspace = true` here (IS-89)"
                ),
            )
        })
        .collect()
}

/// The internal crates' versions in the root's own declarations (IS-103): each equals the workspace's version. Internal: an entry with a `path`
/// (a crate of this workspace) or named `planeter…`.
fn scan_root_manifest(text: &str) -> Hits {
    let mut table: Vec<String> = Vec::new();
    let mut workspace_version: Option<String> = None;
    // (line of the entry, dependency, its version, whether it has a path)
    let mut entries: Vec<(usize, String, Option<String>, bool)> = Vec::new();
    for (line, statement) in toml_statements(text) {
        if statement.starts_with('[') {
            table = key_path(statement.trim_matches(['[', ']']));
            continue;
        }
        let mut leaves = Vec::new();
        toml_leaves(&table, &statement, &mut leaves);
        for (path, value) in leaves {
            let unquoted = value.trim_matches(['"', '\'']).to_owned();
            let path: Vec<&str> = path.iter().map(String::as_str).collect();
            let (name, key) = match path.as_slice() {
                ["workspace", "package", "version"] => {
                    workspace_version = Some(unquoted);
                    continue;
                }
                // `name = "1"`: a version
                ["workspace", "dependencies", name] => (*name, "version"),
                ["workspace", "dependencies", name, key] => (*name, *key),
                _ => continue,
            };
            let at = entries.iter().position(|e| e.1 == name).unwrap_or_else(|| {
                entries.push((line, name.to_owned(), None, false));
                entries.len() - 1
            });
            match key {
                "version" => entries[at].2 = Some(unquoted),
                "path" => entries[at].3 = true,
                _ => {}
            }
        }
    }
    entries
        .into_iter()
        .filter(|(_, name, _, has_path)| *has_path || name.starts_with("planeter"))
        .filter_map(|(line, name, version, _)| {
            let want = workspace_version.as_deref().unwrap_or("(none declared)");
            (version.as_deref() != Some(want)).then(|| {
                let has = version.map_or("no version".to_owned(), |v| format!("version {v:?}"));
                (
                    line,
                    format!(
                        "the internal crate `{name}` is declared with {has}, and [workspace.package] version is {want:?}: they are one (IS-103)"
                    ),
                )
            })
        })
        .collect()
}

/// The id of the one job allowed to build with a different compiler: the declared minimum (IS-32).
const MSRV_JOB: &str = "msrv";

/// The workspace's declared minimum compiler as `(line, "X.Y.Z")`, from the root `Cargo.toml`. `None`
/// when there is no root manifest or it declares none.
fn declared_minimum(root: &Path) -> io::Result<Option<(usize, String)>> {
    let Ok(text) = fs::read_to_string(root.join("Cargo.toml")) else {
        return Ok(None);
    };
    for (i, line) in text.lines().enumerate() {
        let code = strip_comment(line).trim();
        let value = code
            .strip_prefix("rust-version")
            .and_then(|rest| rest.trim_start().strip_prefix('='))
            .map(|v| v.trim().trim_matches(['"', '\'']).to_owned());
        if let Some(v) = value {
            let mut parts: Vec<&str> = v.split('.').collect();
            if parts.len() == 2 {
                parts.push("0");
            }
            return Ok(Some((i + 1, parts.join("."))));
        }
    }
    Ok(None)
}

/// The id of the job a line of a workflow belongs to: a two-space-indented `id:` key under `jobs:`.
fn job_id(line: &str) -> Option<&str> {
    let code = strip_comment(line).trim_end();
    let rest = code.strip_prefix("  ")?;
    if rest.starts_with(' ') {
        return None;
    }
    let id = rest.strip_suffix(':')?;
    (!id.is_empty() && !id.contains([' ', ':'])).then_some(id)
}

/// Findings when the workflows do not agree on a single compiler, outside the one named exception: the
/// `msrv` job, whose compiler must be the declared minimum. Inputs that are not `X.Y.Z` are already
/// findings of their own and are left out of the comparison.
fn toolchain_disagreements(root: &Path, workflows: &[PathBuf]) -> io::Result<Vec<Finding>> {
    let mut inputs: Vec<(String, usize, String)> = Vec::new();
    let mut msrv_inputs: Vec<(String, usize, String)> = Vec::new();
    for rel in workflows {
        let text = fs::read_to_string(root.join(rel))?;
        let file = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        let mut job = "";
        for (i, line) in text.lines().enumerate() {
            if let Some(id) = job_id(line) {
                job = id;
            }
            let named = value_of(line, "toolchain")
                .map(str::to_owned)
                .or_else(|| rustup_toolchain_arg(line));
            if let Some(v) = named
                && is_semver(&v)
            {
                let list = if job == MSRV_JOB {
                    &mut msrv_inputs
                } else {
                    &mut inputs
                };
                list.push((file.clone(), i + 1, v));
            }
        }
    }
    let mut findings = msrv_findings(root, &msrv_inputs)?;
    let mut versions: Vec<&str> = inputs.iter().map(|(_, _, v)| v.as_str()).collect();
    versions.sort_unstable();
    versions.dedup();
    if versions.len() < 2 {
        return Ok(findings);
    }
    let summary = inputs
        .iter()
        .map(|(f, l, v)| format!("{v} in {f}:{l}"))
        .collect::<Vec<_>>()
        .join("; ");
    findings.extend(inputs.iter().map(|(file, line, v)| Finding {
        file: file.clone(),
        line: *line,
        message: format!(
            "toolchain {v:?} disagrees with the other workflows; CI and release must use one version ({summary})"
        ),
    }));
    Ok(findings)
}

/// The `msrv` job's compiler is the declared minimum, and the job exists when a minimum is declared.
fn msrv_findings(root: &Path, msrv_inputs: &[(String, usize, String)]) -> io::Result<Vec<Finding>> {
    let Some((line, declared)) = declared_minimum(root)? else {
        return Ok(Vec::new());
    };
    if msrv_inputs.is_empty() {
        return Ok(vec![Finding {
            file: "Cargo.toml".to_owned(),
            line,
            message: format!(
                "rust-version {declared} is declared but no job `{MSRV_JOB}` in .github/workflows builds with it"
            ),
        }]);
    }
    Ok(msrv_inputs
        .iter()
        .filter(|(_, _, v)| *v != declared)
        .map(|(file, l, v)| Finding {
            file: file.clone(),
            line: *l,
            message: format!(
                "job `{MSRV_JOB}` builds with {v:?} but Cargo.toml:{line} declares rust-version {declared}; they must be the same version"
            ),
        })
        .collect())
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if entry.file_type()?.is_dir() {
            if matches!(&*name, ".git" | "target" | ".git-exclude" | "node_modules") {
                continue;
            }
            walk(root, &path, out)?;
        } else if let Ok(rel) = path.strip_prefix(root) {
            out.push(rel.to_path_buf());
        }
    }
    Ok(())
}

/// Where the expected SHA-256 of every prikk archive stands (IS-102).
const PRIKK_SUMS: &str = "prikk.sha256";
/// Any command that names prikk's repository.
const PRIKK_REPOSITORY: &str = "prikk-vcs/prikk";
/// The one way prikk is fetched: a release archive of the version the workflows and the Dockerfile name.
const PRIKK_DOWNLOAD: &str =
    "https://github.com/prikk-vcs/prikk/releases/download/${PRIKK_VERSION}/";

/// One workflow step or Dockerfile instruction: its lines, with their numbers.
type Unit = Vec<(usize, String)>;

/// The instructions of a Dockerfile (a line ending in `\` goes on), comments and blank lines left out.
fn instructions_of(text: &str) -> Vec<Unit> {
    let mut out: Vec<Unit> = Vec::new();
    let mut goes_on = false;
    for (i, line) in text.lines().enumerate() {
        let code = strip_comment(line).trim();
        if code.is_empty() {
            continue;
        }
        if !goes_on {
            out.push(Vec::new());
        }
        goes_on = code.ends_with('\\');
        if let Some(unit) = out.last_mut() {
            unit.push((i + 1, code.to_owned()));
        }
    }
    out
}

/// `prikk.sha256`: the version it was made for and the archives it names; and what is wrong with it.
fn read_prikk_sums(text: &str) -> (Vec<(usize, String)>, Vec<String>, Hits) {
    let (mut versions, mut names, mut hits) = (Vec::new(), Vec::<String>::new(), Hits::new());
    for (i, line) in text.lines().enumerate() {
        let n = i + 1;
        if let Some(v) = line.strip_prefix("# prikk ")
            && is_semver(v.trim())
        {
            versions.push((n, v.trim().to_owned()));
            continue;
        }
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let entry = line.split_once("  ").filter(|(sum, name)| {
            is_hex(sum, 64)
                && name.starts_with("prikk-")
                && (name.ends_with(".tar.gz") || name.ends_with(".zip"))
                && !name.contains(char::is_whitespace)
        });
        match entry {
            Some((_, name)) if names.iter().any(|x| x == name) => {
                hits.push((n, format!("{name} has two values (IS-102)")));
            }
            Some((_, name)) => names.push(name.to_owned()),
            None => hits.push((
                n,
                "not `<64 lowercase hex>  prikk-<target>.tar.gz|zip`, a `# prikk X.Y.Z` line or a comment (IS-102)".to_owned(),
            )),
        }
    }
    if versions.len() != 1 {
        hits.push((
            1,
            format!(
                "{} `# prikk X.Y.Z` lines: one says which version the values are for (IS-102)",
                versions.len()
            ),
        ));
    }
    (versions, names, hits)
}

/// The value of `NAME=` among the words of a shell line, when it is written out.
fn assigned<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    line.split(|c: char| c.is_whitespace() || c == ';')
        .find_map(|w| w.strip_prefix(name)?.strip_prefix('='))
        .map(|v| v.trim_matches(['"', '\'']))
        .filter(|v| !v.is_empty() && !v.contains('$'))
}

/// The archives a download of `asset` (as written, `prikk-${T}.${EXT}`) can fetch in this unit, each with the line that chose it.
/// `None`: the unit does not say which.
fn archives_of(unit: &Unit, asset: &str, at: usize) -> Option<Vec<(usize, String)>> {
    if !asset.contains('$') {
        return Some(vec![(at, asset.to_owned())]);
    }
    let mut out = Vec::new();
    for (n, line) in unit {
        let Some(target) = assigned(line, "T") else {
            continue;
        };
        let mut name = asset.replace("${T}", target);
        if let Some(ext) = assigned(line, "EXT") {
            name = name.replace("${EXT}", ext);
        }
        if name.contains('$') {
            return None;
        }
        out.push((*n, name));
    }
    (!out.is_empty()).then_some(out)
}

/// `true` when every command of the line that checks `$want` lets its failure through: it stands first, or after `;`, `then` or `else`, and
/// nothing but `;` (or the line's end) follows it. Behind `||`, `&&`, `|`, `if` or `!` a mismatch would not stop the step.
fn checks_want(line: &str) -> bool {
    let mut found = 0;
    let forms = [
        "echo \"$want\" | sha256sum -c -",
        "echo \"$want\" | shasum -a 256 -c -",
    ];
    for form in forms {
        for (at, _) in line.match_indices(form) {
            let before = line[..at].trim_end();
            let after = line[at + form.len()..].trim_start();
            let first = before.is_empty()
                || before.ends_with(';')
                || before.ends_with("then")
                || before.ends_with("else");
            if !(first && (after.is_empty() || after.starts_with(';') || after == "\\")) {
                return false;
            }
            found += 1;
        }
    }
    found > 0 && !line.contains("||") && !line.contains("&&")
}

/// The downloads of prikk in one step or `RUN`: each checked here, in the closed form, before anything is unpacked; and every archive it can
/// fetch is one the list has a value for. `list_path` is how this file names the list.
fn scan_prikk_downloads(unit: &Unit, list_path: &str, names: Option<&[String]>) -> Hits {
    let mut hits = Hits::new();
    let mut downloads: Vec<(usize, usize, String)> = Vec::new(); // (index in the unit, line, archive as written)
    for (i, (n, line)) in unit.iter().enumerate() {
        if !line.contains(PRIKK_REPOSITORY) {
            continue;
        }
        let asset = line
            .split_once(PRIKK_DOWNLOAD)
            .map(|(_, rest)| rest.split(['"', '\'', ' ', ';']).next().unwrap_or(""))
            .filter(|a| {
                a.starts_with("prikk-")
                    && [".tar.gz", ".zip", ".${EXT}"]
                        .iter()
                        .any(|e| a.ends_with(e))
            });
        match asset {
            Some(a) if line.contains("curl ") && line.matches(PRIKK_REPOSITORY).count() == 1 => {
                downloads.push((i, *n, a.to_owned()));
            }
            _ => hits.push((
                *n,
                format!("prikk is fetched only by `curl` of a release archive under {PRIKK_DOWNLOAD} (IS-102)"),
            )),
        }
    }
    if downloads.is_empty() {
        return hits;
    }
    // the line from which a failure stops the step
    let stops_from = unit
        .iter()
        .position(|(_, l)| {
            l.strip_prefix("RUN ")
                .unwrap_or(l)
                .trim_start()
                .starts_with("set -e")
        })
        .filter(|_| !unit.iter().any(|(_, l)| l.contains("set +e")));
    let unpacks = |l: &str| {
        ["tar -x", "tar --extract", "Expand-Archive", "unzip "]
            .iter()
            .any(|u| l.contains(u))
    };
    for (at, n, asset) in downloads {
        let selects = format!("grep -F \"  {asset}\"");
        let selected = unit.iter().enumerate().skip(at + 1).find(|(_, (_, l))| {
            l.starts_with("want=\"$(")
                && l.contains(&selects)
                && l.contains(list_path)
                && !l.contains("||")
                && !l.contains("&&")
        });
        let checked = selected.and_then(|(s, _)| {
            unit.iter()
                .enumerate()
                .skip(s + 1)
                .take_while(|(_, (_, l))| !l.starts_with("want="))
                .find(|(_, (_, l))| checks_want(l))
        });
        let unpacked_first = unit
            .iter()
            .position(|(_, l)| unpacks(l))
            .is_some_and(|u| checked.is_none_or(|(c, _)| u < c));
        if checked.is_none_or(|(c, _)| stops_from.is_none_or(|e| e >= c)) || unpacked_first {
            hits.push((
                n,
                format!(
                    "the download of {asset} is not checked against the tree's value before it is used: under `set -e`, `want=\"$(… grep -F \"  {asset}\" … {list_path})\"`, then `echo \"$want\" | sha256sum -c -`, before anything is unpacked (IS-102)"
                ),
            ));
        }
        match (archives_of(unit, &asset, n), names) {
            (None, _) => hits.push((n, format!("cannot tell which archives {asset} names: each target is written as `T=…` (with `EXT=…` on its line) (IS-102)"))),
            (Some(_), None) => hits.push((n, format!("{PRIKK_SUMS} is missing: the tree holds the expected value of every prikk archive (IS-102)"))),
            (Some(archives), Some(names)) => hits.extend(archives.into_iter().filter(|(_, a)| !names.contains(a)).map(
                |(line, a)| (line, format!("{PRIKK_SUMS} has no value for {a} (IS-102)")),
            )),
        }
    }
    hits
}

/// Every download of prikk in the workflows and Dockerfiles, and the list's version against every `PRIKK_VERSION` (IS-102).
fn prikk_pins(
    root: &Path,
    workflows: &[PathBuf],
    dockerfiles: &[PathBuf],
) -> io::Result<Vec<Finding>> {
    let sums = match fs::read_to_string(root.join(PRIKK_SUMS)) {
        Ok(text) => Some(read_prikk_sums(&text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let names = sums.as_ref().map(|s| s.1.as_slice());
    let finding = |file: &str, (line, message): (usize, String)| Finding {
        file: file.to_owned(),
        line,
        message,
    };
    let mut out: Vec<Finding> = Vec::new();
    // (file, line, version) of every PRIKK_VERSION declared
    let mut declared: Vec<(String, usize, String)> = Vec::new();
    let files = workflows
        .iter()
        .map(|f| (f, false))
        .chain(dockerfiles.iter().map(|f| (f, true)));
    for (rel, is_docker) in files {
        let text = fs::read_to_string(root.join(rel))?;
        let file = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        for (i, line) in text.lines().enumerate() {
            let version = if is_docker {
                strip_comment(line)
                    .trim()
                    .strip_prefix("ARG PRIKK_VERSION=")
            } else {
                value_of(line, "PRIKK_VERSION")
            };
            if let Some(v) = version {
                declared.push((file.clone(), i + 1, v.trim_matches(['"', '\'']).to_owned()));
            }
        }
        let (units, list_path): (Vec<Unit>, String) = if is_docker {
            (instructions_of(&text), format!("/tmp/{PRIKK_SUMS}"))
        } else {
            let units = steps_of(&text)
                .into_iter()
                .map(|s| {
                    s.numbers
                        .into_iter()
                        .zip(s.text.lines().map(|l| l.trim().to_owned()))
                        .collect()
                })
                .collect();
            (units, format!("\"$GITHUB_WORKSPACE/{PRIKK_SUMS}\""))
        };
        let in_units: Vec<usize> = units.iter().flatten().map(|(n, _)| *n).collect();
        for (i, line) in text.lines().enumerate() {
            if strip_comment(line).contains(PRIKK_REPOSITORY) && !in_units.contains(&(i + 1)) {
                out.push(finding(&file, (i + 1, "prikk's repository is named outside a step that checks what it downloads (IS-102)".to_owned())));
            }
        }
        // the Dockerfile has the list only if it copied it, and nothing writes over it
        let copy = format!("COPY {PRIKK_SUMS} /tmp/{PRIKK_SUMS}");
        let mut copied = false;
        for unit in &units {
            let hits = scan_prikk_downloads(unit, &list_path, names);
            if is_docker {
                copied |= unit.iter().any(|(_, l)| *l == copy);
                let writes = unit.iter().find(|(_, l)| {
                    [
                        format!("> {list_path}"),
                        format!(">{list_path}"),
                        format!("-o {list_path}"),
                    ]
                    .iter()
                    .any(|w| l.contains(w.as_str()))
                });
                if let Some((n, _)) = writes {
                    out.push(finding(
                        &file,
                        (
                            *n,
                            format!("something is written over {list_path} (IS-102)"),
                        ),
                    ));
                }
                if let Some((n, _)) = unit.iter().find(|(_, l)| l.contains(PRIKK_DOWNLOAD))
                    && !copied
                {
                    out.push(finding(&file, (*n, format!("the list is not in the image: `{copy}` before this instruction (IS-102)"))));
                }
            }
            out.extend(hits.into_iter().map(|h| finding(&file, h)));
        }
    }
    if let Some((versions, _, hits)) = sums {
        out.extend(hits.into_iter().map(|h| finding(PRIKK_SUMS, h)));
        if let [(line, listed)] = versions.as_slice() {
            out.extend(declared.iter().filter(|d| &d.2 != listed).map(|(file, at, v)| {
                finding(
                    PRIKK_SUMS,
                    (*line, format!("the values are for prikk {listed}, and {file}:{at} names PRIKK_VERSION {v} (IS-102)")),
                )
            }));
        }
    }
    Ok(out)
}

/// `(line number, message)` pairs.
type Hits = Vec<(usize, String)>;

/// The gate tools (IS-58): the only crates a workflow may `cargo install`.
const GATE_TOOLS: [&str; 2] = ["cargo-deny", "cargo-audit"];

/// Every `cargo install` command of a workflow, by line: `Ok((crate, version))` for the one closed, pinned form, or the reason it is not.
///
/// The closed form is `cargo install <crate> --version X.Y.Z --locked` (or `--version=X.Y.Z`; flags in any order), with `<crate>` one of
/// [`GATE_TOOLS`], one crate per command, and no other flag. Comments are ignored; a command is a segment between `;`, `&` and `|`.
/// A pinned install: the crate and its exact version, or the reason the command is not the closed form.
type Install = Result<(String, String), String>;

fn parse_tool_installs(text: &str) -> Vec<(usize, Install)> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        for segment in strip_comment(line).split([';', '&', '|']) {
            let words: Vec<&str> = segment
                .split_whitespace()
                .map(|w| w.trim_matches(['"', '\'']))
                .collect();
            let Some(at) = words.iter().position(|w| *w == "cargo") else {
                continue;
            };
            let mut rest = &words[at + 1..];
            if rest.first().is_some_and(|w| w.starts_with('+')) {
                rest = &rest[1..];
            }
            if rest.first() != Some(&"install") {
                continue;
            }
            out.push((i + 1, classify_install(&rest[1..])));
        }
    }
    out
}

fn classify_install(args: &[&str]) -> Install {
    let mut crates: Vec<&str> = Vec::new();
    let mut version: Option<&str> = None;
    let mut locked = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if *a == "--locked" {
            locked = true;
        } else if *a == "--version" {
            match it.next() {
                Some(v) => version = Some(v),
                None => return Err("`cargo install --version` has no version after it".into()),
            }
        } else if let Some(v) = a.strip_prefix("--version=") {
            version = Some(v);
        } else if a.starts_with('-') {
            return Err(format!(
                "`cargo install` flag {a:?} is not part of the closed form (`cargo install <tool> --version X.Y.Z --locked`; IS-58)"
            ));
        } else {
            crates.push(a);
        }
    }
    let name = match crates.as_slice() {
        [] => return Err("`cargo install` names no crate".into()),
        [one] => *one,
        many => {
            return Err(format!(
                "`cargo install` of several crates in one command ({}): one command per tool, each with its own `--version X.Y.Z` (IS-58)",
                many.join(", ")
            ));
        }
    };
    if !GATE_TOOLS.contains(&name) {
        return Err(format!(
            "`cargo install {name}`: the only crates a workflow may install are {} (IS-58, a closed list)",
            GATE_TOOLS.join(" and ")
        ));
    }
    let Some(v) = version else {
        return Err(format!(
            "`cargo install {name}` is not pinned: add `--version X.Y.Z` (an update of a gate tool is a reviewed change; IS-58)"
        ));
    };
    if !is_semver(v) {
        return Err(format!(
            "`cargo install {name} --version {v}` is not an exact version: write `X.Y.Z`, not a range, `^`, `~`, `*`, `=` or `latest` (IS-58)"
        ));
    }
    if !locked {
        return Err(format!(
            "`cargo install {name} --version {v}` lacks `--locked`: without it the tool's own dependencies float (IS-58)"
        ));
    }
    Ok((name.to_owned(), v.to_owned()))
}

/// The three workflows name one version of each gate tool.
fn tool_version_disagreements(root: &Path, workflows: &[PathBuf]) -> io::Result<Vec<Finding>> {
    let mut seen: Vec<(String, usize, String, String)> = Vec::new();
    for rel in workflows {
        let text = fs::read_to_string(root.join(rel))?;
        let file = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        for (line, r) in parse_tool_installs(&text) {
            if let Ok((name, version)) = r {
                seen.push((file.clone(), line, name, version));
            }
        }
    }
    let mut findings = Vec::new();
    for tool in GATE_TOOLS {
        let mut versions: Vec<&str> = seen
            .iter()
            .filter(|(_, _, n, _)| n == tool)
            .map(|(_, _, _, v)| v.as_str())
            .collect();
        versions.sort_unstable();
        versions.dedup();
        if versions.len() < 2 {
            continue;
        }
        let summary = seen
            .iter()
            .filter(|(_, _, n, _)| n == tool)
            .map(|(f, l, _, v)| format!("{v} in {f}:{l}"))
            .collect::<Vec<_>>()
            .join("; ");
        findings.extend(
            seen.iter()
                .filter(|(_, _, n, _)| n == tool)
                .map(|(file, line, _, v)| Finding {
                    file: file.clone(),
                    line: *line,
                    message: format!(
                        "{tool} {v:?} disagrees with the other workflows; CI, release and the supply-chain check must install one version ({summary})"
                    ),
                }),
        );
    }
    Ok(findings)
}

fn strip_comment(line: &str) -> &str {
    // A `#` starts a comment at line start or after whitespace (YAML); `#` inside a value is rare
    // here and would only make the check more lenient on a value we then also validate as a token.
    let mut prev_ws = true;
    for (i, c) in line.char_indices() {
        if c == '#' && prev_ws {
            return &line[..i];
        }
        prev_ws = c.is_whitespace();
    }
    line
}

fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_semver(v: &str) -> bool {
    let p: Vec<&str> = v.split('.').collect();
    p.len() == 3
        && p.iter()
            .all(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit()))
}

fn is_channel(w: &str) -> bool {
    matches!(w, "stable" | "beta" | "nightly" | "latest")
}

/// The toolchain a `rustup` command line selects, as written: the first argument after
/// `rustup toolchain install` / `rustup install` / `rustup default` / `rustup update` /
/// `rustup override set`, skipping flags and the values of the flags that take one. `None` when the line
/// has no such command or names no toolchain.
fn rustup_toolchain_arg(line: &str) -> Option<String> {
    let code = strip_comment(line);
    let words: Vec<&str> = code
        .split(|c: char| c.is_whitespace() || matches!(c, ';' | '&' | '|'))
        .filter(|w| !w.is_empty())
        .collect();
    let at = words.iter().position(|w| *w == "rustup")?;
    let rest = &words[at + 1..];
    let skip = match rest {
        ["toolchain", "install", ..] | ["override", "set", ..] => 2,
        ["install" | "default" | "update", ..] => 1,
        _ => return None,
    };
    let mut args = rest[skip..].iter();
    while let Some(w) = args.next() {
        if matches!(*w, "--profile" | "--component" | "-c" | "--target" | "-t") {
            args.next();
        } else if !w.starts_with('-') {
            return Some(w.trim_matches(['"', '\'']).to_owned());
        }
    }
    None
}

fn value_of<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let t = strip_comment(line).trim();
    let t = t.strip_prefix("- ").map_or(t, str::trim_start);
    let rest = t.strip_prefix(key)?.strip_prefix(':')?;
    Some(rest.trim().trim_matches(['"', '\'']))
}

/// `true` when line `i` is a `docker run` of the image this job just built: its image argument is `"${IMAGE_ID}"` and, within the
/// ten lines before it (the same step), `IMAGE_ID` was checked to be `sha256:<64 hex>`.
fn runs_local_image_id(text: &str, i: usize) -> bool {
    let lines: Vec<&str> = text.lines().collect();
    let Some(line) = lines.get(i) else {
        return false;
    };
    if !line.contains("\"${IMAGE_ID}\"") {
        return false;
    }
    let from = i.saturating_sub(10);
    lines[from..i]
        .iter()
        .any(|l| l.contains("IMAGE_ID") && l.contains("grep -Eqx 'sha256:[0-9a-f]{64}'"))
}

fn scan_workflow(text: &str) -> Hits {
    let mut hits = Hits::new();
    for (i, line) in text.lines().enumerate() {
        let n = i + 1;
        if let Some(v) = value_of(line, "uses") {
            if v.starts_with("./") {
                continue;
            }
            if let Some(image) = v.strip_prefix("docker://") {
                if !image.contains("@sha256:") {
                    hits.push((n, format!("docker action {v:?} has no @sha256: digest")));
                }
                hits.push((
                    n,
                    format!("action {v:?} is not from the `actions/` owner (RFC 010 D-11)"),
                ));
                continue;
            }
            if !v.starts_with("actions/") {
                hits.push((
                    n,
                    format!("action {v:?} is not from the `actions/` owner (RFC 010 D-11)"),
                ));
            }
            match v.rsplit_once('@') {
                Some((_, sha)) if is_hex(sha, 40) => {}
                Some((_, r#ref)) => hits.push((
                    n,
                    format!(
                        "action {v:?} is pinned to {:?}, not a 40-hex commit SHA",
                        r#ref
                    ),
                )),
                None => hits.push((n, format!("action {v:?} has no @<commit SHA>"))),
            }
        } else if let Some(v) = value_of(line, "toolchain") {
            if !is_semver(v) {
                hits.push((
                    n,
                    format!("toolchain {v:?} is not an explicit X.Y.Z version"),
                ));
            }
        } else if let Some(v) = value_of(line, "runs-on").or_else(|| value_of(line, "os")) {
            let moving = v
                .split(|c: char| c.is_whitespace() || matches!(c, ',' | '[' | ']' | '"' | '\''))
                .find(|t| t.ends_with("-latest"));
            if let Some(label) = moving {
                hits.push((
                    n,
                    format!("runner image {label:?} is a moving label; name the image (e.g. ubuntu-24.04)"),
                ));
            }
        } else if let Some(v) = value_of(line, "image")
            && !v.is_empty()
            && !v.contains("${{")
            && !v.contains("@sha256:")
        {
            hits.push((n, format!("image {v:?} has no @sha256: digest")));
        }
        let code = strip_comment(line);
        if (code.contains("secrets.") || code.contains("github.token")) && code.contains("${{") {
            let t = code.trim();
            let t = t.strip_prefix("- ").map_or(t, str::trim_start);
            let key = t.split_once(':').map(|(k, _)| k.trim());
            let is_mapping = key.is_some_and(|k| {
                !k.is_empty()
                    && k != "run"
                    && k.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            });
            if !is_mapping {
                hits.push((
                    n,
                    "a secret or the job token is interpolated into a script or command line; pass it in `env:` and pipe it on standard input".to_owned(),
                ));
            }
        }
        for cmd in ["docker run", "docker pull"] {
            let local_id = cmd == "docker run" && runs_local_image_id(text, i);
            if code.contains(cmd) && !has_digest_ref(code) && !local_id {
                hits.push((
                    n,
                    format!("`{cmd}` of an image not referenced by @sha256:<64 hex> digest"),
                ));
            }
        }
        // `rustup default stable`, `rustup toolchain install nightly`, `rustup update beta`, …
        if code.contains("rustup") && code.split_whitespace().any(is_channel) {
            hits.push((
                n,
                "rustup selects a toolchain by channel, not by X.Y.Z".to_owned(),
            ));
        } else if let Some(v) = rustup_toolchain_arg(line)
            && !is_semver(&v)
        {
            hits.push((
                n,
                format!("rustup selects toolchain {v:?}, which is not an explicit X.Y.Z version"),
            ));
        }
    }
    hits
}

fn scan_dockerfile(text: &str) -> Hits {
    let mut hits = Hits::new();
    let mut stages: Vec<String> = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let n = i + 1;
        let words: Vec<&str> = strip_comment(line).split_whitespace().collect();
        if !words
            .first()
            .is_some_and(|w| w.eq_ignore_ascii_case("FROM"))
        {
            continue;
        }
        let mut rest = words[1..].iter().filter(|w| !w.starts_with("--"));
        let Some(image) = rest.next() else {
            continue;
        };
        let alias = match (rest.next(), rest.next()) {
            (Some(kw), Some(alias)) if kw.eq_ignore_ascii_case("AS") => {
                Some(alias.to_ascii_lowercase())
            }
            _ => None,
        };
        // An earlier stage's alias is a local reference, not a registry image.
        let known_stage = stages.iter().any(|s| *s == image.to_ascii_lowercase());
        stages.extend(alias);
        if *image == "scratch" || known_stage {
            continue;
        }
        match image.split_once("@sha256:") {
            Some((_, digest)) if is_hex(digest, 64) => {}
            Some(_) => hits.push((n, format!("FROM {image:?} has a malformed sha256 digest"))),
            None if image.contains('$') => hits.push((
                n,
                format!("FROM {image:?} is built from a variable; its digest cannot be verified"),
            )),
            None => hits.push((n, format!("FROM {image:?} has no @sha256: digest"))),
        }
    }
    hits
}

fn scan_toolchain_file(text: &str) -> Hits {
    let mut hits = Hits::new();
    let trimmed = text.trim();
    // Legacy `rust-toolchain`: the whole file is the channel.
    if !trimmed.contains('=') && !trimmed.is_empty() && !trimmed.contains('\n') {
        if !is_semver(trimmed) {
            hits.push((
                1,
                format!("toolchain {trimmed:?} is not an explicit X.Y.Z version"),
            ));
        }
        return hits;
    }
    for (i, line) in text.lines().enumerate() {
        let t = strip_comment(line).trim();
        if let Some(rest) = t.strip_prefix("channel") {
            let v = rest
                .trim_start()
                .strip_prefix('=')
                .map_or("", |v| v.trim().trim_matches(['"', '\'']));
            if !is_semver(v) {
                hits.push((
                    i + 1,
                    format!("channel {v:?} is not an explicit X.Y.Z version"),
                ));
            }
        }
    }
    hits
}

/// The real image: a step that names it may run only on a tag push.
const REAL_IMAGE: &str = "ghcr.io/prikk-vcs/planeter";
/// The throwaway package of a rehearsal (RFC 010 D-10).
const REHEARSAL_IMAGE: &str = "ghcr.io/prikk-vcs/planeter-rehearsal";
/// The condition that makes a step run in a rehearsal and only there.
const REHEARSAL_COND: &str = "inputs.mode == 'rehearsal'";
const PUSH_COND: &str = "github.event_name == 'push'";
/// Commands and actions of a release, a tag or crates.io: never in a rehearsal.
const RELEASE_WORDS: [&str; 10] = [
    "gh release",
    "git tag",
    "git push",
    "cargo publish",
    "cargo login",
    "crates.io",
    "action-gh-release",
    "create-release",
    "softprops/",
    "ncipollo/",
];

/// `true` when `text` names the real image (`…/planeter` followed by anything but `-`, so the
/// rehearsal package `…/planeter-rehearsal` does not count).
fn names_real_image(text: &str) -> bool {
    text.match_indices(REAL_IMAGE).any(|(i, _)| {
        !text[i + REAL_IMAGE.len()..]
            .starts_with(|c: char| c == '-' || c == '_' || c.is_ascii_alphanumeric())
    })
}

/// The expression of an `if:` line, whole: a quoted YAML scalar loses its quotes, an expression that
/// ends in a string literal (`… == 'push'`) keeps its own.
fn if_expr(line: &str) -> Option<String> {
    let t = strip_comment(line).trim();
    let t = t.strip_prefix("- ").map_or(t, str::trim_start);
    let v = t.strip_prefix("if:")?.trim();
    for q in ['"', '\''] {
        if let Some(inner) = v.strip_prefix(q).and_then(|x| x.strip_suffix(q)) {
            return Some(inner.to_owned());
        }
    }
    Some(v.to_owned())
}

/// `true` when `text` contains a `…@sha256:<64 lowercase hex>` reference.
fn has_digest_ref(text: &str) -> bool {
    text.match_indices("@sha256:")
        .any(|(i, m)| is_hex(text[i + m.len()..].get(..64).unwrap_or(""), 64))
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// One workflow step: where it starts, its own `if`, its job's `if`, and its text without comments.
struct Step {
    line: usize,
    condition: String,
    text: String,
    /// The line of the file each line of `text` came from.
    numbers: Vec<usize>,
}

/// The steps of every job of a workflow (the repository's shape: jobs at two spaces, `steps:` at four,
/// items at six). A step's condition is its own `if` joined with its job's `if`.
fn steps_of(text: &str) -> Vec<Step> {
    let lines: Vec<&str> = text.lines().collect();
    let mut jobs: Vec<(usize, usize, String)> = Vec::new(); // (first line, end, job-level if)
    let mut in_jobs = false;
    for (i, line) in lines.iter().enumerate() {
        if strip_comment(line).trim_end() == "jobs:" {
            in_jobs = true;
            continue;
        }
        if in_jobs && job_id(line).is_some() {
            if let Some(last) = jobs.last_mut() {
                last.1 = i;
            }
            jobs.push((i, lines.len(), String::new()));
        } else if in_jobs
            && indent_of(line) == 4
            && let Some(v) = if_expr(line)
            && let Some(last) = jobs.last_mut()
        {
            last.2 = v;
        }
    }
    let mut steps = Vec::new();
    for (start, end, job_if) in jobs {
        let mut in_steps = false;
        let mut current: Option<Step> = None;
        for (i, line) in lines.iter().enumerate().take(end).skip(start) {
            let code = strip_comment(line);
            if code.trim().is_empty() {
                continue;
            }
            let ind = indent_of(code);
            if ind == 4 && code.trim() == "steps:" {
                in_steps = true;
                continue;
            }
            if in_steps && ind <= 4 {
                in_steps = false;
            }
            if !in_steps {
                continue;
            }
            if ind == 6 && code.trim_start().starts_with("- ") {
                steps.extend(current.take());
                current = Some(Step {
                    line: i + 1,
                    condition: job_if.clone(),
                    text: String::new(),
                    numbers: Vec::new(),
                });
            }
            if let Some(step) = current.as_mut() {
                if (ind == 6 || ind == 8)
                    && let Some(v) = if_expr(code)
                {
                    step.condition = format!("{} {}", step.condition, v);
                }
                step.text.push_str(code);
                step.text.push('\n');
                step.numbers.push(i + 1);
            }
        }
        steps.extend(current.take());
    }
    steps
}

/// A step that pushes: `push:` / `push-to-registry:` with any value but `false`, `docker push`, or a
/// manifest push.
fn pushes(text: &str) -> bool {
    text.lines().any(|l| {
        value_of(l, "push").is_some_and(|v| v != "false")
            || l.contains("push=true")
            || l.split_whitespace().any(|w| w == "--push")
            || value_of(l, "push-to-registry").is_some_and(|v| v != "false")
            || l.contains("docker push")
            || l.contains("imagetools create")
    })
}

/// RFC 010 D-10: the rehearsal cannot reach the real package, structurally.
fn scan_release_paths(text: &str) -> Hits {
    let mut hits = Hits::new();
    for step in steps_of(text) {
        let names_real = names_real_image(&step.text);
        let names_rehearsal = step.text.contains(REHEARSAL_IMAGE);
        let rehearsal_conditioned = step.condition.contains("rehearsal");
        let n = step.line;
        if step.text.contains("docker buildx create") {
            let pinned = step.text.lines().any(|l| {
                l.split_whitespace().any(|w| {
                    w.strip_prefix("image=")
                        .is_some_and(|r| has_digest_ref(r) && !r.contains('$'))
                })
            });
            if !pinned {
                hits.push((
                    n,
                    "a `docker buildx create` step must set `--driver-opt image=<ref>@sha256:<64 hex>` (the BuildKit image pinned by digest)".to_owned(),
                ));
            }
        }
        if step.text.contains("docker login") {
            let mut words = step.text.split_whitespace();
            let bad_flag =
                words.any(|w| w == "--password" || w == "-p" || w.starts_with("--password="));
            if bad_flag || !step.text.contains("--password-stdin") {
                hits.push((
                    n,
                    "a `docker login` must read the credential with `--password-stdin` (never `--password` / `-p`)".to_owned(),
                ));
            }
            if !(step.condition.contains(PUSH_COND) || step.condition.contains(REHEARSAL_COND)) {
                hits.push((
                    n,
                    format!(
                        "a registry login must run only on a tag push ({PUSH_COND}) or in a rehearsal ({REHEARSAL_COND})"
                    ),
                ));
            }
        }
        if names_real && !step.condition.contains(PUSH_COND) {
            hits.push((
                n,
                format!(
                    "a step naming the real image {REAL_IMAGE} must have {PUSH_COND} in its `if` (it must not run in a dispatch)"
                ),
            ));
        }
        if names_real && names_rehearsal {
            hits.push((
                n,
                format!("a step names both the real image {REAL_IMAGE} and the rehearsal package"),
            ));
        }
        if (names_rehearsal || rehearsal_conditioned) && !step.condition.contains(REHEARSAL_COND) {
            hits.push((
                n,
                format!("a step in the rehearsal path must have {REHEARSAL_COND} in its `if`"),
            ));
        }
        if rehearsal_conditioned
            && (step.condition.contains(PUSH_COND) || step.condition.contains("||"))
        {
            hits.push((
                n,
                format!(
                    "a rehearsal step can also run on a tag push ({PUSH_COND} or `||` in its `if`)"
                ),
            ));
        }
        if rehearsal_conditioned && pushes(&step.text) && !names_rehearsal {
            hits.push((
                n,
                format!("a rehearsal step pushes to something other than {REHEARSAL_IMAGE}"),
            ));
        }
        if rehearsal_conditioned
            && let Some(w) = RELEASE_WORDS.iter().find(|w| step.text.contains(**w))
        {
            hits.push((
                n,
                format!(
                    "a rehearsal step names a release, tag or crates.io action or command ({w:?})"
                ),
            ));
        }
    }
    hits
}

// ---------------------------------------------------------------- the image gate (D-51)

/// One job of a workflow: its id, the jobs it needs, and its steps in order.
struct Job {
    id: String,
    needs: Vec<String>,
    steps: Vec<Step>,
}

/// The jobs of a workflow (the repository's shape: jobs at two spaces, `needs:` at four).
fn jobs_of(text: &str) -> Vec<Job> {
    let lines: Vec<&str> = text.lines().collect();
    let mut starts: Vec<(usize, String)> = Vec::new();
    let mut in_jobs = false;
    for (i, line) in lines.iter().enumerate() {
        if strip_comment(line).trim_end() == "jobs:" {
            in_jobs = true;
        } else if in_jobs && let Some(id) = job_id(line) {
            starts.push((i, id.to_owned()));
        }
    }
    let all_steps = steps_of(text);
    let mut jobs = Vec::new();
    for (k, (start, id)) in starts.iter().enumerate() {
        let end = starts.get(k + 1).map_or(lines.len(), |(s, _)| *s);
        let mut needs = Vec::new();
        for line in &lines[*start..end] {
            if indent_of(line) == 4
                && let Some(v) = value_of(line, "needs")
            {
                needs.extend(
                    v.trim_matches(['[', ']'])
                        .split(',')
                        .map(|w| w.trim().trim_matches(['"', '\'']).to_owned())
                        .filter(|w| !w.is_empty()),
                );
            }
        }
        let steps = all_steps
            .iter()
            .filter(|s| s.line > *start && s.line <= end)
            .map(|s| Step {
                line: s.line,
                condition: s.condition.clone(),
                text: s.text.clone(),
                numbers: s.numbers.clone(),
            })
            .collect();
        jobs.push(Job {
            id: id.clone(),
            needs,
            steps,
        });
    }
    jobs
}

/// A step that publishes an image: it pushes to a registry, or it attests an image.
fn publishes_image(step: &Step) -> bool {
    let names_registry = step.text.contains("ghcr.io");
    names_registry && (pushes(&step.text) || step.text.contains("actions/attest"))
}

/// The image's own entrypoint (planeter) is what is run: a `docker run --entrypoint …` of some other program proves nothing.
fn runs_the_image(step: &Step) -> bool {
    step.text.lines().any(|l| {
        l.contains("docker run") && l.contains("\"${IMAGE_ID}\"") && !l.contains("--entrypoint")
    })
}

fn runs_the_glibc_check(step: &Step) -> bool {
    step.text.contains("planeter-glibc-check")
}

/// The image's gate (RFC 010 Amendment 3, D): `tools/image-gate/run.sh "${IMAGE_ID}"`, the command alone on its line (no `|| …` after
/// it), in a step that runs in every mode (no `if`) and whose failure is not tolerated.
fn runs_the_image_gate(step: &Step) -> bool {
    step.condition.trim().is_empty()
        && !step.text.contains("continue-on-error")
        && logical_lines(&step.text).iter().any(|l| {
            let l = l.trim().trim_start_matches("- ").trim_start();
            let command = l.strip_prefix("run:").map_or(l, str::trim_start);
            command
                .split_whitespace()
                .eq(["tools/image-gate/run.sh", "\"${IMAGE_ID}\""])
        })
}

/// D-51 and RFC 010 Amendment 3: nothing that is pushed or attested as an image before the image has been run, its binary's glibc
/// needs checked, and a repository created and read in it.
fn scan_image_gate(text: &str) -> Hits {
    let jobs = jobs_of(text);
    // A job is a gate when all three steps come before its first publishing step (or it publishes nothing).
    let gated = |job: &Job| {
        let first_publish = job
            .steps
            .iter()
            .position(publishes_image)
            .unwrap_or(job.steps.len());
        let before = &job.steps[..first_publish];
        before.iter().any(runs_the_image)
            && before.iter().any(runs_the_glibc_check)
            && before.iter().any(runs_the_image_gate)
    };
    let mut hits = Hits::new();
    for job in &jobs {
        let Some(step) = job.steps.iter().find(|s| publishes_image(s)) else {
            continue;
        };
        if gated(job) {
            continue;
        }
        // Or every route into it passes a gate: the jobs it needs (transitively) include one.
        let mut seen: Vec<&str> = Vec::new();
        let mut stack: Vec<&str> = job.needs.iter().map(String::as_str).collect();
        let mut upstream_gate = false;
        while let Some(id) = stack.pop() {
            if seen.contains(&id) {
                continue;
            }
            seen.push(id);
            if let Some(j) = jobs.iter().find(|j| j.id == id) {
                if gated(j) && j.steps.iter().any(runs_the_image) {
                    upstream_gate = true;
                }
                stack.extend(j.needs.iter().map(String::as_str));
            }
        }
        if !upstream_gate {
            hits.push((
                step.line,
                format!(
                    "job `{}` pushes or attests an image without a step before it that runs the image (`docker run … \"${{IMAGE_ID}}\"`), a step that runs `planeter-glibc-check` and a step that runs `tools/image-gate/run.sh \"${{IMAGE_ID}}\"` in every mode, in this job or in a job it needs (D-51; RFC 010 Amendment 3)",
                    job.id
                ),
            ));
        }
    }
    hits
}

/// What `tools/image-gate/run.sh` reads from its environment to be run in another way.
const GATE_OPTIONS: [&str; 2] = ["GATE_FLAGS", "CONTAINER_ENGINE"];

/// IS-93: the release workflow names neither, on any line. (Comments included: a line that only talks about one is
/// easy to reword, and then nothing has to decide what is a comment.)
fn scan_image_gate_options(text: &str) -> Hits {
    let mut hits = Hits::new();
    for (i, line) in text.lines().enumerate() {
        for name in GATE_OPTIONS {
            if line.contains(name) {
                hits.push((
                    i + 1,
                    format!(
                        "the release workflow names `{name}`: `tools/image-gate/run.sh` would run the image with options a person is not told to use (IS-93)"
                    ),
                ));
            }
        }
    }
    hits
}

/// A step that pushes an image to the registry by digest (the way the matrix jobs hand a digest on).
fn pushes_by_digest(step: &Step) -> bool {
    step.text.contains("ghcr.io") && step.text.contains("push-by-digest") && pushes(&step.text)
}

fn uploads_an_artifact(step: &Step) -> bool {
    step.text.contains("actions/upload-artifact")
}

fn runs_the_identity_check(step: &Step) -> bool {
    step.text
        .lines()
        .any(|l| l.contains("planeter-image-identity") && l.split_whitespace().any(|w| w == "same"))
}

/// The logical lines of a step: a line that ends in `\` is joined with the next.
fn logical_lines(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for line in text.lines() {
        let t = line.trim_end();
        if let Some(head) = t.strip_suffix('\\') {
            cur.push_str(head);
            cur.push(' ');
        } else {
            cur.push_str(t);
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// The commands of one logical line, split at a single `|` (a pipe; `||` is not one).
fn pipe_segments(line: &str) -> Vec<&str> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut from = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'|' {
            if bytes.get(i + 1) == Some(&b'|') {
                i += 2;
                continue;
            }
            out.push(&line[from..i]);
            from = i + 1;
        }
        i += 1;
    }
    out.push(&line[from..]);
    out
}

/// IS-67: in a step whose shell has `pipefail`, `docker` is never piped into `head`.
fn scan_pipes(text: &str) -> Hits {
    let mut hits = Hits::new();
    for step in steps_of(text) {
        let pipefail = step.text.contains("pipefail")
            || step
                .text
                .lines()
                .any(|l| value_of(l, "shell") == Some("bash"));
        if !pipefail {
            continue;
        }
        for line in logical_lines(&step.text) {
            let segments = pipe_segments(&line);
            let into_head = segments.windows(2).any(|w| {
                w[0].split_whitespace()
                    .any(|word| word.rsplit(['(', '"', '=', '`']).next() == Some("docker"))
                    && w[1].split_whitespace().next() == Some("head")
            });
            if into_head {
                hits.push((
                    step.line,
                    "a `docker` command is piped into `head` in a step whose shell has `pipefail` (IS-67): when `head` has read its line and `docker` still has output to write, `docker` fails by a broken pipe and the step fails, at random; read the whole output into a variable and take its first line from that".to_owned(),
                ));
            }
        }
    }
    hits
}

/// D-51 (identity): after every push by digest, and before the next push or the upload of the digest, the registry's answer is
/// compared with the image that was run.
fn scan_image_identity(text: &str) -> Hits {
    let mut hits = Hits::new();
    for job in jobs_of(text) {
        for (i, step) in job.steps.iter().enumerate() {
            if !pushes_by_digest(step) {
                continue;
            }
            let end = job.steps[i + 1..]
                .iter()
                .position(|s| pushes_by_digest(s) || uploads_an_artifact(s))
                .map_or(job.steps.len(), |k| i + 1 + k);
            if !job.steps[i + 1..end].iter().any(runs_the_identity_check) {
                hits.push((
                    step.line,
                    format!(
                        "job `{}` pushes an image by digest without a step after it, before the next push or the upload of the digest, that runs `planeter-image-identity … same` (D-51: the pushed image must be the image that was run)",
                        job.id
                    ),
                ));
            }
        }
    }
    hits
}
