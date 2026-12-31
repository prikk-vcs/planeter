//! What the migration tests share (RFC 016 Amendment 2, package C): the corpus' paths, the **schema fingerprint in Rust**, a snapshot of rows, and the
//! measure of what an open writes.
//!
//! **The fingerprint is `tools/schema-corpus/fingerprint.py` ported, using `rusqlite` only, and its proof is `corpus.rs`'s first test: it reproduces
//! every golden of the corpus byte for byte.** Nothing here is production code; a change to the form is a change to both tools and to every golden.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use rusqlite::types::Value;

// ------------------------------------------------------------------------------------------------------------------------- the corpus

pub fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/corpus")
}

/// The seventeen releases of the corpus, then `fresh-0.14.0`: the names of the dumps in `corpus/`.
pub const RELEASES: [&str; 17] = [
    "0.1.0", "0.1.1", "0.2.0", "0.3.0", "0.4.0", "0.5.0", "0.6.0", "0.7.0", "0.8.0", "0.9.0",
    "0.10.0", "0.11.0", "0.12.0", "0.12.1", "0.12.2", "0.13.0", "0.14.0",
];
pub const FRESH: &str = "fresh-0.14.0";
pub const VARIANT_KEYLESS: &str = "variants/0.9.0-accounts-without-keys";
pub const VARIANT_FLAGGED: &str = "variants/0.14.0-collision-flagged";

/// Every dump the tests are run on: the eighteen of the corpus and the two hand-made variants.
pub fn all_dumps() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = RELEASES.to_vec();
    v.push(FRESH);
    v.push(VARIANT_KEYLESS);
    v.push(VARIANT_FLAGGED);
    v
}

pub fn dump_text(name: &str) -> String {
    std::fs::read_to_string(corpus_dir().join(format!("{name}.sql"))).unwrap()
}

/// `GOLDENS.txt`: (sha256 of the golden, the dump's name, the golden file's path relative to the corpus).
pub fn goldens() -> Vec<(String, String, String)> {
    std::fs::read_to_string(corpus_dir().join("GOLDENS.txt"))
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let mut p = l.split_whitespace();
            let hash = p.next().unwrap().to_owned();
            let dump = p.next().unwrap().trim_end_matches(".sql").to_owned();
            let file = p.next().unwrap().to_owned();
            (hash, dump, file)
        })
        .collect()
}

pub fn golden_of(dump: &str) -> String {
    let (_, _, file) = goldens().into_iter().find(|(_, d, _)| d == dump).unwrap();
    std::fs::read_to_string(corpus_dir().join(file)).unwrap()
}

/// **A thread's registry of the baseline alone** (what 0.15.0 and 0.16.0 knew) for as long as the value lives: the tests of the machinery's own contract
/// (a failure half way, two openers, the room, a damaged record) hold it on a registry of one migration, so that they are about the machinery and
/// the baseline, not about whatever migration comes after. The proofs of migration 2 are in `handle_keys.rs` and `version_2.rs`.
#[allow(dead_code)]
pub struct OnlyTheBaseline;

#[allow(dead_code)]
impl OnlyTheBaseline {
    pub fn on() -> Self {
        planeter_store_sqlite::testing::use_test_registry(Some(
            planeter_store_sqlite::testing::TestRegistry::BaselineOnly,
        ));
        Self
    }
}

impl Drop for OnlyTheBaseline {
    fn drop(&mut self) {
        planeter_store_sqlite::testing::use_test_registry(None);
    }
}

/// A scratch directory of one test, empty.
pub fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("migrations-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A database file made from a dump (in WAL mode: every release set it at its first open, and a dump does not carry the header).
pub fn load_dump(text: &str, db: &Path) {
    let c = Connection::open(db).unwrap();
    // (A dump creates and fills table by table, a child before its parent's table exists: the bundled SQLite enforces foreign keys by default.)
    c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys = OFF;")
        .unwrap();
    c.execute_batch(text).unwrap();
}

pub fn file_from_dump(name: &str, dir: &Path) -> PathBuf {
    let db = dir.join("state.db");
    load_dump(&dump_text(name), &db);
    db
}

// ------------------------------------------------------------------------------------------------------------------ the measure of a write

/// An idle connection that keeps the log alive and empty, so that what an open writes to the file or to the log can be measured by sizes.
pub struct Observer {
    pub conn: Connection,
    path: PathBuf,
}

impl Observer {
    pub fn new(path: &Path) -> Self {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
        conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
            .unwrap();
        Self {
            conn,
            path: path.to_path_buf(),
        }
    }

    fn wal(&self) -> PathBuf {
        let mut s = self.path.as_os_str().to_owned();
        s.push("-wal");
        PathBuf::from(s)
    }

    /// The bytes of the file, and the length of its log.
    pub fn measure(&self) -> Measure {
        Measure {
            file: std::fs::read(&self.path).unwrap(),
            log: std::fs::metadata(self.wal()).map_or(0, |m| m.len()),
        }
    }
}

#[derive(PartialEq, Eq)]
pub struct Measure {
    pub file: Vec<u8>,
    pub log: u64,
}

impl std::fmt::Debug for Measure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "file {} bytes, log {} bytes", self.file.len(), self.log)
    }
}

impl Measure {
    /// What was written between two measures (the file's growth, and the log's; bytes that changed in place count as the file's length).
    pub fn written_since(&self, before: &Measure) -> u64 {
        let grown = self.file.len().saturating_sub(before.file.len()) as u64;
        grown + self.log.saturating_sub(before.log)
    }
}

// --------------------------------------------------------------------------------------------------------------------------- the rows

/// `{table: (columns, rows)}`: every row as text (sorted), for comparing a file with itself or with its dump.
pub type Rows = BTreeMap<String, (Vec<String>, Vec<Vec<String>>)>;

pub fn rows_in(conn: &Connection) -> Rows {
    let mut out = Rows::new();
    let names: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    for name in names {
        let q = format!("\"{}\"", name.replace('"', "\"\""));
        let cols: Vec<String> = conn
            .prepare(&format!("PRAGMA table_info({q})"))
            .unwrap()
            .query_map([], |r| r.get(1))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let mut stmt = conn.prepare(&format!("SELECT * FROM {q}")).unwrap();
        let n = cols.len();
        let mut rows: Vec<Vec<String>> = stmt
            .query_map([], |r| {
                (0..n)
                    .map(|i| r.get::<_, Value>(i).map(|v| format!("{v:?}")))
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .unwrap()
            .map(Result::unwrap)
            .collect();
        rows.sort();
        out.insert(name, (cols, rows));
    }
    out
}

/// What an adoption may change in the rows of a dump, and nothing else: tables the migration makes are new; `sessions` is gone; a table that had a
/// column added keeps its old columns' values; **the columns the steps fill** hold values now. Returns the sentences of what differs beyond that.
pub fn rows_beyond_the_steps(before: &Rows, after: &Rows) -> Vec<String> {
    let mut problems = Vec::new();
    for (table, (cols, rows)) in before {
        if table == "sessions" {
            if after.contains_key(table) {
                problems.push("`sessions` is still there".to_owned());
            }
            continue;
        }
        let Some((acols, arows)) = after.get(table) else {
            problems.push(format!("table {table} is gone"));
            continue;
        };
        // Project the file's rows to the columns the dump had, in the dump's order.
        let idx: Vec<Option<usize>> = cols
            .iter()
            .map(|c| acols.iter().position(|a| a == c))
            .collect();
        if idx.iter().any(Option::is_none) {
            problems.push(format!("table {table} lost a column"));
            continue;
        }
        let mut projected: Vec<Vec<String>> = arows
            .iter()
            .map(|r| idx.iter().map(|i| r[i.unwrap()].clone()).collect())
            .collect();
        projected.sort();
        let mut expected = rows.clone();
        expected.sort();
        // `tokens.id` is a random value the steps give a token that has none: it is not compared where the dump had none.
        if projected != expected {
            problems.push(format!("table {table}: the rows differ"));
        }
    }
    problems
}

// ----------------------------------------------------------------------------------------------------------------------- the fingerprint

#[derive(Clone, PartialEq, Eq, Debug)]
enum Tok {
    Space(String),
    Comment,
    Str(String),
    Ident(String),
    Word(String),
    Punct(char),
}

impl Tok {
    fn text(&self) -> &str {
        match self {
            Tok::Space(s) | Tok::Str(s) | Tok::Ident(s) | Tok::Word(s) => s,
            Tok::Comment => "",
            Tok::Punct(_) => unreachable!("punct is handled by the caller"),
        }
    }
}

fn tokens(sql: &str) -> Vec<Tok> {
    let c: Vec<char> = sql.chars().collect();
    let n = c.len();
    let starts = |i: usize, s: &str| {
        s.chars()
            .enumerate()
            .all(|(k, ch)| c.get(i + k) == Some(&ch))
    };
    let find = |from: usize, ch: char| (from..n).find(|&k| c[k] == ch);
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let ch = c[i];
        let j;
        if ch.is_whitespace() {
            let mut k = i;
            while k < n && c[k].is_whitespace() {
                k += 1;
            }
            out.push(Tok::Space(c[i..k].iter().collect()));
            j = k;
        } else if ch == '-' && starts(i, "--") {
            j = find(i, '\n').unwrap_or(n);
            out.push(Tok::Comment);
        } else if ch == '/' && starts(i, "/*") {
            let mut end = None;
            let mut k = i + 2;
            while k + 1 < n {
                if c[k] == '*' && c[k + 1] == '/' {
                    end = Some(k);
                    break;
                }
                k += 1;
            }
            j = end.map_or(n, |e| e + 2);
            out.push(Tok::Comment);
        } else if ch == '\'' || ch == '"' || ch == '`' {
            let mut k = i + 1;
            while k < n {
                if c[k] == ch {
                    if k + 1 < n && c[k + 1] == ch {
                        k += 2;
                        continue;
                    }
                    break;
                }
                k += 1;
            }
            let text: String = c[i..(k + 1).min(n)].iter().collect();
            out.push(if ch == '\'' {
                Tok::Str(text)
            } else {
                Tok::Ident(text)
            });
            i = k + 1;
            continue;
        } else if ch == '[' {
            let k = find(i, ']').unwrap_or(n - 1);
            out.push(Tok::Ident(c[i..=k].iter().collect()));
            i = k + 1;
            continue;
        } else if ch.is_alphanumeric() || ch == '_' {
            let mut k = i;
            while k < n && (c[k].is_alphanumeric() || c[k] == '_') {
                k += 1;
            }
            out.push(Tok::Word(c[i..k].iter().collect()));
            j = k;
        } else {
            out.push(Tok::Punct(ch));
            j = i + 1;
        }
        i = j;
    }
    out
}

fn collapse(toks: &[Tok]) -> String {
    let mut out = String::new();
    let mut space = false;
    for t in toks {
        match t {
            Tok::Comment | Tok::Space(_) => {
                space = true;
                continue;
            }
            _ => {}
        }
        if space && !out.is_empty() {
            out.push(' ');
        }
        space = false;
        match t {
            Tok::Punct(p) => out.push(*p),
            other => out.push_str(other.text()),
        }
    }
    out
}

fn is_word(t: &Tok, w: &str) -> bool {
    matches!(t, Tok::Word(x) if x.eq_ignore_ascii_case(w))
}

fn checks_of(sql: &str) -> Vec<String> {
    let toks: Vec<Tok> = tokens(sql)
        .into_iter()
        .filter(|t| *t != Tok::Comment)
        .collect();
    let mut found = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if is_word(&toks[i], "CHECK") {
            let mut j = i + 1;
            while j < toks.len() && matches!(toks[j], Tok::Space(_)) {
                j += 1;
            }
            if j < toks.len() && toks[j] == Tok::Punct('(') {
                let (mut depth, mut k) = (0, j);
                while k < toks.len() {
                    if toks[k] == Tok::Punct('(') {
                        depth += 1;
                    } else if toks[k] == Tok::Punct(')') {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    k += 1;
                }
                assert!(depth == 0, "an unbalanced CHECK");
                found.push(collapse(&toks[j + 1..k]));
                i = k;
            }
        }
        i += 1;
    }
    found.sort();
    found
}

fn where_of(sql: &str) -> Option<String> {
    let toks: Vec<Tok> = tokens(sql)
        .into_iter()
        .filter(|t| *t != Tok::Comment)
        .collect();
    let (mut depth, mut closed) = (0, None);
    for (i, t) in toks.iter().enumerate() {
        if *t == Tok::Punct('(') {
            depth += 1;
        } else if *t == Tok::Punct(')') {
            depth -= 1;
            if depth == 0 {
                closed = Some(i);
                break;
            }
        }
    }
    let rest = &toks[closed? + 1..];
    let w = rest.iter().position(|t| is_word(t, "WHERE"))?;
    Some(collapse(&rest[w + 1..]))
}

fn has_word(sql: &str, word: &str) -> bool {
    tokens(sql).iter().any(|t| is_word(t, word))
}

/// The JSON the form is written in: keys sorted, two-space indent, no non-ASCII escaped, a final newline (Python's `json.dumps(sort_keys=True,
/// indent=2, ensure_ascii=False)`; `serde_json`'s map keeps insertion order under a feature another crate may switch on, so the writer is here).
#[derive(Clone, Debug)]
enum J {
    Null,
    Int(i64),
    Str(String),
    Arr(Vec<J>),
    Obj(BTreeMap<String, J>),
}

fn escape(s: &str, ascii: bool) -> String {
    let mut o = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            '\u{8}' => o.push_str("\\b"),
            '\u{c}' => o.push_str("\\f"),
            c if (c as u32) < 0x20 || (ascii && (c as u32) > 0x7e) => {
                if (c as u32) > 0xffff {
                    let v = c as u32 - 0x10000;
                    let _ = write!(
                        o,
                        "\\u{:04x}\\u{:04x}",
                        0xd800 + (v >> 10),
                        0xdc00 + (v & 0x3ff)
                    );
                } else {
                    let _ = write!(o, "\\u{:04x}", c as u32);
                }
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn write(j: &J, indent: usize, out: &mut String) {
    let pad = |n: usize| " ".repeat(n * 2);
    match j {
        J::Null => out.push_str("null"),
        J::Int(i) => {
            let _ = write!(out, "{i}");
        }
        J::Str(s) => out.push_str(&escape(s, false)),
        J::Arr(a) if a.is_empty() => out.push_str("[]"),
        J::Arr(a) => {
            out.push_str("[\n");
            for (k, x) in a.iter().enumerate() {
                out.push_str(&pad(indent + 1));
                write(x, indent + 1, out);
                out.push_str(if k + 1 < a.len() { ",\n" } else { "\n" });
            }
            out.push_str(&pad(indent));
            out.push(']');
        }
        J::Obj(m) if m.is_empty() => out.push_str("{}"),
        J::Obj(m) => {
            out.push_str("{\n");
            for (k, (key, x)) in m.iter().enumerate() {
                out.push_str(&pad(indent + 1));
                out.push_str(&escape(key, false));
                out.push_str(": ");
                write(x, indent + 1, out);
                out.push_str(if k + 1 < m.len() { ",\n" } else { "\n" });
            }
            out.push_str(&pad(indent));
            out.push('}');
        }
    }
}

fn obj(pairs: Vec<(&str, J)>) -> J {
    J::Obj(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn opt(s: Option<String>) -> J {
    s.map_or(J::Null, J::Str)
}

fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Python's `json.dumps(dict, sort_keys=True)` of a foreign key, which is how the form orders them (a plain string compare of that text).
fn fk_sort_key(
    from: &str,
    table: &str,
    to: &Option<String>,
    on_update: &str,
    on_delete: &str,
) -> String {
    let s = |x: &str| escape(x, true);
    let to = to.as_deref().map_or("null".to_owned(), s);
    format!(
        "{{\"from\": {}, \"on_delete\": {}, \"on_update\": {}, \"table\": {}, \"to\": {}}}",
        s(from),
        s(on_delete),
        s(on_update),
        s(table),
        to
    )
}

/// One row of `PRAGMA index_xinfo`: (cid, name, desc, collation, key).
type IndexColumn = (i64, Option<String>, i64, Option<String>, i64);

/// The fingerprint of a database, in the canonical JSON of `fingerprint.py` (a final newline included).
pub fn fingerprint(conn: &Connection) -> String {
    let master: Vec<(String, String, String, Option<String>)> = conn
        .prepare("SELECT type, name, tbl_name, sql FROM sqlite_master ORDER BY name")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    for (kind, name, _, _) in &master {
        assert!(
            matches!(kind.as_str(), "table" | "index" | "trigger"),
            "a {kind} ({name}) has no place in the fingerprint"
        );
    }
    let sql_of: BTreeMap<&str, &Option<String>> =
        master.iter().map(|(_, n, _, s)| (n.as_str(), s)).collect();
    let flags: BTreeMap<String, (i64, i64)> = conn
        .prepare("PRAGMA table_list")
        .unwrap()
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(4)?,
                r.get::<_, i64>(5)?,
            ))
        })
        .unwrap()
        .map(Result::unwrap)
        .filter(|(schema, ..)| schema == "main")
        .map(|(_, name, wr, strict)| (name, (wr, strict)))
        .collect();
    let (mut tables, mut indexes, mut triggers) =
        (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
    for (kind, name, tbl, sql) in &master {
        if kind == "table" && !name.starts_with("sqlite_") {
            let q = quote(name);
            let sql_text = sql.clone().unwrap_or_default();
            assert!(
                !has_word(&sql_text, "DEFERRABLE"),
                "table {name} has a DEFERRABLE foreign key: not in this form"
            );
            let mut cols: Vec<(String, J)> = conn
                .prepare(&format!("PRAGMA table_xinfo({q})"))
                .unwrap()
                .query_map([], |r| {
                    let ctype: Option<String> = r.get(2)?;
                    let name: String = r.get(1)?;
                    Ok((
                        name.clone(),
                        obj(vec![
                            ("name", J::Str(name)),
                            ("type", J::Str(ctype.unwrap_or_default().to_uppercase())),
                            ("notnull", J::Int(r.get(3)?)),
                            ("default", opt(r.get::<_, Option<String>>(4)?)),
                            ("pk", J::Int(r.get(5)?)),
                            ("hidden", J::Int(r.get(6)?)),
                        ]),
                    ))
                })
                .unwrap()
                .map(Result::unwrap)
                .collect();
            cols.sort_by(|a, b| a.0.cmp(&b.0));
            let mut fks: Vec<(String, J)> = conn
                .prepare(&format!("PRAGMA foreign_key_list({q})"))
                .unwrap()
                .query_map([], |r| {
                    let table: String = r.get(2)?;
                    let from: String = r.get(3)?;
                    let to: Option<String> = r.get(4)?;
                    let on_update: String = r.get(5)?;
                    let on_delete: String = r.get(6)?;
                    let key = fk_sort_key(&from, &table, &to, &on_update, &on_delete);
                    Ok((
                        key,
                        obj(vec![
                            ("from", J::Str(from)),
                            ("table", J::Str(table)),
                            ("to", opt(to)),
                            ("on_update", J::Str(on_update)),
                            ("on_delete", J::Str(on_delete)),
                        ]),
                    ))
                })
                .unwrap()
                .map(Result::unwrap)
                .collect();
            fks.sort_by(|a, b| a.0.cmp(&b.0));
            let (wr, strict) = flags.get(name).copied().unwrap_or((0, 0));
            tables.insert(
                name.clone(),
                obj(vec![
                    (
                        "autoincrement",
                        J::Int(i64::from(has_word(&sql_text, "AUTOINCREMENT"))),
                    ),
                    (
                        "checks",
                        J::Arr(checks_of(&sql_text).into_iter().map(J::Str).collect()),
                    ),
                    ("columns", J::Arr(cols.into_iter().map(|c| c.1).collect())),
                    (
                        "foreign_keys",
                        J::Arr(fks.into_iter().map(|f| f.1).collect()),
                    ),
                    ("strict", J::Int(strict)),
                    ("without_rowid", J::Int(wr)),
                ]),
            );
            let index_list: Vec<(String, i64)> = conn
                .prepare(&format!("PRAGMA index_list({q})"))
                .unwrap()
                .query_map([], |r| Ok((r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            for (iname, unique) in index_list {
                let iq = quote(&iname);
                let mut columns = Vec::new();
                let mut names = Vec::new();
                let xinfo: Vec<IndexColumn> = conn
                    .prepare(&format!("PRAGMA index_xinfo({iq})"))
                    .unwrap()
                    .query_map([], |r| {
                        Ok((r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
                    })
                    .unwrap()
                    .map(Result::unwrap)
                    .collect();
                for (cid, cname, desc, coll, key) in xinfo {
                    if key == 0 {
                        continue;
                    }
                    assert!(
                        cid != -2 && cname.is_some(),
                        "index {iname} has an expression: not in this form"
                    );
                    let cname = cname.unwrap();
                    names.push(cname.clone());
                    columns.push(obj(vec![
                        ("name", J::Str(cname)),
                        ("collation", opt(coll)),
                        ("desc", J::Int(desc)),
                    ]));
                }
                let shown = if iname.starts_with("sqlite_autoindex_") {
                    format!("autoindex({name}:{})", names.join(","))
                } else {
                    iname.clone()
                };
                assert!(
                    !indexes.contains_key(&shown),
                    "two indexes are called {shown}"
                );
                let istmt = sql_of.get(iname.as_str()).and_then(|s| s.as_deref());
                indexes.insert(
                    shown,
                    obj(vec![
                        ("table", J::Str(name.clone())),
                        ("unique", J::Int(unique)),
                        ("columns", J::Arr(columns)),
                        ("where", istmt.and_then(where_of).map_or(J::Null, J::Str)),
                    ]),
                );
            }
        } else if kind == "trigger" {
            triggers.insert(
                name.clone(),
                obj(vec![
                    ("table", J::Str(tbl.clone())),
                    (
                        "sql",
                        J::Str(collapse(&tokens(sql.as_deref().unwrap_or_default()))),
                    ),
                ]),
            );
        }
    }
    let all = obj(vec![
        ("tables", J::Obj(tables)),
        ("indexes", J::Obj(indexes)),
        ("triggers", J::Obj(triggers)),
    ]);
    let mut out = String::new();
    write(&all, 0, &mut out);
    out.push('\n');
    out
}

/// The fingerprint of a dump (a database loaded from its text, in memory).
pub fn fingerprint_of_dump(text: &str) -> String {
    let c = Connection::open_in_memory().unwrap();
    c.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
    c.execute_batch(text).unwrap();
    fingerprint(&c)
}

/// Assert two fingerprints are equal; when they are not, say **which lines differ** (a fingerprint is 2,500 lines).
pub fn assert_same_fingerprint(got: &str, want: &str, what: &str) {
    if got == want {
        return;
    }
    let (g, w): (Vec<&str>, Vec<&str>) = (got.lines().collect(), want.lines().collect());
    let mut told = Vec::new();
    for (i, (a, b)) in g.iter().zip(w.iter()).enumerate() {
        if a != b && told.len() < 12 {
            told.push(format!("  line {}: got {a:?} want {b:?}", i + 1));
        }
    }
    panic!(
        "{what}: the fingerprints differ ({} and {} lines):\n{}",
        g.len(),
        w.len(),
        told.join("\n")
    );
}

/// Take one table's entry out of a canonical fingerprint (from its key line to the `},` that closes it). Used for the two tables a file may hold
/// that the corpus' fresh golden does not: the new record `schema_migrations` (0.15.0's one table more), and the rewrite's marker.
pub fn without_table(fp: &str, table: &str) -> String {
    let start = fp
        .find(&format!("    \"{table}\": {{"))
        .unwrap_or_else(|| panic!("no table {table}"));
    let close = "\n    },\n";
    let end = start + fp[start..].find(close).unwrap() + close.len();
    format!("{}{}", &fp[..start], &fp[end..])
}

/// One table's entry of a canonical fingerprint, as text.
pub fn table_entry(fp: &str, table: &str) -> String {
    let start = fp
        .find(&format!("    \"{table}\": {{"))
        .unwrap_or_else(|| panic!("no table {table}"));
    let close = "\n    }";
    let end = start + fp[start..].find(close).unwrap() + close.len();
    fp[start..end].to_owned()
}

/// The golden of **schema version 2** (the corpus' `corpus-v2/fingerprints/schema-version-2.json`: fresh 0.15.0 plus migration 2's shapes, made by
/// `tools/schema-corpus/version2.py` from the amendment's text, not from this program).
pub fn golden_v2() -> String {
    std::fs::read_to_string(corpus_dir().join("../corpus-v2/fingerprints/schema-version-2.json"))
        .unwrap()
}

/// **What a file the new code made looks like, in the fingerprint's terms:** the golden of schema version 2, complete (the record `schema_migrations`
/// is part of it). A file may also hold the rewrite's marker `pending_rewrite` (a first start that has not run yet), which the golden does not: it is
/// taken out before the comparison.
pub fn is_fresh_plus_the_record(fp: &str) -> Result<(), String> {
    let stripped = if fp.contains("    \"pending_rewrite\": {") {
        without_table(fp, "pending_rewrite")
    } else {
        fp.to_owned()
    };
    let want = golden_v2();
    if stripped == want {
        return Ok(());
    }
    let (g, w): (Vec<&str>, Vec<&str>) = (stripped.lines().collect(), want.lines().collect());
    let mut told = Vec::new();
    for (i, (a, b)) in g.iter().zip(w.iter()).enumerate() {
        if a != b && told.len() < 12 {
            told.push(format!("  line {}: got {a:?} want {b:?}", i + 1));
        }
    }
    Err(format!(
        "the fingerprints differ ({} and {} lines):\n{}",
        g.len(),
        w.len(),
        told.join("\n")
    ))
}

/// Assert the fingerprint of a file the program made or brought up is the golden of version 2.
pub fn assert_fresh(fp: &str, what: &str) {
    if let Err(e) = is_fresh_plus_the_record(fp) {
        panic!("{what}: {e}");
    }
}
