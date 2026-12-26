#!/usr/bin/env python3
"""The schema fingerprint of a database: what it *is*, in a canonical JSON that ignores order. Standard library only; run it with `python3 -I`.

    fingerprint.py FILE                  print the fingerprint of a database file (or of a text dump of one: `FILE.sql`)
    fingerprint.py --diff A B            print the paths where two fingerprints differ (A and B are database files, dumps or fingerprint JSON)
    fingerprint.py --self-test

The form is fixed by `rfcs/handoffs/016-storage/schema-corpus-handoff-v1.md` §2, and package C implements the same form in Rust and is held to the
goldens of this tool. It is built from SQLite's own answers (`sqlite_master`, `PRAGMA table_xinfo`, `foreign_key_list`, `index_list`, `index_xinfo`)
and, for the two things the pragmas do not give (a `CHECK` expression, a partial index's `WHERE`), from the stored SQL text, read by a small scanner
that knows strings, quoted names and comments.

THE FORM (the key order of every object is sorted; the file is indented by two spaces and ends with a newline):

  {"tables":   {NAME: {"autoincrement", "checks": [...], "columns": [...], "foreign_keys": [...], "strict", "without_rowid"}},
   "indexes":  {NAME: {"table", "unique", "columns": [{"name", "collation", "desc"}], "where"}},
   "triggers": {NAME: {"table", "sql"}}}

  tables    every `sqlite_master` row of type `table` whose name does not start with `sqlite_`.
  columns   sorted by name: {name, type (upper case), notnull (0/1), default (SQLite's own text, or null), pk (the place in the primary key, 0
            for none), hidden} from `PRAGMA table_xinfo`.
  foreign_keys   sorted: {from, table, to, on_update, on_delete} from `PRAGMA foreign_key_list` (`to` is null when the key names the parent's
            primary key without columns).
  autoincrement, strict, without_rowid   0/1 (as every flag of this form): the first from the table's SQL (the word `AUTOINCREMENT` outside strings,
            quoted names and comments, found with the same scanner: no pragma answers it), the other two from `PRAGMA table_list`. Added by package A2
            (`schema-corpus-2-handoff-v1.md`): package A showed two databases that differ in one of them and had one fingerprint.
  checks    every `CHECK ( ... )` of the table's SQL (a column's or the table's), found by a balanced-parenthesis scan: **the text between the outer
            parentheses**, trimmed, whitespace collapsed to one space, case kept, sorted. Comments are not part of the text. Whitespace inside a
            string literal or a quoted name is **kept** (it is data), the rest is collapsed.
  indexes   by name, every index of every table (`PRAGMA index_list`), **those SQLite makes for UNIQUE and PRIMARY KEY included, whose generated
            names are replaced by `autoindex(TABLE:COL,COL)`**; `unique` 0/1; `columns` in key order (an expression is refused: none exists today);
            `where` is a partial index's WHERE text (collapsed as above) or null.
  triggers  by name: {table, sql}: the stored `CREATE TRIGGER` text, comments removed, whitespace collapsed as above.

A foreign key's `DEFERRABLE` / `INITIALLY` is **not a key of the form: no table of the schema uses it** (the only `DEFERRABLE` in the source is inside a
test of `auth.rs`). A table whose SQL says `DEFERRABLE` is therefore **refused** (an error, like an expression index), so that the day one is used the form
must be extended, not silently blind.

NOT IN IT: row counts, the free-page count, `user_version`, `sqlite_sequence`, the order of columns, the text of `sqlite_master.sql` itself, the
journal mode. A view, or any object of a type other than table, index and trigger, is refused (there is none): a silent hole is worse than a stop.
"""
import json
import pathlib
import re
import sqlite3
import sys

# --------------------------------------------------------------------------------------------------------------- the scanner


def tokens(sql):
    """Split SQL text into (kind, text): 'str' ('...'), 'ident' ("..." `...` [...]), 'comment', 'space', 'word', 'punct'. Nothing is lost: joining
    the texts gives the input back."""
    out, i, n = [], 0, len(sql)
    while i < n:
        c = sql[i]
        if c.isspace():
            j = i
            while j < n and sql[j].isspace():
                j += 1
            out.append(("space", sql[i:j]))
        elif c == "-" and sql.startswith("--", i):
            j = sql.find("\n", i)
            j = n if j < 0 else j
            out.append(("comment", sql[i:j]))
        elif c == "/" and sql.startswith("/*", i):
            j = sql.find("*/", i + 2)
            j = n if j < 0 else j + 2
            out.append(("comment", sql[i:j]))
        elif c in "'\"`":
            j = i + 1
            while j < n:
                if sql[j] == c:
                    if j + 1 < n and sql[j + 1] == c:  # a doubled quote is a quote
                        j += 2
                        continue
                    break
                j += 1
            out.append(("str" if c == "'" else "ident", sql[i : j + 1]))
            j += 1
            i = j
            continue
        elif c == "[":
            j = sql.find("]", i)
            j = n - 1 if j < 0 else j
            out.append(("ident", sql[i : j + 1]))
            i = j + 1
            continue
        elif c.isalnum() or c == "_":
            j = i
            while j < n and (sql[j].isalnum() or sql[j] == "_"):
                j += 1
            out.append(("word", sql[i:j]))
        else:
            out.append(("punct", c))
            j = i + 1
        i = j
    return out


def collapse(toks):
    """The text of `toks` with comments removed and every run of white space outside a string or a quoted name made one space; trimmed."""
    parts, space = [], False
    for kind, text in toks:
        if kind == "comment" or kind == "space":
            space = True
            continue
        if space and parts:
            parts.append(" ")
        space = False
        parts.append(text)
    return "".join(parts)


def checks_of(sql):
    """Every `CHECK ( ... )` expression of a `CREATE TABLE` text (see the form)."""
    toks = [t for t in tokens(sql) if t[0] not in ("comment",)]
    found, i = [], 0
    while i < len(toks):
        kind, text = toks[i]
        if kind == "word" and text.upper() == "CHECK":
            j = i + 1
            while j < len(toks) and toks[j][0] == "space":
                j += 1
            if j < len(toks) and toks[j] == ("punct", "("):
                depth, k = 0, j
                while k < len(toks):
                    if toks[k] == ("punct", "("):
                        depth += 1
                    elif toks[k] == ("punct", ")"):
                        depth -= 1
                        if depth == 0:
                            break
                    k += 1
                if depth != 0:
                    raise ValueError("an unbalanced CHECK in: " + sql[:80])
                found.append(collapse(toks[j + 1 : k]))
                i = k
        i += 1
    return sorted(found)


def has_word(sql, word):
    """Is `word` (case-insensitive) a bare word of the SQL text, outside strings, quoted names and comments?"""
    return any(kind == "word" and text.upper() == word for kind, text in tokens(sql))


def where_of(sql):
    """The WHERE text of a partial index (`CREATE [UNIQUE] INDEX n ON t (cols) WHERE ...`): what follows the column list's closing parenthesis."""
    toks = [t for t in tokens(sql) if t[0] != "comment"]
    depth, i, closed = 0, 0, None
    for i, t in enumerate(toks):
        if t == ("punct", "("):
            depth += 1
        elif t == ("punct", ")"):
            depth -= 1
            if depth == 0:
                closed = i
                break
    if closed is None:
        return None
    rest = toks[closed + 1 :]
    for i, (kind, text) in enumerate(rest):
        if kind == "word" and text.upper() == "WHERE":
            return collapse(rest[i + 1 :])
    return None


# ---------------------------------------------------------------------------------------------------------- the fingerprint


def connect(path):
    """A connection to a database file, or to an in-memory database loaded from a text dump (a file that does not start with the SQLite header)."""
    p = pathlib.Path(path)
    head = p.read_bytes()[:16]
    if head.startswith(b"SQLite format 3\x00"):
        return sqlite3.connect(f"file:{p}?mode=ro", uri=True)
    db = sqlite3.connect(":memory:")
    db.executescript(p.read_text(encoding="utf-8"))
    return db


def fingerprint(db):
    master = db.execute("SELECT type, name, tbl_name, sql FROM sqlite_master ORDER BY name").fetchall()
    for kind, name, _, _ in master:
        if kind not in ("table", "index", "trigger"):
            raise ValueError(f"a {kind} ({name}) has no place in the fingerprint")
    tables, indexes, triggers = {}, {}, {}
    sql_of = {name: sql for kind, name, _, sql in master}
    flags = {r[1]: (r[4], r[5]) for r in db.execute("PRAGMA table_list") if r[0] == "main"}  # name -> (wr, strict)
    for kind, name, tbl, sql in master:
        if kind == "table" and not name.startswith("sqlite_"):
            q = '"' + name.replace('"', '""') + '"'
            cols = []
            for _cid, cname, ctype, notnull, dflt, pk, hidden in db.execute(f"PRAGMA table_xinfo({q})"):
                cols.append({"name": cname, "type": (ctype or "").upper(), "notnull": notnull, "default": dflt, "pk": pk, "hidden": hidden})
            fks = sorted(
                (
                    {"from": r[3], "table": r[2], "to": r[4], "on_update": r[5], "on_delete": r[6]}
                    for r in db.execute(f"PRAGMA foreign_key_list({q})")
                ),
                key=lambda f: json.dumps(f, sort_keys=True),
            )
            if has_word(sql or "", "DEFERRABLE"):
                raise ValueError(f"table {name} has a DEFERRABLE foreign key: not in this form (no table of the schema has one)")
            wr, strict = flags.get(name, (0, 0))
            tables[name] = {
                "autoincrement": int(has_word(sql or "", "AUTOINCREMENT")),
                "checks": checks_of(sql or ""),
                "columns": sorted(cols, key=lambda c: c["name"]),
                "foreign_keys": fks,
                "strict": strict,
                "without_rowid": wr,
            }
            for _seq, iname, unique, _origin, _partial in db.execute(f"PRAGMA index_list({q})"):
                iq = '"' + iname.replace('"', '""') + '"'
                columns = []
                for _seqno, cid, cname, desc, coll, key in db.execute(f"PRAGMA index_xinfo({iq})"):
                    if not key:
                        continue
                    if cid == -2 or cname is None:
                        raise ValueError(f"index {iname} has an expression: not in this form")
                    columns.append({"name": cname, "collation": coll, "desc": desc})
                shown = iname
                if iname.startswith("sqlite_autoindex_"):
                    shown = f"autoindex({name}:{','.join(c['name'] for c in columns)})"
                if shown in indexes:
                    raise ValueError(f"two indexes are called {shown}")
                istmt = sql_of.get(iname)
                indexes[shown] = {"table": name, "unique": unique, "columns": columns, "where": where_of(istmt) if istmt else None}
        elif kind == "trigger":
            triggers[name] = {"table": tbl, "sql": collapse(tokens(sql))}
    return {"tables": tables, "indexes": indexes, "triggers": triggers}


def canonical(fp):
    return json.dumps(fp, sort_keys=True, indent=2, ensure_ascii=False) + "\n"


def load(path):
    """A fingerprint from a database file, a dump, or a fingerprint JSON file."""
    p = pathlib.Path(path)
    head = p.read_bytes()[:1].lstrip()
    if p.suffix == ".json" or head == b"{":
        return json.loads(p.read_text(encoding="utf-8"))
    return fingerprint(connect(path))


def differences(a, b, path=""):
    """The paths where `a` and `b` differ: (path, a-value, b-value), with a missing side shown as `<absent>`."""
    if isinstance(a, dict) and isinstance(b, dict):
        out = []
        for k in sorted(set(a) | set(b)):
            sub = f"{path}/{k}"
            if k not in a:
                out.append((sub, "<absent>", b[k]))
            elif k not in b:
                out.append((sub, a[k], "<absent>"))
            else:
                out += differences(a[k], b[k], sub)
        return out
    if isinstance(a, list) and isinstance(b, list) and a and b and all(isinstance(x, dict) and "name" in x for x in a + b):
        # a list of columns / index columns: compared by name where the names are unique, else by place
        names_a, names_b = [x["name"] for x in a], [x["name"] for x in b]
        if len(set(names_a)) == len(names_a) and len(set(names_b)) == len(names_b) and set(names_a) | set(names_b) != set():
            ma, mb = {x["name"]: x for x in a}, {x["name"]: x for x in b}
            return differences(ma, mb, path)
    if a != b:
        return [(path or "/", a, b)]
    return []


def short(v):
    s = json.dumps(v, ensure_ascii=False, sort_keys=True)
    return s if len(s) <= 160 else s[:157] + "..."


# ---------------------------------------------------------------------------------------------------------------- self-test


def self_test():
    import unittest

    def make(sql):
        db = sqlite3.connect(":memory:")
        db.executescript(sql)
        return db

    BASE = """
        CREATE TABLE parent (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
        CREATE TABLE t (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            a TEXT NOT NULL DEFAULT 'x' CHECK (a IN ('x', 'y')),  -- a comment with a ) paren and the word CHECK (never)
            b INTEGER,
            p INTEGER REFERENCES parent (id) ON DELETE CASCADE,
            UNIQUE (a, b)
        );
        CREATE UNIQUE INDEX t_b ON t (b) WHERE b IS NOT NULL;
        CREATE INDEX t_a ON t (a);
        CREATE TRIGGER t_no_delete BEFORE DELETE ON t BEGIN SELECT RAISE(ABORT, 'no'); END;
    """

    def fp(sql):
        return fingerprint(make(sql))

    def changed(old, new, count=1):
        sql = BASE.replace(old, new)
        assert sql != BASE, f"the test's replacement did not apply: {old!r}"
        return differences(fp(BASE), fp(sql))

    class Form(unittest.TestCase):
        def test_the_order_of_columns_is_ignored(self):
            reordered = BASE.replace("b INTEGER,\n            p INTEGER REFERENCES parent (id) ON DELETE CASCADE,", "p INTEGER REFERENCES parent (id) ON DELETE CASCADE,\n            b INTEGER,")
            self.assertNotEqual(reordered, BASE)
            self.assertEqual(differences(fp(BASE), fp(reordered)), [])
            self.assertEqual(canonical(fp(BASE)), canonical(fp(reordered)))

        def test_a_column_added_later_is_a_column_made_at_once(self):
            alter = make(
                "CREATE TABLE parent (id INTEGER PRIMARY KEY, name TEXT NOT NULL);"
                "CREATE TABLE t (id INTEGER PRIMARY KEY AUTOINCREMENT, a TEXT NOT NULL DEFAULT 'x' CHECK (a IN ('x', 'y')), b INTEGER, UNIQUE (a, b));"
                "ALTER TABLE t ADD COLUMN p INTEGER REFERENCES parent (id) ON DELETE CASCADE;"
                "CREATE UNIQUE INDEX t_b ON t (b) WHERE b IS NOT NULL; CREATE INDEX t_a ON t (a);"
                "CREATE TRIGGER t_no_delete BEFORE DELETE ON t BEGIN SELECT RAISE(ABORT, 'no'); END;"
            )
            self.assertEqual(differences(fp(BASE), fingerprint(alter)), [])

        def test_white_space_and_comments_are_ignored(self):
            spaced = BASE.replace("CHECK (a IN ('x', 'y'))", "CHECK (\n  a  IN  ('x',   'y') -- why\n )").replace("-- a comment with", "-- another comment with")
            self.assertEqual(differences(fp(BASE), fp(spaced)), [])

        def test_a_column_type_is_a_difference(self):
            self.assertEqual([p for p, _, _ in changed("b INTEGER,", "b TEXT,")], ["/tables/t/columns/b/type"])

        def test_a_default_is_a_difference(self):
            self.assertEqual([p for p, _, _ in changed("DEFAULT 'x'", "DEFAULT 'y'")], ["/tables/t/columns/a/default"])

        def test_a_not_null_is_a_difference(self):
            self.assertEqual([p for p, _, _ in changed("b INTEGER,", "b INTEGER NOT NULL,")], ["/tables/t/columns/b/notnull"])

        def test_a_check_is_a_difference(self):
            d = changed("('x', 'y')", "('x', 'z')")
            self.assertEqual([p for p, _, _ in d], ["/tables/t/checks"])

        def test_a_check_in_a_comment_is_not_a_check(self):
            self.assertEqual(fp(BASE)["tables"]["t"]["checks"], ["a IN ('x', 'y')"])

        def test_an_index_that_is_unique_is_a_difference(self):
            d = changed("CREATE INDEX t_a ON t (a)", "CREATE UNIQUE INDEX t_a ON t (a)")
            self.assertEqual([p for p, _, _ in d], ["/indexes/t_a/unique"])

        def test_a_partial_index_where_is_a_difference(self):
            d = changed("WHERE b IS NOT NULL", "WHERE b > 0")
            self.assertEqual([p for p, _, _ in d], ["/indexes/t_b/where"])

        def test_a_trigger_text_is_a_difference(self):
            d = changed("RAISE(ABORT, 'no')", "RAISE(ABORT, 'nope')")
            self.assertEqual([p for p, _, _ in d], ["/triggers/t_no_delete/sql"])

        def test_a_foreign_key_is_a_difference(self):
            d = changed("ON DELETE CASCADE", "ON DELETE SET NULL")
            self.assertEqual(len(d), 1)
            self.assertTrue(d[0][0].startswith("/tables/t/foreign_keys"))

        def test_autoincrement_is_a_difference(self):
            d = changed("id INTEGER PRIMARY KEY AUTOINCREMENT", "id INTEGER PRIMARY KEY")
            self.assertEqual([p for p, _, _ in d], ["/tables/t/autoincrement"])
            self.assertEqual(fp(BASE)["tables"]["t"]["autoincrement"], 1)
            self.assertEqual(fp(BASE)["tables"]["parent"]["autoincrement"], 0)

        def test_the_word_autoincrement_in_a_string_or_a_comment_is_not_it(self):
            f = fp("CREATE TABLE t (a TEXT DEFAULT 'AUTOINCREMENT', b INTEGER); -- AUTOINCREMENT\nCREATE TABLE u (\"AUTOINCREMENT\" INTEGER);")
            self.assertEqual((f["tables"]["t"]["autoincrement"], f["tables"]["u"]["autoincrement"]), (0, 0))

        def test_strict_is_a_difference(self):
            d = changed("UNIQUE (a, b)\n        )", "UNIQUE (a, b)\n        ) STRICT")
            self.assertEqual([p for p, _, _ in d], ["/tables/t/strict"])

        def test_without_rowid_is_a_difference(self):
            a = fp("CREATE TABLE w (k TEXT PRIMARY KEY, v TEXT) WITHOUT ROWID;")
            b = fp("CREATE TABLE w (k TEXT PRIMARY KEY, v TEXT);")
            # SQLite also reports the primary key of a WITHOUT ROWID table as NOT NULL: a second, real, difference
            self.assertEqual([p for p, _, _ in differences(a, b)], ["/tables/w/columns/k/notnull", "/tables/w/without_rowid"])

        def test_a_deferrable_foreign_key_is_refused(self):
            with self.assertRaises(ValueError):
                fp("CREATE TABLE p (id INTEGER PRIMARY KEY); CREATE TABLE c (p INTEGER REFERENCES p (id) DEFERRABLE INITIALLY DEFERRED);")

        def test_the_generated_name_of_an_autoindex_is_replaced(self):
            f = fp(BASE)
            self.assertIn("autoindex(t:a,b)", f["indexes"])
            self.assertFalse([n for n in f["indexes"] if n.startswith("sqlite_")])

        def test_the_autoindex_has_the_same_name_whatever_the_order_the_tables_were_made_in(self):
            first = fp("CREATE TABLE x (k TEXT PRIMARY KEY); CREATE TABLE y (k TEXT PRIMARY KEY, v TEXT UNIQUE);")
            second = fp("CREATE TABLE y (k TEXT PRIMARY KEY, v TEXT UNIQUE); CREATE TABLE x (k TEXT PRIMARY KEY);")
            self.assertEqual(first, second)

        def test_row_counts_and_sequence_and_user_version_are_not_in_it(self):
            db = make(BASE)
            before = fingerprint(db)
            db.execute("INSERT INTO t (a, b) VALUES ('x', 1)")
            db.execute("PRAGMA user_version = 7")
            self.assertEqual(fingerprint(db), before)

        def test_a_view_is_refused(self):
            with self.assertRaises(ValueError):
                fingerprint(make(BASE + "CREATE VIEW v AS SELECT 1;"))

        def test_the_output_is_canonical(self):
            out = canonical(fp(BASE))
            self.assertTrue(out.endswith("}\n"))
            self.assertEqual(json.loads(out), fp(BASE))
            self.assertEqual(out, json.dumps(json.loads(out), sort_keys=True, indent=2, ensure_ascii=False) + "\n")

        def test_a_dump_and_its_database_have_one_fingerprint(self):
            db = make(BASE)
            db.execute("INSERT INTO parent VALUES (1, 'p')")
            dump = "\n".join(db.iterdump())
            loaded = sqlite3.connect(":memory:")
            loaded.executescript(dump)
            self.assertEqual(fingerprint(loaded), fingerprint(db))

    result = unittest.TextTestRunner(verbosity=1).run(unittest.defaultTestLoader.loadTestsFromTestCase(Form))
    if not result.wasSuccessful():
        sys.exit(1)


def main(argv):
    if argv[:1] == ["--self-test"]:
        self_test()
        return 0
    if len(argv) == 3 and argv[0] == "--diff":
        d = differences(load(argv[1]), load(argv[2]))
        for path, a, b in d:
            print(f"{path}: {short(a)} -> {short(b)}")
        print(f"{len(d)} difference(s)")
        return 0
    if len(argv) == 1 and not argv[0].startswith("-"):
        sys.stdout.write(canonical(load(argv[0])))
        return 0
    sys.stderr.write(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
