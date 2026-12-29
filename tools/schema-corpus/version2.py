#!/usr/bin/env python3
"""Version 2's golden, written from RFC 016 Amendment 3 (not from code), and the labelled collision variants (package F of Amendment 3).
Standard library only; run it with `python3 -I`.

    version2.py write DIR       write DIR/fingerprints/*.json, DIR/variants/*.sql, DIR/collisions.txt, DIR/GOLDENS.txt from DIR/fresh-0.15.0.sql
    version2.py check DIR       the same, into memory, and say which committed file differs (exit 1 when one does)
    version2.py --self-test     the readers of everything this tool writes (the committed files of `corpus-v2/` included)

`DIR` is `crates/planeter-store-sqlite/tests/fixtures/corpus-v2/`: **a directory of its own**, so that the Rust corpus test, which lists `corpus/GOLDENS.txt`
and runs every line of it as a dump of a release, does not meet a golden that has no dump (version 2 has no release yet: it is written from the
amendment, and migration 2 of 0.17.0 must reproduce it).

WHAT IT DOES

1. **Version 2's golden (F1).** It loads `fresh-0.15.0.sql` (a database that the *released* 0.15.0 made and nobody used: schema version 1), then applies
   **exactly what S-1 and S-2 of the amendment say and nothing else**, as the statements of `VERSION_2` below (the names of the objects are the
   architect's, written in the handoff; they are not to be changed here):
     S-1  `org_roles`, `teams`, `repositories` rebuilt with `org_key` / `org_key` / `owner_key` as `TEXT NOT NULL`, no `DEFAULT`, every old column,
          primary key and `UNIQUE (owner_kind, owner, name)` kept, the new column last; one non-unique index on each key
          (`org_roles_org_key`, `teams_org_key`, `repositories_owner_key`);
     S-2  the triggers `account_events_no_update` and `account_events_no_delete`;
          `schema_migrations` gets its second row (2, `handle_keys_and_account_log`).
   (The three tables are empty in the file, so "rebuilt" is a `DROP` and a `CREATE`; the standard rebuild of the migration, with rows copied, ends in the
   same schema, and which of the two made it is the thing the fingerprint does not see: that is the point of the golden.)
   Then it fingerprints the file with `fingerprint.py`. **Its reader is `--self-test`: it builds the file again and requires the committed golden, byte for
   byte, and that the difference from version 1's golden is exactly the objects above.**

2. **The collision variants (F2).** Three files built on top of `fresh-0.15.0.sql` (the *input* of migration 2: version 1 plus rows), by adding rows
   before the dump's `COMMIT;`. No release can make them; each carries the label the corpus's two other variants carry. `collisions.txt` says, for each, the
   keys that collide and in which tables. **Its reader is `--self-test`: it opens each variant, requires its fingerprint to be version 1's fresh
   fingerprint and nothing else, and requires the collisions found by folding every handle to ASCII lower case in Python to equal `collisions.txt`.**
   G's Rust test reads the same file.

THE COLLISION RULE (S-1, "the rule written in the trait"): no two of the four tables hold the same key for different principals. A *principal* is
`(kind, spelling)`: `accounts.user` and a repository's owner of kind `user` are users; `org_roles.org`, `teams.org` and a repository's owner of kind `org`
are organizations. Many rows naming one principal (two users with a role in `Acme`) are not a collision; one key held by two principals is, whether they
differ by case (`Acme` / `acme`) or by kind (`alice` the account / `alice` the organization). The key is `to_ascii_lowercase` (`handle_key`,
`planeter-core/src/creation.rs`), so here it is `ascii_lower` below and not Python's `str.lower` (which folds more).

THE FORMAT OF `collisions.txt` (read by `parse_collisions` here and by G's Rust test later): `#` lines and empty lines are comments; one line per
collision: `VARIANT<TAB>KEY<TAB>ENTRY<TAB>ENTRY…`, each entry `TABLE.COLUMN=SPELLING` (for `repositories.owner` the kind follows in brackets:
`repositories.owner[org]=ALICE`), entries sorted; lines sorted by variant then key."""
import hashlib
import importlib.util
import pathlib
import sqlite3
import sys

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
CORPUS_V2 = ROOT / "crates/planeter-store-sqlite/tests/fixtures/corpus-v2"
sys.dont_write_bytecode = True


def _load(name):
    spec = importlib.util.spec_from_file_location(name, HERE / f"{name}.py")
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


fingerprint = _load("fingerprint")

V1_DUMP = "fresh-0.15.0.sql"
V1_GOLDEN = "fingerprints/schema-0.15.0.json"
V2_GOLDEN = "fingerprints/schema-version-2.json"
V2_LABEL = "written from Amendment 3, not from code: migration 2 must reproduce it"

# ------------------------------------------------------------------------------------------------------------------------ version 2 (S-1, S-2)

VERSION_2 = [
    # S-1: the three tables, the old columns as version 1 has them (copied from `fresh-0.15.0.sql`), the new column last, NOT NULL, no DEFAULT.
    "DROP TABLE org_roles;",
    """CREATE TABLE org_roles (
    user TEXT NOT NULL,
    org  TEXT NOT NULL,
    role TEXT NOT NULL,                      -- 'member' | 'admin'
    org_key TEXT NOT NULL,
    PRIMARY KEY (user, org)
);""",
    "DROP TABLE teams;",
    """CREATE TABLE teams (
    team TEXT PRIMARY KEY,
    org  TEXT NOT NULL,
    org_key TEXT NOT NULL
);""",
    "DROP TABLE repositories;",
    """CREATE TABLE repositories (
    repo_id              TEXT PRIMARY KEY,
    owner_kind           TEXT NOT NULL,      -- 'user' | 'org'
    owner                TEXT NOT NULL,
    name                 TEXT NOT NULL,
    visibility           TEXT NOT NULL,      -- 'public' | 'internal' | 'private'
    created_at           INTEGER NOT NULL,
    prikk_format_version TEXT,
    path                 TEXT NOT NULL,
    proposals            TEXT NOT NULL DEFAULT 'members', state TEXT NOT NULL DEFAULT 'ready' CHECK (state IN ('creating', 'ready')),   -- 'members' | 'any-authenticated' (RFC 005 D-9)
    owner_key            TEXT NOT NULL,
    UNIQUE (owner_kind, owner, name)
);""",
    # S-1: one index on each key, not unique (the cross-table rule is the transaction's; one key in `org_roles` for two users of one organization is normal).
    "CREATE INDEX org_roles_org_key ON org_roles (org_key);",
    "CREATE INDEX teams_org_key ON teams (org_key);",
    "CREATE INDEX repositories_owner_key ON repositories (owner_key);",
    # S-2: the log cannot be changed by the engine.
    """CREATE TRIGGER account_events_no_update BEFORE UPDATE ON account_events
BEGIN SELECT RAISE(ABORT, 'account_events is append-only'); END;""",
    """CREATE TRIGGER account_events_no_delete BEFORE DELETE ON account_events
BEGIN SELECT RAISE(ABORT, 'account_events is append-only'); END;""",
    # The record: the second row. `applied_at` and `applied_by` are not in the fingerprint (it ignores rows); any valid value will do.
    "INSERT INTO schema_migrations (version, name, applied_at, applied_by) VALUES (2, 'handle_keys_and_account_log', 1798600000, '0.17.0');",
]

# What the difference between version 1's fingerprint and version 2's must be, path by path, and nothing else (the reader of the golden):
EXPECTED_DIFFERENCE = [
    ("/indexes/org_roles_org_key", "<absent>"),
    ("/indexes/repositories_owner_key", "<absent>"),
    ("/indexes/teams_org_key", "<absent>"),
    ("/tables/org_roles/columns/org_key", "<absent>"),
    ("/tables/repositories/columns/owner_key", "<absent>"),
    ("/tables/teams/columns/org_key", "<absent>"),
    ("/triggers/account_events_no_delete", "<absent>"),
    ("/triggers/account_events_no_update", "<absent>"),
]


def load_dump(text):
    db = sqlite3.connect(":memory:")
    db.executescript(text)
    return db


def version_2_db(v1_text):
    """The file of version 2: version 1's dump, then S-1 and S-2 and nothing else."""
    db = load_dump(v1_text)
    db.execute("PRAGMA foreign_keys = OFF")
    db.executescript("BEGIN;\n" + "\n".join(VERSION_2) + "\nCOMMIT;")
    return db


def golden_of(db):
    return fingerprint.canonical(fingerprint.fingerprint(db))


# ------------------------------------------------------------------------------------------------------------------------------ the variants (F2)

VARIANTS = {
    "org-role-equals-an-account": {
        "sql": [
            "INSERT INTO accounts (user, display_name, email, password_hash, created_at, handle_key, handle_collides) VALUES ('alice', 'Alice', NULL, NULL, 1798500001, 'alice', 0);",
            "INSERT INTO accounts (user, display_name, email, password_hash, created_at, handle_key, handle_collides) VALUES ('bob', 'Bob', NULL, NULL, 1798500002, 'bob', 0);",
            "INSERT INTO org_roles (user, org, role) VALUES ('bob', 'Alice', 'admin');",
            "INSERT INTO repositories (repo_id, owner_kind, owner, name, visibility, created_at, prikk_format_version, path, proposals, state) VALUES ('hand-made-repo-1', 'org', 'ALICE', 'tools', 'private', 1798500010, NULL, '/corpus/repos/ALICE/tools', 'members', 'ready');",
        ],
        "what": [
            "an account `alice`; a role in an organization `Alice` held by the account `bob`; a repository of kind `org` owned by `ALICE`.",
            "the labelled fact: the key `alice` is held by three principals (the account, the organization `Alice`, the organization `ALICE`).",
        ],
    },
    "two-orgs-differ-by-case": {
        "sql": [
            "INSERT INTO accounts (user, display_name, email, password_hash, created_at, handle_key, handle_collides) VALUES ('alice', 'Alice', NULL, NULL, 1798500001, 'alice', 0);",
            "INSERT INTO accounts (user, display_name, email, password_hash, created_at, handle_key, handle_collides) VALUES ('bob', 'Bob', NULL, NULL, 1798500002, 'bob', 0);",
            "INSERT INTO org_roles (user, org, role) VALUES ('alice', 'Acme', 'admin');",
            "INSERT INTO org_roles (user, org, role) VALUES ('bob', 'acme', 'member');",
            "INSERT INTO teams (team, org) VALUES ('hand-made-team-1', 'Acme');",
            "INSERT INTO teams (team, org) VALUES ('hand-made-team-2', 'acme');",
        ],
        "what": [
            "two organizations that differ only by case, `Acme` (a role of `alice`, a team) and `acme` (a role of `bob`, a team).",
            "the labelled fact: the key `acme` is held by two principals, in both organization tables.",
        ],
    },
    "repository-owner-equals-an-account": {
        "sql": [
            "INSERT INTO accounts (user, display_name, email, password_hash, created_at, handle_key, handle_collides) VALUES ('bob', 'Bob', NULL, NULL, 1798500002, 'bob', 0);",
            "INSERT INTO repositories (repo_id, owner_kind, owner, name, visibility, created_at, prikk_format_version, path, proposals, state) VALUES ('hand-made-repo-2', 'user', 'Bob', 'notes', 'private', 1798500020, NULL, '/corpus/repos/Bob/notes', 'members', 'ready');",
        ],
        "what": [
            "an account `bob`; a repository of kind `user` whose owner is `Bob` (this one can arise from a hand-edited file: the case of production relevance).",
            "the labelled fact: the key `bob` is held by two principals (the user `bob` and the user `Bob`).",
        ],
    },
}


def sha256_hex(data):
    return hashlib.sha256(data).hexdigest()


def split_dump(text):
    i = text.index("BEGIN TRANSACTION;")
    return text[:i].splitlines(), text[i:]


def variant_text(name, v1_text):
    """A variant: the real dump of the released 0.15.0 with rows added by SQL before the dump's own `COMMIT;`, labelled so in its header first."""
    spec = VARIANTS[name]
    header, body = split_dump(v1_text)
    first = lambda pat: next(l for l in header if l.startswith(pat))
    head = [
        "-- hand-made: a real dump with rows added by SQL; no release made this file",
        "-- (it is not a release's database: it is an INPUT of migration 2 of 0.17.0, made so that the collisions of RFC 016 Amendment 3 have rows to be found in;",
        "--  finding 2 of the amendment: no path of ours can make these rows)",
        f"-- starts from the real 0.15.0 dump of this directory ({V1_DUMP}, sha256 {sha256_hex(v1_text.encode('utf-8'))})",
        "--   " + first("-- release:")[3:],
        "--   " + first("-- planeter asset:")[3:],
        "--   " + first("-- build commit:")[3:],
        "-- how: the SQL below was run on the real dump, nothing else; the added rows sit before the COMMIT of the dump itself",
        "-- what was added (the SQL, exactly):",
    ]
    head += [f"--   {s}" for s in spec["sql"]]
    head += [f"-- {w}" for w in spec["what"]]
    head.append("-- load it:  sqlite3 FILE < this-file   (or Python's executescript); a dump does not carry the file's own pages or log")
    end = body.rindex("COMMIT;")
    return "\n".join(head) + "\n" + body[:end] + "\n".join(spec["sql"]) + "\n" + body[end:]


def ascii_lower(s):
    """`handle_key`: ASCII lower case only (Rust's `to_ascii_lowercase`; SQLite's `lower()` the same)."""
    return "".join(chr(ord(c) + 32) if "A" <= c <= "Z" else c for c in s)


def collisions_of(db):
    """{key: sorted [entry]} for every key held by two or more principals (see the rule in the docstring). An entry is `TABLE.COLUMN=SPELLING`."""
    held = {}  # key -> {(kind, spelling): set(entries)}

    def add(kind, spelling, entry):
        held.setdefault(ascii_lower(spelling), {}).setdefault((kind, spelling), set()).add(entry)

    for (u,) in db.execute("SELECT user FROM accounts"):
        add("user", u, f"accounts.user={u}")
    for (o,) in db.execute("SELECT org FROM org_roles"):
        add("org", o, f"org_roles.org={o}")
    for (o,) in db.execute("SELECT org FROM teams"):
        add("org", o, f"teams.org={o}")
    for kind, owner in db.execute("SELECT owner_kind, owner FROM repositories"):
        add(kind, owner, f"repositories.owner[{kind}]={owner}")
    return {k: sorted(e for ents in p.values() for e in ents) for k, p in sorted(held.items()) if len(p) > 1}


def render_collisions(found):
    out = [
        "# What each collision variant of corpus-v2/variants/ holds, found by folding every handle to ASCII lower case (tools/schema-corpus/version2.py).",
        "# VARIANT<TAB>KEY<TAB>ENTRY<TAB>ENTRY...   one line per key held by two or more principals; ENTRY = TABLE.COLUMN=SPELLING",
        "# (repositories.owner carries the owner's kind in brackets). A principal is (kind, spelling): one organization named by many rows is not a collision.",
        "# Read by tools/schema-corpus/version2.py --self-test, and by G's Rust test of migration 2 (the count of collisions it reports).",
    ]
    for name in sorted(found):
        for key, entries in found[name].items():
            out.append("\t".join([name, key] + entries))
    return "\n".join(out) + "\n"


def parse_collisions(text):
    out = {}
    for line in text.splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        name, key, *entries = line.split("\t")
        out.setdefault(name, {})[key] = entries
    return out


# ------------------------------------------------------------------------------------------------------------------------------ what is written


def made(corpus):
    """Every file of `corpus-v2/` that this tool writes, from `fresh-0.15.0.sql`: {relative path: text}."""
    v1_text = (corpus / V1_DUMP).read_text(encoding="utf-8")
    v1_golden = golden_of(load_dump(v1_text))
    files = {V1_GOLDEN: v1_golden, V2_GOLDEN: golden_of(version_2_db(v1_text))}
    found = {}
    for name in VARIANTS:
        text = variant_text(name, v1_text)
        files[f"variants/{name}.sql"] = text
        found[name] = collisions_of(load_dump(text))
    files["collisions.txt"] = render_collisions(found)
    lines = [
        "# The fingerprint of each file of corpus-v2/, by tools/schema-corpus/fingerprint.py (one file per distinct schema). Same columns as ../corpus/GOLDENS.txt:",
        "# sha256 of the canonical JSON, the file, the golden file that holds it. This directory is read by tools/schema-corpus/version2.py, not yet by the Rust tests.",
        "# `fresh-0.15.0.sql` is a database made by the released 0.15.0 binary and never used (schema version 1): the INPUT of migration 2.",
        "# The three variants are version 1 plus rows (hand-made, no release made them): their schema is version 1's golden.",
    ]
    rows = [(V1_DUMP, V1_GOLDEN)] + [(f"variants/{n}.sql", V1_GOLDEN) for n in VARIANTS]
    for dump, golden in rows:
        lines.append(f"{sha256_hex(files[golden].encode('utf-8'))}  {dump}  {golden}")
    lines.append(f"# {V2_LABEL}")
    lines.append(f"{sha256_hex(files[V2_GOLDEN].encode('utf-8'))}  version-2  {V2_GOLDEN}")
    files["GOLDENS.txt"] = "\n".join(lines) + "\n"
    return files


def write(corpus):
    for rel, text in made(corpus).items():
        p = corpus / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text, encoding="utf-8")
        print(f"wrote {rel} ({len(text)} bytes)")


def check(corpus):
    bad = 0
    for rel, text in made(corpus).items():
        p = corpus / rel
        same = p.exists() and p.read_text(encoding="utf-8") == text
        print(f"{'same     ' if same else 'DIFFERENT'} {rel}")
        bad += not same
    return 1 if bad else 0


# ------------------------------------------------------------------------------------------------------------------------------------ self-test


def self_test():
    import tempfile
    import unittest

    v1_text = (CORPUS_V2 / V1_DUMP).read_text(encoding="utf-8")
    v1_golden = (CORPUS_V2 / V1_GOLDEN).read_text(encoding="utf-8")
    v2_golden = (CORPUS_V2 / V2_GOLDEN).read_text(encoding="utf-8")
    committed = parse_collisions((CORPUS_V2 / "collisions.txt").read_text(encoding="utf-8"))

    class Version2(unittest.TestCase):
        def test_the_golden_is_the_file_this_script_builds_byte_for_byte(self):
            self.assertEqual(golden_of(version_2_db(v1_text)), v2_golden)

        def test_every_committed_file_is_what_the_script_writes(self):
            for rel, text in made(CORPUS_V2).items():
                self.assertEqual((CORPUS_V2 / rel).read_text(encoding="utf-8"), text, rel)

        def test_goldens_txt_holds_the_sha256_of_each_golden_and_says_what_version_2_is(self):
            text = (CORPUS_V2 / "GOLDENS.txt").read_text(encoding="utf-8")
            self.assertIn(f"# {V2_LABEL}", text)
            rows = [l.split() for l in text.splitlines() if l and not l.startswith("#")]
            self.assertEqual(len(rows), 5)
            for digest, name, golden in rows:
                self.assertEqual(sha256_hex((CORPUS_V2 / golden).read_bytes()), digest, name)
            self.assertEqual([r[1] for r in rows if r[2] == V2_GOLDEN], ["version-2"])

        def test_the_difference_from_version_1_is_exactly_the_objects_of_s1_and_s2(self):
            import json

            diff = fingerprint.differences(json.loads(v1_golden), json.loads(v2_golden))
            got = sorted((p, a) for p, a, _ in diff)
            self.assertEqual(got, EXPECTED_DIFFERENCE)

        def test_the_two_triggers_and_the_three_key_indexes_are_in_the_golden(self):
            import json

            f = json.loads(v2_golden)
            self.assertEqual(sorted(t for t in f["triggers"] if t.startswith("account_events_")), ["account_events_no_delete", "account_events_no_update"])
            for name in f["triggers"]:
                if name.startswith("account_events_"):
                    self.assertEqual(f["triggers"][name]["table"], "account_events")
                    self.assertIn("RAISE(ABORT, 'account_events is append-only')", f["triggers"][name]["sql"])
            for index, table, column in [
                ("org_roles_org_key", "org_roles", "org_key"),
                ("teams_org_key", "teams", "org_key"),
                ("repositories_owner_key", "repositories", "owner_key"),
            ]:
                i = f["indexes"][index]
                self.assertEqual((i["table"], i["unique"], i["where"], [c["name"] for c in i["columns"]]), (table, 0, None, [column]))

        def test_the_three_keys_are_text_not_null_without_a_default(self):
            import json

            f = json.loads(v2_golden)["tables"]
            for table, column in [("org_roles", "org_key"), ("teams", "org_key"), ("repositories", "owner_key")]:
                c = next(c for c in f[table]["columns"] if c["name"] == column)
                self.assertEqual((c["type"], c["notnull"], c["default"], c["pk"]), ("TEXT", 1, None, 0))

        def test_the_unique_of_repositories_and_every_primary_key_stay(self):
            import json

            v1, v2 = json.loads(v1_golden), json.loads(v2_golden)
            self.assertIn("autoindex(repositories:owner_kind,owner,name)", v2["indexes"])
            for table in ("org_roles", "teams", "repositories"):
                old = [(c["name"], c["pk"]) for c in v1["tables"][table]["columns"]]
                new = [(c["name"], c["pk"]) for c in v2["tables"][table]["columns"] if c["name"] not in ("org_key", "owner_key")]
                self.assertEqual(old, new, table)
            for name, i in v1["indexes"].items():
                if i["table"] in ("org_roles", "teams", "repositories"):
                    self.assertEqual(v2["indexes"][name], i, name)

        def test_the_schema_migrations_table_has_two_rows_and_the_second_has_the_amendments_name(self):
            db = version_2_db(v1_text)
            self.assertEqual([(v, n) for v, n, _, _ in db.execute("SELECT * FROM schema_migrations ORDER BY version")], [(1, "baseline"), (2, "handle_keys_and_account_log")])

        def test_the_triggers_work_the_way_the_golden_says(self):
            db = version_2_db(v1_text)
            db.execute("INSERT INTO account_events (account, kind, \"by\", at) VALUES ('alice', 'created', 'operator', 1)")
            for statement in ("UPDATE account_events SET detail = 'x'", "DELETE FROM account_events"):
                with self.assertRaises(sqlite3.IntegrityError) as e:
                    db.execute(statement)
                self.assertIn("account_events is append-only", str(e.exception))
            # a column that has no default refuses a row that has no key
            with self.assertRaises(sqlite3.IntegrityError):
                db.execute("INSERT INTO teams (team, org) VALUES ('t', 'Acme')")

        def test_a_drift_of_the_script_is_seen(self):
            # (the control of the reader: change one statement and the golden no longer matches)
            changed = [s.replace("CREATE INDEX teams_org_key ON teams (org_key);", "CREATE UNIQUE INDEX teams_org_key ON teams (org_key);") for s in VERSION_2]
            self.assertNotEqual(changed, VERSION_2)
            global_before = list(VERSION_2)
            try:
                VERSION_2[:] = changed
                self.assertNotEqual(golden_of(version_2_db(v1_text)), v2_golden)
            finally:
                VERSION_2[:] = global_before
            self.assertEqual(golden_of(version_2_db(v1_text)), v2_golden)

    class Variants(unittest.TestCase):
        def test_each_variant_says_what_it_is_first(self):
            for name in VARIANTS:
                head = (CORPUS_V2 / f"variants/{name}.sql").read_text(encoding="utf-8").splitlines()[0]
                self.assertEqual(head, "-- hand-made: a real dump with rows added by SQL; no release made this file")

        def test_each_variants_fingerprint_is_version_1s_and_nothing_else(self):
            for name in VARIANTS:
                db = load_dump((CORPUS_V2 / f"variants/{name}.sql").read_text(encoding="utf-8"))
                self.assertEqual(golden_of(db), v1_golden, name)
                self.assertEqual(fingerprint.differences(fingerprint.fingerprint(db), fingerprint.fingerprint(load_dump(v1_text))), [], name)

        def test_the_variants_are_the_fresh_file_plus_the_rows_and_only_them(self):
            fresh = load_dump(v1_text)
            for name, spec in VARIANTS.items():
                db = load_dump((CORPUS_V2 / f"variants/{name}.sql").read_text(encoding="utf-8"))
                for (table,) in fresh.execute("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'").fetchall():
                    a = fresh.execute(f'SELECT count(*) FROM "{table}"').fetchone()[0]
                    b = db.execute(f'SELECT count(*) FROM "{table}"').fetchone()[0]
                    added = sum(1 for s in spec["sql"] if s.startswith(f"INSERT INTO {table} "))
                    self.assertEqual(b - a, added, f"{name}: {table}")

        def test_the_collisions_found_by_lower_equal_collisions_txt(self):
            self.assertEqual(sorted(committed), sorted(VARIANTS))
            for name in VARIANTS:
                db = load_dump((CORPUS_V2 / f"variants/{name}.sql").read_text(encoding="utf-8"))
                self.assertEqual(collisions_of(db), committed[name], name)

        def test_the_fresh_file_and_a_second_organization_row_are_not_collisions(self):
            self.assertEqual(collisions_of(load_dump(v1_text)), {})
            db = load_dump(v1_text)
            db.executescript(
                "INSERT INTO accounts (user, display_name, handle_key) VALUES ('carol', 'Carol', 'carol');"
                "INSERT INTO org_roles (user, org, role) VALUES ('carol', 'Acme', 'admin');"
                "INSERT INTO org_roles (user, org, role) VALUES ('dave', 'Acme', 'member');"
                "INSERT INTO teams (team, org) VALUES ('t1', 'Acme');"
                "INSERT INTO repositories (repo_id, owner_kind, owner, name, visibility, created_at, path) VALUES ('r', 'user', 'carol', 'x', 'private', 1, '/p');"
                "INSERT INTO repositories (repo_id, owner_kind, owner, name, visibility, created_at, path) VALUES ('s', 'org', 'Acme', 'y', 'private', 1, '/q');"
            )
            self.assertEqual(collisions_of(db), {})

        def test_one_key_held_by_a_user_and_an_organization_is_a_collision_even_in_the_same_case(self):
            db = load_dump(v1_text)
            db.executescript(
                "INSERT INTO accounts (user, display_name, handle_key) VALUES ('acme', 'Acme', 'acme');"
                "INSERT INTO org_roles (user, org, role) VALUES ('acme', 'acme', 'admin');"
            )
            self.assertEqual(collisions_of(db), {"acme": ["accounts.user=acme", "org_roles.org=acme"]})

        def test_the_fold_is_ascii_only(self):
            self.assertEqual(ascii_lower("AcMe-Ä_9"), "acme-Ä_9")

        def test_collisions_txt_round_trips(self):
            found = {n: collisions_of(load_dump(variant_text(n, v1_text))) for n in VARIANTS}
            self.assertEqual(parse_collisions(render_collisions(found)), found)

        def test_a_variant_is_rebuilt_from_the_fresh_file_in_a_scratch_directory_the_same_way(self):
            with tempfile.TemporaryDirectory() as d:
                d = pathlib.Path(d)
                (d / V1_DUMP).write_text(v1_text, encoding="utf-8")
                self.assertEqual(made(d), made(CORPUS_V2))

    suite = unittest.TestSuite()
    for case in (Version2, Variants):
        suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(case))
    result = unittest.TextTestRunner(verbosity=1).run(suite)
    sys.exit(0 if result.wasSuccessful() else 1)


def main():
    args = sys.argv[1:]
    if args == ["--self-test"]:
        self_test()
    elif len(args) == 2 and args[0] in ("write", "check"):
        corpus = pathlib.Path(args[1])
        if args[0] == "write":
            write(corpus)
        else:
            sys.exit(check(corpus))
    else:
        sys.exit(__doc__.split("WHAT IT DOES")[0])


if __name__ == "__main__":
    main()
