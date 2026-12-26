#!/usr/bin/env python3
"""Make the two labelled variants of the corpus (package A2). They are NOT a release's files: each is a real dump of the corpus with rows added by SQL,
and its header says so first. Standard library only; run it with `python3 -I`.

    variants.py build SCRATCH OUTDIR --corpus DIR --binary PLANETER_0_14_0 --prikk PRIKK_0_70_0_DIR [--asset-sha256 HEX]
    variants.py --self-test

1. `0.9.0-accounts-without-keys.sql`: the real 0.9.0 dump plus four accounts (`Alice`, `Bob`, `bob`, `Zed`) that have no `handle_key` (the column does not
   exist yet in that schema) and two tokens that have no id and no name (the columns do not exist either): rows for the data steps of the account step to
   work on. No release can make such rows (no account can be made before 0.10.0, and 0.10.0 already makes the keys). `Bob` and `bob` collide.
2. `0.14.0-collision-flagged.sql`: the real 0.14.0 dump plus one pair that differs only by case (`Carol`, `carol`), **as the released 0.14.0 leaves it**:
   the two rows are added by SQL **without** a key (`handle_key` NULL, as an old row has none) to a copy of the real 0.14.0 file **after its index
   `accounts_handle_key` is dropped** (see below); the released 0.14.0 server opens it, gives them their keys, flags the pair (`handle_collides = 1`)
   and makes the index again, and is stopped; the file is dumped. The flags are the program's own. The dump is compared with the real 0.14.0 dump:
   **the only difference must be the two rows**, or this tool stops.
   Why the index is dropped: with the index in place the released 0.14.0 **refuses** such a file (exit 1, "cannot initialise auth tables: auth backend
   error: UNIQUE constraint failed: accounts.handle_key"): its first step gives both keyless rows the key `carol` while both still say
   `handle_collides = 0`, and the partial unique index forbids that. No release can make such a file (every row is made with its key); it is a finding
   of package A2, not a variant.

The rows are made here only for the corpus; nothing here changes a program."""
import argparse
import importlib.util
import pathlib
import re
import shutil
import sqlite3
import sys

HERE = pathlib.Path(__file__).resolve().parent
sys.dont_write_bytecode = True


def _load(name):
    spec = importlib.util.spec_from_file_location(name, HERE / f"{name}.py")
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


V1_NAME = "0.9.0-accounts-without-keys"
V2_NAME = "0.14.0-collision-flagged"

V1_SQL = [
    "INSERT INTO accounts (user, display_name, email, password_hash) VALUES ('Alice', 'Alice', NULL, 'throwaway');",
    "INSERT INTO accounts (user, display_name, email, password_hash) VALUES ('Bob', 'Bob', NULL, NULL);",
    "INSERT INTO accounts (user, display_name, email, password_hash) VALUES ('bob', 'bob again', NULL, NULL);",
    "INSERT INTO accounts (user, display_name, email, password_hash) VALUES ('Zed', 'Zed', NULL, NULL);",
    "INSERT INTO tokens (hash, user, access, repos, expires_at) VALUES ('hand-made-token-1', 'Alice', 'full', NULL, NULL);",
    "INSERT INTO tokens (hash, user, access, repos, expires_at) VALUES ('hand-made-token-2', 'Alice', 'read-only', NULL, 4000000000);",
]
DROP_INDEX = "DROP INDEX accounts_handle_key;"
V2_SQL = [
    "INSERT INTO accounts (user, display_name, email, password_hash, created_at, handle_key) VALUES ('Carol', 'Carol', NULL, NULL, 1798290291, NULL);",
    "INSERT INTO accounts (user, display_name, email, password_hash, created_at, handle_key) VALUES ('carol', 'carol again', NULL, NULL, 1798290292, NULL);",
]


def split_dump(text):
    """(the header comment lines, the body from `BEGIN TRANSACTION;` on) of a corpus dump."""
    i = text.index("BEGIN TRANSACTION;")
    return text[:i].splitlines(), text[i:]


def fact(header, pattern):
    m = re.search(pattern, "\n".join(header))
    if not m:
        raise ValueError("the dump's header lacks " + pattern)
    return m.group(1)


def provenance(header, release):
    """The facts of the real dump a variant starts from, taken from its header: release, checksum of the asset, build commit, and what was added to
    the dump's own bytes (its sha256 is given by the caller)."""
    return {
        "release": release,
        "published": fact(header, r"release: \S+ \(published ([^)]+)\)"),
        "asset_sha": fact(header, r"sha256 ([0-9a-f]{64})"),
        "commit": fact(header, r"build commit: (\S+)"),
        "prikk": fact(header, r"prikk: (\S+)"),
    }


def variant_header(first, base, base_sha, added, how, notes):
    out = [
        "-- hand-made: a real dump with rows added by SQL; no release made this file",
        "-- (it is not a release's database: it is a corpus fixture made so that the data steps of the account step have rows to work on)",
        f"-- starts from the real {base['release']} dump of this directory ({base['release']}.sql, sha256 {base_sha})",
        f"--   release {base['release']} (published {base['published']}), planeter asset sha256 {base['asset_sha']}",
        f"--   build commit {base['commit']}, prikk {base['prikk']}",
    ]
    out += [f"-- {line}" for line in how]
    out.append("-- what was added (the SQL, exactly):")
    out += [f"--   {s}" for s in added]
    out += [f"-- {line}" for line in notes]
    out.append("-- load it:  sqlite3 FILE < this-file   (or Python's executescript); a dump does not carry the file's own pages or log")
    return "\n".join(out) + "\n"


def v1_text(base_text, base_sha):
    header, body = split_dump(base_text)
    base = provenance(header, "0.9.0")
    head = variant_header(
        "", base, base_sha, V1_SQL,
        ["how: the SQL below was run on the real dump, nothing else; the added rows sit before the COMMIT of the dump itself"],
        [
            "what the rows are: four accounts that have no `handle_key` (that column does not exist in this schema) and two tokens that have no `id` and no `name`",
            "(neither column exists either): the state a file from before 0.10.0 would be in if it held accounts, which no release before 0.10.0 can make.",
            "the labelled fact: `Bob` and `bob` differ only by case, so they collide; the released 0.14.0 keeps both and flags both (see the review request).",
            "`Alice`'s password_hash is a placeholder, not a hash; the tokens' hashes are placeholders; nothing here is a secret or can sign in.",
        ],
    )
    end = body.rindex("COMMIT;")
    return head + body[:end] + "\n".join(V1_SQL) + "\n" + body[end:]


def lines_of(body):
    return [l for l in body.splitlines()]


def adopted_dump(db_path):
    tmp = pathlib.Path(str(db_path) + ".read")
    shutil.copy(db_path, tmp)
    for suffix in ("-wal", "-shm"):
        src = pathlib.Path(str(db_path) + suffix)
        if src.exists():
            shutil.copy(src, str(tmp) + suffix)
    con = sqlite3.connect(tmp)
    body = "\n".join(con.iterdump()) + "\n"
    con.close()
    for p in (tmp, pathlib.Path(str(tmp) + "-wal"), pathlib.Path(str(tmp) + "-shm")):
        p.unlink(missing_ok=True)
    return body


def v2_build(base_text, base_sha, scratch, binary, prikk):
    inv = _load("inventory")
    header, body = split_dump(base_text)
    base = provenance(header, "0.14.0")
    d = pathlib.Path(scratch)
    d.mkdir(parents=True)
    db = d / "state.db"
    inv.load_dump(base_text_path(base_text, d), db)
    con = sqlite3.connect(db)
    con.execute(DROP_INDEX)
    for s in V2_SQL:
        con.execute(s)
    con.commit()
    con.close()
    lines, code, took, listened = inv.run_server(binary, prikk, d)
    if not listened or code != 0:
        raise SystemExit(f"the released 0.14.0 did not open the file with the two rows (listened={listened}, exit {code}): stop")
    new_body = adopted_dump(db)
    old_lines, new_lines = body.splitlines(), new_body.splitlines()
    # the dump of the real 0.14.0 file has no `BEGIN`/`COMMIT` difference: compare as sorted multisets of lines so the order of rows does not matter,
    # and then check what is new
    from collections import Counter
    old_c, new_c = Counter(old_lines), Counter(new_lines)
    removed, added = old_c - new_c, new_c - old_c
    if removed or len(added) != 2 or any(not l.startswith('INSERT INTO "accounts" VALUES(') for l in added):
        raise SystemExit("the released 0.14.0 changed the file in a way other than the two rows: stop. removed=%r added=%r" % (list(removed)[:3], list(added)[:5]))
    rows = sorted(added)
    flags = [l for l in rows if re.search(r",'(carol)',1\);$", l)]
    if len(flags) != 2:
        raise SystemExit("the pair is not flagged (handle_collides = 1) by the released 0.14.0: " + "; ".join(rows))
    wanted = [l for l in lines if "account" in l.lower() and ("differ" in l or "identifiers" in l)]
    head = variant_header(
        "", base, base_sha, V2_SQL,
        [
            f"how: on a copy of the real dump loaded as a file, `{DROP_INDEX}` and then the SQL below were run; the rows have no key (as an old row has none).",
            "(the index goes first because the released 0.14.0 refuses a file that has keyless rows AND that index; it makes the index again, identically)",
            "the released 0.14.0 server then opened that file, gave the two rows their keys and flagged the pair, and was stopped with SIGTERM (exit status 0);",
            "the file was then dumped. The flags are the program's own (not typed here). The dump was compared with the real 0.14.0 dump: the only",
            "difference is these two rows (the tool stops otherwise). The lines the server printed about it:",
        ] + [f"    {l}" for l in wanted],
        [
            "the state it is: `Carol` and `carol` both have handle_key = 'carol' and handle_collides = 1; the start-up line counts them (2);",
            "the baseline must LEAVE this alone (it is the state a file is in after 0.10.0's steps), and a second open must change nothing.",
            "the two rows have no account_events rows (nothing made them through the program).",
        ],
    )
    return head + "\n".join(split_keep(new_body)) + "\n", wanted


def split_keep(body):
    return body.rstrip("\n").split("\n")


def base_text_path(text, d):
    p = pathlib.Path(d) / "base.sql"
    p.write_text(text, encoding="utf-8")
    return p


def sha256_of(path):
    import hashlib
    return hashlib.sha256(pathlib.Path(path).read_bytes()).hexdigest()


def build(a):
    corpus = pathlib.Path(a.corpus)
    out = pathlib.Path(a.outdir)
    out.mkdir(parents=True, exist_ok=True)
    b9 = corpus / "0.9.0.sql"
    (out / f"{V1_NAME}.sql").write_text(v1_text(b9.read_text(encoding="utf-8"), sha256_of(b9)), encoding="utf-8")
    b14 = corpus / "0.14.0.sql"
    text, wanted = v2_build(b14.read_text(encoding="utf-8"), sha256_of(b14), pathlib.Path(a.scratch).resolve() / "v2", a.binary, a.prikk)
    (out / f"{V2_NAME}.sql").write_text(text, encoding="utf-8")
    print(f"wrote {V1_NAME}.sql and {V2_NAME}.sql in {out}")
    for l in wanted:
        print("  server: " + l)


def self_test():
    import tempfile
    import unittest

    root = HERE.parent.parent / "crates/planeter-store-sqlite/tests/fixtures/corpus"

    class Variants(unittest.TestCase):
        def test_the_first_variant_says_what_it_is_first_and_loads(self):
            base = (root / "0.9.0.sql").read_text(encoding="utf-8")
            text = v1_text(base, "ab" * 32)
            self.assertTrue(text.startswith("-- hand-made: a real dump with rows added by SQL; no release made this file"))
            self.assertIn("planeter asset sha256 9ae1385580622690", text)
            for s in V1_SQL:
                self.assertIn("--   " + s, text)  # the SQL is in the header
            db = sqlite3.connect(":memory:")
            db.executescript(text)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM accounts").fetchone()[0], 4)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM tokens").fetchone()[0], 2)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM accounts WHERE lower(user) = 'bob'").fetchone()[0], 2)

        def test_the_first_variant_has_the_schema_of_the_dump_it_starts_from(self):
            fp = _load("fingerprint")
            base = sqlite3.connect(":memory:")
            base.executescript((root / "0.9.0.sql").read_text(encoding="utf-8"))
            var = sqlite3.connect(":memory:")
            var.executescript(v1_text((root / "0.9.0.sql").read_text(encoding="utf-8"), "00" * 32))
            self.assertEqual(fp.fingerprint(base), fp.fingerprint(var))

        def test_the_provenance_is_read_from_the_header(self):
            header, body = split_dump((root / "0.14.0.sql").read_text(encoding="utf-8"))
            p = provenance(header, "0.14.0")
            self.assertEqual(len(p["asset_sha"]), 64)
            self.assertTrue(body.startswith("BEGIN TRANSACTION;"))

        def test_the_second_variants_sql_is_keyless(self):
            for s in V2_SQL:
                self.assertTrue(s.endswith(", NULL);"), s)  # the last column listed is handle_key, and its value is NULL
                self.assertTrue(s.split("VALUES")[0].rstrip().endswith("handle_key)"), s)

    r = unittest.TextTestRunner(verbosity=1).run(unittest.defaultTestLoader.loadTestsFromTestCase(Variants))
    sys.exit(0 if r.wasSuccessful() else 1)


def main():
    if "--self-test" in sys.argv:
        self_test()
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("what", choices=["build"])
    p.add_argument("scratch")
    p.add_argument("outdir")
    p.add_argument("--corpus", required=True)
    p.add_argument("--binary", required=True)
    p.add_argument("--prikk", required=True)
    a = p.parse_args()
    for n in ("binary", "prikk", "corpus"):
        setattr(a, n, str(pathlib.Path(getattr(a, n)).resolve()))
    build(a)


if __name__ == "__main__":
    main()
