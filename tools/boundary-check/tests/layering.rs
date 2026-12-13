//! The layering gate (RFC 001 `LAY-1`): dependencies point **downward only**, so no lower/core crate
//! may declare a dependency on an upper crate. Enforced here by reading each crate's `Cargo.toml`
//! (std-only, no external dependency). A violation fails naming the edge — the discipline prikk settled
//! in its own RFC 149.

use std::fs;
use std::path::{Path, PathBuf};

/// Lower + core crates: none of these may depend on an upper crate.
const LOWER_CORE: &[&str] = &[
    "planeter-prikk",
    "planeter-store",
    "planeter-core",
    "planeter-auth",
    "planeter-store-sqlite",
];

/// Upper (surface) crates: allowed to depend downward, never depended on by lower/core.
const UPPER: &[&str] = &[
    "planeter-web",
    "planeter-transport",
    "planeter-ci",
    "planeter-registry",
];

fn workspace_root() -> PathBuf {
    // CARGO_MANIFEST_DIR = <root>/tools/boundary-check
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root is two levels above the manifest dir")
        .to_path_buf()
}

/// The tables that declare dependencies, wherever in a manifest they stand (`[dependencies]`, `[target.'…'.dev-dependencies]`,
/// `[workspace.dependencies]`). The underscore spellings are ones Cargo has accepted.
const DEPENDENCY_TABLES: &[&str] = &[
    "dependencies",
    "dev-dependencies",
    "dev_dependencies",
    "build-dependencies",
    "build_dependencies",
];

/// The names a manifest declares as dependencies, however TOML lets one be written (IS-105): a key in a dependency table (bare or quoted), a
/// table of its own (`[dependencies.x]`), a dotted key (`dependencies.x.workspace = true`) and an inline table (`dependencies = { x = "1" }`).
fn declared_deps(manifest: &str) -> Vec<String> {
    let mut names = Vec::new();
    for path in key_paths(manifest) {
        for pair in path.windows(2) {
            if DEPENDENCY_TABLES.contains(&pair[0].as_str()) {
                // an escape could spell a crate's name so that no comparison sees it: fail, rather than guess
                assert!(
                    !pair[1].contains('\\'),
                    "an escaped dependency name: {}",
                    pair[1]
                );
                names.push(pair[1].clone());
            }
        }
    }
    // a dependency in its own table is seen at its header and again at each of its keys
    names.sort();
    names.dedup();
    names
}

/// Does `manifest` declare a dependency on crate `dep`?
fn declares_dep_on(manifest: &str, dep: &str) -> bool {
    declared_deps(manifest).iter().any(|name| name == dep)
}

/// Every key a TOML document defines, as its full path from the root: table headers, keys and the keys of inline tables. It reads strings and
/// comments only far enough not to mistake their text for a key, and panics on text it cannot read (a gate does not pass what it did not see).
fn key_paths(document: &str) -> Vec<Vec<String>> {
    let mut toml = Toml {
        text: document.chars().collect(),
        at: 0,
        paths: Vec::new(),
    };
    let mut table = Vec::new();
    loop {
        toml.skip(true);
        match toml.peek() {
            None => return toml.paths,
            Some('[') => {
                toml.at += 1;
                let array = toml.eat('[');
                table = toml.key();
                toml.expect(']');
                if array {
                    toml.expect(']');
                }
                toml.paths.push(table.clone());
            }
            Some(_) => toml.entry(&table),
        }
    }
}

struct Toml {
    text: Vec<char>,
    at: usize,
    paths: Vec<Vec<String>>,
}

impl Toml {
    fn peek(&self) -> Option<char> {
        self.text.get(self.at).copied()
    }

    fn eat(&mut self, wanted: char) -> bool {
        let found = self.peek() == Some(wanted);
        self.at += usize::from(found);
        found
    }

    fn expect(&mut self, wanted: char) {
        self.skip(false);
        let line = 1 + self.text[..self.at].iter().filter(|c| **c == '\n').count();
        assert!(self.eat(wanted), "line {line}: expected `{wanted}`");
    }

    /// Spaces and comments, and with `lines` also line ends.
    fn skip(&mut self, lines: bool) {
        while let Some(c) = self.peek() {
            if c == '#' {
                while self.peek().is_some_and(|c| c != '\n') {
                    self.at += 1;
                }
            } else if c == ' ' || c == '\t' || c == '\r' || (lines && c == '\n') {
                self.at += 1;
            } else {
                return;
            }
        }
    }

    /// A key, dotted or not: each part bare or quoted.
    fn key(&mut self) -> Vec<String> {
        let mut parts = Vec::new();
        loop {
            self.skip(false);
            if matches!(self.peek(), Some('"' | '\'')) {
                parts.push(self.string());
            } else {
                let start = self.at;
                while self
                    .peek()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                {
                    self.at += 1;
                }
                let line = 1 + self.text[..start].iter().filter(|c| **c == '\n').count();
                assert!(self.at > start, "line {line}: expected a key");
                parts.push(self.text[start..self.at].iter().collect());
            }
            self.skip(false);
            if !self.eat('.') {
                return parts;
            }
        }
    }

    /// `key = value` under `table`.
    fn entry(&mut self, table: &[String]) {
        let mut path = table.to_vec();
        path.extend(self.key());
        self.expect('=');
        self.paths.push(path.clone());
        self.value(&path);
    }

    fn value(&mut self, path: &[String]) {
        self.skip(false);
        match self.peek() {
            Some(open @ ('{' | '[')) => {
                self.at += 1;
                let close = if open == '{' { '}' } else { ']' };
                loop {
                    self.skip(true);
                    if self.eat(close) {
                        return;
                    }
                    if self.eat(',') {
                        continue;
                    }
                    assert!(self.peek().is_some(), "a `{open}` is not closed");
                    if open == '{' {
                        self.entry(path);
                    } else {
                        self.value(path);
                    }
                }
            }
            Some('"' | '\'') => {
                self.string();
            }
            _ => {
                let start = self.at;
                while self
                    .peek()
                    .is_some_and(|c| !matches!(c, ',' | ']' | '}' | '\n' | '#'))
                {
                    self.at += 1;
                }
                assert!(self.at > start, "a value is missing");
            }
        }
    }

    /// A string of any of the four kinds: what is between its quotes, escapes as written.
    fn string(&mut self) -> String {
        let quote = self.text[self.at];
        let long = self.text[self.at..].starts_with(&[quote; 3]);
        let marks = if long { 3 } else { 1 };
        self.at += marks;
        let start = self.at;
        loop {
            assert!(self.peek().is_some(), "a string is not closed");
            if quote == '"' && self.peek() == Some('\\') {
                self.at += 2;
            } else if self.text[self.at..].starts_with(&[quote; 3][..marks]) {
                // a long string may end in one or two quotes of its own before the closing three
                while long && self.text.get(self.at + 3) == Some(&quote) {
                    self.at += 1;
                }
                let inside = self.text[start..self.at].iter().collect();
                self.at += marks;
                return inside;
            } else {
                self.at += 1;
            }
        }
    }
}

#[test]
fn lower_and_core_do_not_depend_on_upper() {
    let root = workspace_root();
    for name in LOWER_CORE {
        let path = root.join("crates").join(name).join("Cargo.toml");
        let manifest =
            fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        for upper in UPPER {
            assert!(
                !declares_dep_on(&manifest, upper),
                "LAYER violation (RFC 001 LAY-1): lower/core crate `{name}` declares a dependency on \
                 upper crate `{upper}`"
            );
        }
    }
}

#[test]
fn all_layer_crates_exist() {
    let root = workspace_root();
    for name in LOWER_CORE.iter().chain(UPPER.iter()) {
        let path = root.join("crates").join(name).join("Cargo.toml");
        assert!(
            path.exists(),
            "layer crate `{name}` missing at {}",
            path.display()
        );
    }
}

#[test]
fn gate_catches_a_planted_upward_edge() {
    // RFC 001 T1 acceptance: the gate must fail a planted edge.
    let planted = "[dependencies]\nplaneter-web = { path = \"../planeter-web\" }\n";
    assert!(declares_dep_on(planted, "planeter-web"));

    // ...and must not false-positive on a legitimate downward edge or a longer name.
    let clean = "[dependencies]\nplaneter-store = { path = \"../planeter-store\" }\n";
    assert!(!declares_dep_on(clean, "planeter-web"));
    let longer = "[dependencies]\nplaneter-webhook = \"1\"\n";
    assert!(!declares_dep_on(longer, "planeter-web"));
}

/// The client helper (RFC 004 part 9, D-50) is a program a person runs on their own machine; the server must not gain its HTTP
/// and TLS stack, and the helper must not gain the server's crates.
const CLIENT_ONLY_DEPS: &[&str] = &["ureq", "rustls", "webpki-roots", "planeter-client"];

#[test]
fn the_servers_crates_do_not_depend_on_the_clients_stack() {
    let root = workspace_root();
    for name in LOWER_CORE.iter().chain(UPPER.iter()).chain(&["planeter"]) {
        let path = root.join("crates").join(name).join("Cargo.toml");
        let manifest =
            fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        for dep in CLIENT_ONLY_DEPS {
            assert!(
                !declares_dep_on(&manifest, dep),
                "the server crate `{name}` declares a dependency on `{dep}`, the client helper's stack (D-50)"
            );
        }
    }
}

#[test]
fn the_client_depends_on_no_server_crate() {
    let path = workspace_root().join("crates/planeter-client/Cargo.toml");
    let manifest =
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    for dep in LOWER_CORE.iter().chain(UPPER.iter()).chain(&["planeter"]) {
        assert!(
            !declares_dep_on(&manifest, dep),
            "the client helper declares a dependency on the server crate `{dep}`"
        );
    }
}

#[test]
fn the_client_boundary_check_finds_a_planted_edge() {
    let planted = "[dependencies]\nureq = \"3\"\n";
    assert!(CLIENT_ONLY_DEPS.iter().any(|d| declares_dep_on(planted, d)));
    let clean = "[dependencies]\nserde = \"1\"\n";
    assert!(!CLIENT_ONLY_DEPS.iter().any(|d| declares_dep_on(clean, d)));
}

/// The language registry (handoff `language-registry-handoff-v1` T1) is shared by the server and the command-line program, so it may
/// depend on neither: no `planeter-*` crate and no external crate at all. The server crate that renders messages (`planeter-web`) and
/// the client may depend on it; nothing else needs to.
#[test]
fn the_shared_language_crate_depends_on_nothing() {
    let path = workspace_root().join("crates/planeter-i18n/Cargo.toml");
    let manifest =
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let deps = declared_deps(&manifest);
    assert!(
        deps.is_empty(),
        "planeter-i18n declares dependencies: {deps:?}"
    );
}

#[test]
fn only_the_server_that_renders_messages_the_client_and_the_tools_depend_on_the_language_crate() {
    let root = workspace_root();
    let mut dependents = Vec::new();
    for dir in ["crates", "tools"] {
        for entry in fs::read_dir(root.join(dir)).unwrap().flatten() {
            let manifest = entry.path().join("Cargo.toml");
            if let Ok(text) = fs::read_to_string(&manifest)
                && declares_dep_on(&text, "planeter-i18n")
            {
                dependents.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
    }
    dependents.sort();
    assert_eq!(
        dependents,
        ["i18n-sheet", "planeter-client", "planeter-web"],
        "{dependents:?}"
    );
    // The lower and core crates never depend on it (they say nothing a person reads).
    for name in LOWER_CORE {
        let text = fs::read_to_string(root.join("crates").join(name).join("Cargo.toml")).unwrap();
        assert!(!declares_dep_on(&text, "planeter-i18n"), "{name}");
    }
}

#[test]
fn the_language_crate_check_finds_a_planted_dependency() {
    let planted = "[package]\nname = \"planeter-i18n\"\n[dependencies]\nserde = \"1\"\n";
    assert!(declares_dep_on(
        "[dependencies]\nplaneter-i18n = { path = \"../x\" }\n",
        "planeter-i18n"
    ));
    assert!(!declares_dep_on(planted, "planeter-i18n"));
}

/// The lines of a manifest that give a dependency another name: a `package` key (`x = { package = "planeter-web" }`, or `package = …` in its
/// own table). The gates above find a dependency by the name it is declared under, so a rename at the root, which a member then inherits as
/// `x.workspace = true`, would pass every one of them (IS-103).
fn renames(root_manifest: &str) -> Vec<(usize, String)> {
    root_manifest
        .lines()
        .enumerate()
        .filter(|(_, line)| {
            // a comment says nothing; `#` inside a string does not occur before a key
            let code = line.split(" #").next().unwrap_or_default().trim();
            !code.starts_with('#')
                && code.match_indices("package").any(|(at, word)| {
                    let before = code[..at].trim_end_matches(['"', '\'']);
                    let after = code[at + word.len()..].trim_start_matches(['"', '\'', ' ', '\t']);
                    after.starts_with('=')
                        && (before.is_empty() || before.ends_with([' ', '\t', '{', ',', '.']))
                })
        })
        .map(|(i, line)| (i + 1, line.trim().to_owned()))
        .collect()
}

#[test]
fn no_dependency_is_renamed_in_the_root() {
    let path = workspace_root().join("Cargo.toml");
    let manifest =
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    assert_eq!(
        renames(&manifest),
        Vec::<(usize, String)>::new(),
        "the root Cargo.toml renames a dependency (`package = …`): the layering gate finds a dependency by its name, so declare it under its \
         own (IS-103)"
    );
}

#[test]
fn the_rename_check_finds_a_planted_rename_in_every_form() {
    for planted in [
        "[workspace.dependencies]\nx = { package = \"planeter-web\", path = \"crates/planeter-web\" }\n",
        "[workspace.dependencies]\nx = {path=\"crates/planeter-web\",package=\"planeter-web\"}\n",
        "[workspace.dependencies.x]\npackage = \"planeter-web\"\n",
        "[workspace.dependencies]\nx.package = \"ureq\"\n",
        "[workspace.dependencies]\nx = { \"package\" = \"rustls\" }\n",
    ] {
        assert_eq!(renames(planted).len(), 1, "{planted}");
    }
    let clean = "[workspace.package]\nversion = \"1.0.0\"\n# package = \"in a comment\"\n[workspace.dependencies]\nserde = \"1\" # package = no\n";
    assert_eq!(renames(clean), Vec::<(usize, String)>::new());
}

/// IS-105: every way TOML lets the same dependency be written. The layering, client-stack and language-crate gates all ask `declared_deps`, and
/// a form it does not see is a form that passes all of them.
#[test]
fn a_dependency_is_seen_however_toml_writes_it() {
    for planted in [
        // a key in the table: bare, quoted in both ways, dotted
        "[dependencies]\nplaneter-web = \"1\"\n",
        "[dependencies]\n\"planeter-web\" = { workspace = true }\n",
        "[dependencies]\n'planeter-web'.workspace = true\n",
        "[dependencies]\nplaneter-web . workspace = true\n",
        // a table of its own
        "[dependencies.planeter-web]\nworkspace = true\n",
        "[dependencies.\"planeter-web\"]\nworkspace = true\n",
        "[ dependencies . planeter-web ] # a comment\nworkspace = true\n",
        "[target.'cfg(unix)'.dependencies.planeter-web]\nworkspace = true\n",
        // a dotted key from above the table
        "dependencies.planeter-web.workspace = true\n[package]\nname = \"x\"\n",
        "dependencies . \"planeter-web\" = \"1\"\n",
        "[target.'cfg(unix)']\ndependencies.planeter-web = \"1\"\n",
        // an inline table
        "dependencies = { serde = \"1\", planeter-web = \"1\" }\n",
        "target = { 'cfg(unix)' = { dependencies = { planeter-web = \"1\" } } }\n",
        // the other dependency tables, and an escaped quote in a target's name
        "[dev-dependencies]\nplaneter-web = \"1\"\n",
        "[build-dependencies.planeter-web]\nversion = \"1\"\n",
        "[target.\"cfg(target_os = \\\"linux\\\")\".dependencies]\nplaneter-web = \"1\"\n",
        // after values that hold brackets, quotes and `#`
        "[package]\ndescription = \"\"\"\n[dependencies]\n\"quoted\"\"\"\"\nkeywords = [\n  \"a]\", # ]\n  '#',\n]\n[dependencies]\nplaneter-web = \"1\"\n",
    ] {
        assert_eq!(
            declared_deps(planted)
                .iter()
                .filter(|d| *d != "serde")
                .collect::<Vec<_>>(),
            ["planeter-web"],
            "{planted}"
        );
        assert!(declares_dep_on(planted, "planeter-web"), "{planted}");
    }
    for clean in [
        "[dependencies]\nplaneter-webhook = \"1\"\n",
        "[dependencies]\n# planeter-web = \"1\"\nserde = { version = \"1\", features = [\"planeter-web\"] } # planeter-web\n",
        "[package]\ndescription = \"\"\"\n[dependencies]\nplaneter-web = \"1\"\n\"\"\"\n",
        "[features]\nplaneter-web = []\n",
    ] {
        assert!(!declares_dep_on(clean, "planeter-web"), "{clean}");
    }
}

#[test]
#[should_panic(expected = "an escaped dependency name")]
fn a_dependency_name_written_with_an_escape_fails_the_gate() {
    declared_deps("[dependencies]\n\"planeter\\u002dweb\" = \"1\"\n");
}

// ------------------------------------------------------------------------------------------------ RFC 016: the storage engine's crate

/// The one crate that may name the SQLite driver (RFC 016 D-2, Amendment 1 §4). The word is built here so that this file does not hold it:
/// the rule below is textual, and a gate that names what it forbids would fail itself.
const ENGINE: &str = "planeter-store-sqlite";

fn driver() -> String {
    ["rus", "qlite"].concat()
}

/// Every `*.rs` and `Cargo.toml` under the workspace's `crates/` and `tools/` (never a `target` directory), except those of `skip`.
fn sources_outside(root: &Path, skip: &str) -> Vec<PathBuf> {
    fn walk(dir: &Path, skip: &Path, found: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if name != "target" && name != ".git" && path != skip {
                    walk(&path, skip, found);
                }
            } else if name.ends_with(".rs") || name == "Cargo.toml" {
                found.push(path);
            }
        }
    }
    let skip = root.join("crates").join(skip);
    let mut found = Vec::new();
    for dir in ["crates", "tools"] {
        walk(&root.join(dir), &skip, &mut found);
    }
    found.sort();
    found
}

/// The lines of `text` that hold `word`, in any case, as `(line number, line)`.
fn lines_naming(text: &str, word: &str) -> Vec<(usize, String)> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| line.to_lowercase().contains(word))
        .map(|(i, line)| (i + 1, line.trim().to_owned()))
        .collect()
}

#[test]
fn the_driver_is_named_only_by_the_engine() {
    let root = workspace_root();
    let word = driver();
    let files = sources_outside(&root, ENGINE);
    // a walk that found nothing would pass everything
    assert!(
        files.len() > 100,
        "the walk found only {} files",
        files.len()
    );
    let mut named = Vec::new();
    for file in &files {
        let text = fs::read_to_string(file).unwrap_or_default();
        for (line, text) in lines_naming(&text, &word) {
            named.push(format!(
                "{}:{line}: {text}",
                file.strip_prefix(&root).unwrap().display()
            ));
        }
    }
    assert!(
        named.is_empty(),
        "RFC 016: `{word}` may be named only by `crates/{ENGINE}` (outside it: Cargo.lock, the root manifest's [workspace.dependencies] and \
         deny.toml). Named by {} line(s):\n{}",
        named.len(),
        named.join("\n")
    );
}

#[test]
fn the_driver_rule_finds_a_planted_name() {
    let word = driver();
    let planted = format!(
        "use {word}::Connection;\nlet x = 1;\n// {}\n",
        word.to_uppercase()
    );
    assert_eq!(lines_naming(&planted, &word).len(), 2);
    assert!(lines_naming("let sqlite = 1; // the engine\n", &word).is_empty());
}

/// The tables whose entries a crate's own build needs (not its tests): `[dependencies]`, however TOML writes it.
fn declared_in(manifest: &str, tables: &[&str]) -> Vec<String> {
    let mut names = Vec::new();
    for path in key_paths(manifest) {
        for pair in path.windows(2) {
            if tables.contains(&pair[0].as_str()) {
                names.push(pair[1].clone());
            }
        }
    }
    names.sort();
    names.dedup();
    names
}

fn manifest_of(root: &Path, dir: &str, name: &str) -> String {
    let path = root.join(dir).join(name).join("Cargo.toml");
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

#[test]
fn the_engine_depends_on_the_store_the_core_and_auth_and_on_no_other_workspace_crate() {
    // RFC 016 Correction 1 to Amendment 1: the account records and interfaces stay in `planeter-auth`, so the engine implements them there.
    let root = workspace_root();
    let manifest = manifest_of(&root, "crates", ENGINE);
    // (The engine lists itself under [dev-dependencies] to switch on its `test-support` feature for its own integration tests: that edge is not a
    // dependency on another crate, and `cargo package` drops it.)
    let workspace: Vec<String> = declared_deps(&manifest)
        .into_iter()
        .filter(|d| d.starts_with("planeter") && d != ENGINE)
        .collect();
    assert_eq!(
        workspace,
        ["planeter-auth", "planeter-core", "planeter-store"],
        "`{ENGINE}` may depend on `planeter-store`, `planeter-core` and `planeter-auth` and on no other workspace crate (RFC 016 Correction 1): {workspace:?}"
    );
}

#[test]
fn only_the_binary_lists_the_engine_under_dependencies() {
    let root = workspace_root();
    let mut listing = Vec::new();
    for dir in ["crates", "tools"] {
        for entry in fs::read_dir(root.join(dir)).unwrap().flatten() {
            let Ok(text) = fs::read_to_string(entry.path().join("Cargo.toml")) else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            if declared_in(&text, &["dependencies"])
                .iter()
                .any(|d| d == ENGINE)
            {
                listing.push(name);
            }
        }
    }
    assert_eq!(
        listing,
        ["planeter"],
        "only `planeter` lists `{ENGINE}` under [dependencies] (a crate's tests may list it under [dev-dependencies]): {listing:?}"
    );
}

#[test]
fn the_store_and_the_auth_crate_do_not_list_the_driver() {
    let root = workspace_root();
    let word = driver();
    for name in ["planeter-store", "planeter-auth"] {
        let manifest = manifest_of(&root, "crates", name);
        assert!(
            !declares_dep_on(&manifest, &word),
            "`{name}` lists `{word}`: only `{ENGINE}` may (RFC 016 D-2)"
        );
    }
}

#[test]
fn the_engine_joins_the_lower_crates_and_no_lower_crate_lists_it() {
    assert!(
        LOWER_CORE.contains(&ENGINE),
        "`{ENGINE}` must be among the lower crates: none of them may depend on an upper crate"
    );
    let root = workspace_root();
    for name in LOWER_CORE.iter().filter(|n| **n != ENGINE) {
        let manifest = manifest_of(&root, "crates", name);
        assert!(
            !declares_dep_on(&manifest, ENGINE),
            "`{name}` lists `{ENGINE}` (in any dependency table): the engine is above every crate it implements; its tests live in it"
        );
    }
}

// ------------------------------------------------------------------------------------------------ RFC 016 handoff 2: one way to open the store

/// The engine's types are named only inside the engine: `Stores` is the one thing the rest of the workspace names. The marker is built here so
/// that this file does not hold it (the rule is textual).
fn engine_type_marker() -> String {
    ["Sql", "ite"].concat()
}

/// The lines of `text` that name an engine type: the marker followed by an upper-case letter (the engine's database handle and every one of its store types).
fn lines_naming_an_engine_type(text: &str) -> Vec<(usize, String)> {
    let marker = engine_type_marker();
    text.lines()
        .enumerate()
        .filter(|(_, line)| {
            line.match_indices(&marker).any(|(at, _)| {
                line[at + marker.len()..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_uppercase())
            })
        })
        .map(|(i, line)| (i + 1, line.trim().to_owned()))
        .collect()
}

#[test]
fn no_engine_type_is_named_outside_the_engine() {
    let root = workspace_root();
    let files = sources_outside(&root, ENGINE);
    assert!(
        files.len() > 100,
        "the walk found only {} files",
        files.len()
    );
    let mut named = Vec::new();
    for file in &files {
        let text = fs::read_to_string(file).unwrap_or_default();
        for (line, text) in lines_naming_an_engine_type(&text) {
            named.push(format!(
                "{}:{line}: {text}",
                file.strip_prefix(&root).unwrap().display()
            ));
        }
    }
    assert!(
        named.is_empty(),
        "RFC 016 Amendment 1 §4: every store is made by `Stores::open` and its fields; no file outside `crates/{ENGINE}` names a type of the \
         engine (the tests of other crates read a row through `Stores::connection`). Named by {} line(s):\n{}",
        named.len(),
        named.join("\n")
    );
}

#[test]
fn the_engine_type_rule_finds_a_planted_name() {
    let m = engine_type_marker();
    let planted = format!("use x::{m}Db;\nlet s = {m}ChangeStore::new(db);\n");
    assert_eq!(lines_naming_an_engine_type(&planted).len(), 2);
    // the engine's own words are not it: SQLite in prose, the marker not followed by a capital, a lower-case word
    assert!(
        lines_naming_an_engine_type(&format!("// a SQLite database; sqlite3; the {m}\n"))
            .is_empty()
    );
    assert!(lines_naming_an_engine_type(&format!("let x = \"{m}s\"; // {m}\n")).is_empty());
}
