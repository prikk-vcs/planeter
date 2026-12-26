#!/usr/bin/env python3
"""The inventory of 0.15.0 package A: what the released 0.14.0 binary does with each database of the corpus. It changes nothing in the program and in the
dumps; it runs released binaries only (nothing is compiled).

    inventory.py open      SCRATCH --binary P --prikk DIR --corpus DIR --fresh FILE [--real DATADIRS] [--only RELEASE...]
    inventory.py operators SCRATCH --binary P --prikk DIR --corpus DIR --fresh FILE --real DATADIR
    inventory.py large     SCRATCH --binary P --prikk DIR --fresh FILE --accounts N [--timeout SECONDS]
    inventory.py --self-test

`open`: for each dump `<release>.sql` of the corpus: load it into a throw-away data directory (WAL mode, as every release makes it), let the **real 0.14.0
server** open it (its prikk 0.70.0 first on `PATH`), stop it with SIGTERM, and print the start-up lines verbatim and the exit status; the fingerprint after
(`--diff` against the fresh 0.14.0 file's); the rows before and after, table by table; then **a second open** and **a third, by an operator command**
(`planeter operator account list --check`): did the fingerprint, the rows or the file change, and **how many bytes of the write-ahead log did the open
write** (an idle connection of this program keeps the log from being removed at the end, so its size is what the open wrote: a write of unchanged
values is a write too). With `--real` the same is done on a copy of the seeded data directory itself (the real route), and the two routes are compared.

`operators`: for each `planeter operator` command, which stores it opens (read from the code, written in the report) and **whether it writes to a complete,
current file when it opens it** (a refused or read-only form is run on a current file, and the log's growth is the answer); and what it does to the file of
the oldest release (which tables it creates).

`large`: the time the 0.14.0 server takes to start on a file with N accounts (a synthetic file built with SQL; one run, deleted after).

Standard library only; run with `python3 -I`, through `tools/run-capped.sh`, after a quiet check, one run at a time."""
import argparse
import hashlib
import importlib.util
import json
import os
import pathlib
import re
import shutil
import signal
import socket
import sqlite3
import subprocess
import sys
import time

HERE = pathlib.Path(__file__).resolve().parent
sys.dont_write_bytecode = True  # importing the fingerprint tool by path must leave no __pycache__ in the tree


def fingerprint_module():
    spec = importlib.util.spec_from_file_location("fingerprint", HERE / "fingerprint.py")
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


FP = fingerprint_module()

# What the account step is meant to add or change in rows (the handoff's "the keys of handles and tokens, the dropped `sessions`"); anything else is
# printed as NOT a step's work.
EXPECTED_COLUMN_WORK = {("accounts", "handle_key"), ("accounts", "handle_collides"), ("tokens", "id"), ("tokens", "name")}
EXPECTED_TABLES_GONE = {"sessions", "pending_rewrite"}
RANDOM_COLUMNS = {("tokens", "id"), ("repositories", "path")}  # a fresh random id at each adoption, and the run's directory (written /corpus in a dump): masked when two routes are compared


# ---------------------------------------------------------------------------------------------------------------- the database


def sha(path):
    try:
        return hashlib.sha256(pathlib.Path(path).read_bytes()).hexdigest()[:16]
    except FileNotFoundError:
        return "(absent)"


def size(path):
    try:
        return pathlib.Path(path).stat().st_size
    except FileNotFoundError:
        return 0


def rows_of(db_path):
    """{table: (columns, {rowid: tuple})} of a database file, read from a copy (the file and its log are never touched)."""
    tmp = pathlib.Path(str(db_path) + ".copy")
    shutil.copy(db_path, tmp)
    for suffix in ("-wal",):
        if pathlib.Path(str(db_path) + suffix).exists():
            shutil.copy(str(db_path) + suffix, str(tmp) + suffix)
    con = sqlite3.connect(tmp)
    out = {}
    for (name,) in con.execute("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'"):
        q = '"' + name + '"'
        cols = [c[1] for c in con.execute(f"PRAGMA table_info({q})")]
        out[name] = (cols, {r[0]: r[1:] for r in con.execute(f"SELECT rowid, * FROM {q}")})
    con.close()
    for p in (tmp, pathlib.Path(str(tmp) + "-wal"), pathlib.Path(str(tmp) + "-shm")):
        p.unlink(missing_ok=True)
    return out


def compare_rows(before, after, mask=()):
    """The differences between two row snapshots, as lines; and `unexpected`, the lines that are not a step's work."""
    lines, unexpected = [], []
    for t in sorted(set(before) | set(after)):
        if t not in after:
            n = len(before[t][1])
            lines.append(f"table {t} is gone ({n} row(s))")
            if t not in EXPECTED_TABLES_GONE:
                unexpected.append(lines[-1])
            continue
        if t not in before:
            lines.append(f"table {t} is new ({len(after[t][1])} row(s))")
            if t not in EXPECTED_TABLES_GONE and len(after[t][1]) > 0:
                unexpected.append(lines[-1])
            continue
        bcols, brows = before[t]
        acols, arows = after[t]
        added = sorted(set(arows) - set(brows))
        removed = sorted(set(brows) - set(arows))
        if added or removed:
            lines.append(f"table {t}: {len(added)} row(s) added, {len(removed)} removed")
            unexpected.append(lines[-1])
        newcols = [c for c in acols if c not in bcols]
        for c in newcols:
            i = acols.index(c)
            filled = sum(1 for r in arows.values() if r[i] is not None)
            lines.append(f"table {t}: new column {c} ({filled} of {len(arows)} row(s) hold a value)")
        changed = {}
        for rid in set(brows) & set(arows):
            for c in bcols:
                if c in acols and (t, c) not in mask:
                    if brows[rid][bcols.index(c)] != arows[rid][acols.index(c)]:
                        changed[c] = changed.get(c, 0) + 1
        for c, n in sorted(changed.items()):
            lines.append(f"table {t}: column {c} DIFFERS in {n} row(s)")
            if (t, c) not in EXPECTED_COLUMN_WORK:
                unexpected.append(lines[-1])
        for c in newcols:
            if (t, c) in EXPECTED_COLUMN_WORK:
                continue
    return lines, unexpected


def load_dump(dump, db_path):
    """A database file from a dump, in WAL mode (every release set it at its first open: the dump does not carry the header)."""
    con = sqlite3.connect(db_path)
    con.execute("PRAGMA journal_mode=WAL")
    con.executescript(pathlib.Path(dump).read_text(encoding="utf-8"))
    con.commit()
    con.close()


# ------------------------------------------------------------------------------------------------------------------- the server


def free_port():
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    p = s.getsockname()[1]
    s.close()
    return p


def env_for(prikk_dir, datadir, port):
    d = pathlib.Path(datadir)
    for sub in ("repos", "artifacts", "spool"):
        (d / sub).mkdir(parents=True, exist_ok=True)
    return dict(
        PATH=f"{pathlib.Path(prikk_dir).resolve()}:{os.environ['PATH']}", HOME=str(d / "home"), PLANETER_ADDR=f"127.0.0.1:{port}",
        PLANETER_REPOS_ROOT=str(d / "repos"), PLANETER_DB=str(d / "state.db"), PLANETER_CONTENT_ORIGIN="https://raw.invalid",
        PLANETER_ARTIFACT_DIR=str(d / "artifacts"), PLANETER_SPOOL_DIR=str(d / "spool"), PLANETER_SPOOL_BUDGET_MB="64",
    )


def run_server(binary, prikk_dir, datadir, timeout=120):
    """Start the server on `datadir`, wait until it listens (or exits), stop it with SIGTERM. Returns (lines, exit status, seconds to listen,
    listened). The lines are what it printed, with the data directory's path made `<data>`."""
    d = pathlib.Path(datadir)
    (d / "home").mkdir(exist_ok=True)
    port = free_port()
    log = d / f"server-{time.time_ns()}.log"
    t0 = time.monotonic()
    proc = subprocess.Popen([str(binary)], env=env_for(prikk_dir, d, port), cwd=d, stdout=open(log, "w"), stderr=subprocess.STDOUT)
    listened, took = False, None
    while time.monotonic() - t0 < timeout:
        if proc.poll() is not None:
            break
        try:
            socket.create_connection(("127.0.0.1", port), 0.2).close()
            listened, took = True, time.monotonic() - t0
            time.sleep(0.5)
            break
        except OSError:
            time.sleep(0.05)
    if proc.poll() is None:
        proc.send_signal(signal.SIGTERM)
        try:
            proc.wait(60)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
    text = log.read_text(errors="replace")
    log.unlink()
    lines = [l.replace(str(d), "<data>").replace(f"127.0.0.1:{port}", "127.0.0.1:<port>") for l in text.splitlines() if l.strip()]
    return lines, proc.returncode, took, listened


def run_operator(binary, prikk_dir, datadir, *args, password=None):
    d = pathlib.Path(datadir)
    cmd = [str(binary), "operator", *args]
    kw = {}
    if password is not None:
        r_fd, w_fd = os.pipe()
        os.write(w_fd, (password + "\n").encode())
        os.close(w_fd)
        cmd += ["--password-fd", str(r_fd)]
        kw["pass_fds"] = (r_fd,)
    (d / "home").mkdir(exist_ok=True)
    r = subprocess.run(cmd, env=env_for(prikk_dir, d, free_port()), cwd=d, capture_output=True, text=True, timeout=120, **kw)
    if password is not None:
        os.close(r_fd)
    clean = lambda s: s.replace(str(d), "<data>").strip()
    return r.returncode, clean(r.stdout), clean(r.stderr)


def same_lines(a, b):
    """Two start-ups printed the same lines: compared as sets of lines (the order of two lines printed at once varies), with the sizes in MiB that
    the rewrite line names left out (they depend on how the file was written, not on what it is)."""
    norm = lambda ls: sorted(re.sub(r"\d+ MiB", "<n> MiB", l) for l in ls)
    return norm(a) == norm(b)


def state(db_path):
    return {"db_bytes": size(db_path), "wal_bytes": size(str(db_path) + "-wal"), "db_sha": sha(db_path)}


# ----------------------------------------------------------------------------------------------------------------------- open


def cmd_open(a):
    scratch = pathlib.Path(a.scratch).resolve()
    scratch.mkdir(parents=True)
    corpus = pathlib.Path(a.corpus)
    fresh_fp = FP.load(a.fresh)
    names = sorted((p.stem for p in corpus.glob("*.sql")), key=lambda n: (n == "fresh-0.14.0", [int(x) if x.isdigit() else 0 for x in re.split(r"[.-]", n)]))
    results = {}
    for name in names:
        if a.only and name not in a.only:
            continue
        print(f"\n==== {name}")
        d = scratch / name
        d.mkdir()
        db = d / "state.db"
        load_dump(corpus / f"{name}.sql", db)
        before_fp, before_rows, before_state = FP.load(corpus / f"{name}.sql"), rows_of(db), state(db)
        print(f"  the file made from the dump: {before_state['db_bytes']} bytes; the dump's fingerprint differs from the fresh 0.14.0 file's in "
              f"{len(FP.differences(before_fp, fresh_fp))} place(s)")
        # open 1: the real server, on the file as an older release left it
        lines, code, took, listened = run_server(a.binary, a.prikk, d)
        print(f"  open 1: the server {'listened' if listened else 'did NOT listen'}; exit status after SIGTERM: {code}; {len(lines)} line(s):")
        for l in lines:
            print("    | " + l)
        res = {"lines": lines, "exit": code, "listened": listened}
        if not listened:
            print("  FINDING: this database could not be opened by 0.14.0")
            results[name] = res
            continue
        after1_rows, after1_state = rows_of(db), state(db)
        con = sqlite3.connect(db)
        after1_fp = FP.fingerprint(con)
        con.close()
        diff = FP.differences(after1_fp, fresh_fp)
        print(f"  after open 1: fingerprint {'EQUAL to' if not diff else 'DIFFERS from'} the fresh 0.14.0 file's" + (f" ({len(diff)} difference(s))" if diff else ""))
        for path, x, y in diff[:20]:
            print(f"    {path}: {FP.short(x)} -> {FP.short(y)}")
        rl, unexpected = compare_rows(before_rows, after1_rows)
        print("  rows before -> after open 1:" + (" no difference" if not rl else ""))
        for l in rl:
            print("    " + l)
        print(f"  NOT a step's work: {unexpected if unexpected else 'nothing'}")
        print(f"  file: {before_state['db_bytes']} -> {after1_state['db_bytes']} bytes (log {after1_state['wal_bytes']})")
        res.update(fingerprint_equal_to_fresh=not diff, diff=[(p, x, y) for p, x, y in diff], row_lines=rl, unexpected=unexpected,
                   before=before_state, after1=after1_state)
        # open 2 and 3, each watched by an idle connection that keeps the log
        observer = sqlite3.connect(db)
        observer.execute("PRAGMA wal_checkpoint(TRUNCATE)")
        mid_rows, mid_state = rows_of(db), state(db)
        lines2, code2, _, listened2 = run_server(a.binary, a.prikk, d)
        wal2 = size(str(db) + "-wal")
        rows2, state2 = rows_of(db), state(db)
        c = sqlite3.connect(db)
        fp2 = FP.fingerprint(c)
        c.close()
        rl2, _ = compare_rows(mid_rows, rows2)
        same = same_lines(lines2, lines)
        print(f"  open 2: listened={listened2} exit {code2}; fingerprint {'unchanged' if not FP.differences(after1_fp, fp2) else 'CHANGED'}; rows "
              f"{'unchanged' if not rl2 else 'CHANGED: ' + '; '.join(rl2)}; the log grew by {wal2} bytes; the main file {mid_state['db_sha']} -> {state2['db_sha']}")
        print(f"          its {len(lines2)} line(s) are {'the same as open 1' if same else 'NOT the same as open 1'}")
        if not same:
            for l in lines2:
                if l not in lines:
                    print("    | (new) " + l)
            for l in lines:
                if l not in lines2:
                    print("    | (gone) " + l)
        observer.execute("PRAGMA wal_checkpoint(TRUNCATE)")
        before3 = rows_of(db)
        code3, out3, err3 = run_operator(a.binary, a.prikk, d, "account", "list", "--check")
        wal3 = size(str(db) + "-wal")
        rows3 = rows_of(db)
        c = sqlite3.connect(db)
        fp3 = FP.fingerprint(c)
        c.close()
        rl3, _ = compare_rows(before3, rows3)
        print(f"  open 3 (`planeter operator account list --check`): exit {code3}; stdout {out3!r}; stderr {err3!r}; fingerprint "
              f"{'unchanged' if not FP.differences(fp2, fp3) else 'CHANGED'}; rows {'unchanged' if not rl3 else 'CHANGED: ' + '; '.join(rl3)}; the log grew by {wal3} bytes")
        observer.close()
        res.update(open2=dict(lines_same=same, exit=code2, wal_bytes=wal2, rows_changed=rl2, fp_changed=bool(FP.differences(after1_fp, fp2))),
                   open3=dict(exit=code3, stdout=out3, stderr=err3, wal_bytes=wal3, rows_changed=rl3, fp_changed=bool(FP.differences(fp2, fp3))))
        # the real route: the seeded data directory itself
        if a.real and (pathlib.Path(a.real) / f"data-{name}").is_dir():
            r = scratch / f"real-{name}"
            shutil.copytree(pathlib.Path(a.real) / f"data-{name}", r, symlinks=True)
            real_before = rows_of(r / "state.db")
            lines_r, code_r, _, listened_r = run_server(a.binary, a.prikk, r)
            con = sqlite3.connect(r / "state.db")
            fp_r = FP.fingerprint(con)
            con.close()
            rows_r = rows_of(r / "state.db")
            d_routes = FP.differences(after1_fp, fp_r)
            rl_r, un_r = compare_rows(real_before, rows_r)
            mask = RANDOM_COLUMNS
            rl_x, _ = compare_rows(after1_rows, rows_r, mask=mask)
            print(f"  real route (the seeded data directory, with its repositories): listened={listened_r} exit {code_r}; fingerprint "
                  f"{'EQUAL to' if not d_routes else 'DIFFERS from'} the dump route; rows after, the two routes: "
                  f"{'equal (tokens.id, random, and repositories.path, the run directory, masked)' if not [l for l in rl_x if 'new column' not in l] else 'DIFFER: ' + '; '.join(rl_x)}; lines {'the same' if same_lines(lines_r, lines) else 'DIFFER'}")
            if not same_lines(lines_r, lines):
                for l in lines_r:
                    if l not in lines:
                        print("    | (real route only) " + l)
                for l in lines:
                    if l not in lines_r:
                        print("    | (dump route only) " + l)
            res["real"] = dict(listened=listened_r, exit=code_r, fp_equal=not d_routes, lines_same=same_lines(lines_r, lines), row_lines=rl_x)
        results[name] = res
        shutil.rmtree(d, ignore_errors=True)
    (scratch / "results.json").write_text(json.dumps(results, indent=1, default=str))


# ------------------------------------------------------------------------------------------------------------------ operators

# (label, arguments, password?) — the refused and read-only forms: nothing here is asked to do its act.
FD_PASSWORD = "a-throwaway-password-0123"
OPERATOR_FORMS = [
    ("key add (unknown repository: refused)", ["key", "add", "nobody/none", "--key-id", "ed25519-0000000000000000", "--public-key", "0" * 64, "--reason", "x"], None),
    ("account create (handle taken: refused)", ["account", "create", "alice", "--name", "A"], FD_PASSWORD),
    ("account set-password (unknown: refused)", ["account", "set-password", "nobody"], FD_PASSWORD),
    ("account disable (unknown: refused)", ["account", "disable", "nobody", "--reason", "x"], None),
    ("account enable (unknown: refused)", ["account", "enable", "nobody"], None),
    ("account link-oidc (unknown: refused)", ["account", "link-oidc", "nobody", "--issuer", "https://issuer.example", "--subject", "s"], None),
    ("account unlink-oidc (unknown: refused)", ["account", "unlink-oidc", "nobody", "--issuer", "https://issuer.example", "--subject", "s"], None),
    ("account grant (unknown: refused)", ["account", "grant", "nobody/none", "nobody", "--role", "read"], None),
    ("account revoke (unknown: refused)", ["account", "revoke", "nobody/none", "nobody"], None),
    ("account list", ["account", "list"], None),
    ("account list --check", ["account", "list", "--check"], None),
    ("account show (unknown: refused)", ["account", "show", "nobody"], None),
    ("account show alice", ["account", "show", "alice"], None),
    ("token create (unknown account: refused)", ["token", "create", "nobody", "--name", "t", "--scope", "read-only"], None),
    ("token list alice", ["token", "list", "alice"], None),
    ("token list (unknown: refused)", ["token", "list", "nobody"], None),
    ("token revoke (unknown: refused)", ["token", "revoke", "nobody", "0123456789abcdef"], None),
]


def tables_of(db_path):
    con = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    t = sorted(r[0] for r in con.execute("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'"))
    con.close()
    return t


def cmd_operators(a):
    scratch = pathlib.Path(a.scratch).resolve()
    scratch.mkdir(parents=True)
    corpus = pathlib.Path(a.corpus)
    # a complete, current file with rows: the seeded 0.14.0 data directory, opened once by the 0.14.0 server (so it is as 0.14.0 leaves it)
    cur = scratch / "current"
    shutil.copytree(a.real, cur, symlinks=True)
    run_server(a.binary, a.prikk, cur)
    # a complete, current file with no rows: the fresh 0.14.0 file, opened once
    empty = scratch / "empty"
    empty.mkdir()
    load_dump(a.fresh, empty / "state.db")
    run_server(a.binary, a.prikk, empty)
    print("== does the command write to a complete, current file when it opens it?  (each form runs on its own copy; an idle connection keeps the log,")
    print("   and its size after the command is what the command wrote: the open and, where it acts, the act. The forms below are refused or only read.)")
    print(f"{'command':48} {'exit':>4}  {'log bytes, file with rows':>26}  {'log bytes, empty current file':>30}  words")
    for label, args, pw in OPERATOR_FORMS:
        wrote = []
        for master in (cur, empty):
            data = scratch / "copy"
            shutil.rmtree(data, ignore_errors=True)
            shutil.copytree(master, data, symlinks=True)
            obs = sqlite3.connect(data / "state.db")
            obs.execute("PRAGMA wal_checkpoint(TRUNCATE)")
            code, out, err = run_operator(a.binary, a.prikk, data, *args, password=pw)
            wrote.append((code, size(str(data / "state.db") + "-wal"), (err or out).splitlines()[:1]))
            obs.close()
        said = wrote[0][2][0][:70] if wrote[0][2] else ""
        print(f"{label:48} {wrote[0][0]:>4}  {wrote[0][1]:>26}  {wrote[1][1]:>30}  exit(empty)={wrote[1][0]} {said!r}")
    shutil.rmtree(scratch / "copy", ignore_errors=True)
    print("\n== what each command does to the file of the OLDEST release in the corpus (a copy of its dump, WAL mode): the tables it makes, and what else it does")
    oldest = sorted(p.stem for p in corpus.glob("0.*.sql"))[0]
    for label, args, pw in OPERATOR_FORMS[:1] + OPERATOR_FORMS[9:11] + OPERATOR_FORMS[13:15]:
        for release in (oldest, "0.11.0"):
            d = scratch / f"old-{release}-{re.sub('[^a-z0-9]+', '-', label)}"
            d.mkdir()
            load_dump(corpus / f"{release}.sql", d / "state.db")
            before = set(tables_of(d / "state.db"))
            fp_before = FP.load(corpus / f"{release}.sql")
            code, out, err = run_operator(a.binary, a.prikk, d, *args, password=pw)
            after = set(tables_of(d / "state.db"))
            marker = "pending_rewrite" in after
            con = sqlite3.connect(d / "state.db")
            fp_after = FP.fingerprint(con)
            con.close()
            columns = sorted({p.split("/columns/")[0].rsplit("/", 1)[-1] + "." + p.split("/columns/")[1].split("/")[0] for p, x, y in FP.differences(fp_before, fp_after) if "/columns/" in p and x == "<absent>"})
            print(f"  {release:7} {label:40} exit {code}: tables made: {sorted(after - before) or 'none'}; gone: {sorted(before - after) or 'none'}; columns added: {len(columns)}" + ("; the rewrite marker is left" if marker else ""))
            shutil.rmtree(d, ignore_errors=True)
    print("\n  (every command above was also run on every release's file in `open`: its third open is `account list --check`)")


# -------------------------------------------------------------------------------------------------------------------- statements


def statements_of(text):
    """The complete SQL statements of a dump, in order (comments between them dropped)."""
    out, cur = [], ""
    for line in text.splitlines():
        if not cur and (not line.strip() or line.startswith("--")):
            continue
        cur += line + "\n"
        if sqlite3.complete_statement(cur):
            out.append(cur.strip())
            cur = ""
    return out


DATA_STEPS = [
    ("accounts: give every account a key (WHERE handle_key IS NULL)", "UPDATE accounts SET handle_key = lower(user) WHERE handle_key IS NULL"),
    ("accounts: recompute handle_collides for every account", "UPDATE accounts SET handle_collides = CASE WHEN (SELECT COUNT(*) FROM accounts a2 WHERE a2.handle_key = accounts.handle_key) > 1 THEN 1 ELSE 0 END"),
    ("accounts: count the colliding ones", "SELECT COUNT(*) FROM accounts WHERE handle_collides = 1"),
    ("tokens: find the tokens without an id", "SELECT rowid FROM tokens WHERE id IS NULL ORDER BY rowid"),
    ("tokens: give a name to every unnamed token", "UPDATE tokens SET name = '(created before 0.10.0)' WHERE name IS NULL"),
    ("sessions: is the old table there", "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'sessions'"),
    ("the rewrite marker: is it there", "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'pending_rewrite'"),
]


def cmd_statements(a):
    """On a current file (one 0.14.0 opened it), run **every** `CREATE` of the schema as `IF NOT EXISTS`, and each data step of the account step, each
    in its own transaction, and say how many bytes of the log each wrote (an idle connection keeps the log; each statement is followed by a read of
    its size). Nothing is run twice and nothing is changed but what the statement does."""
    scratch = pathlib.Path(a.scratch).resolve()
    scratch.mkdir(parents=True)
    cur = scratch / "current"
    shutil.copytree(a.real, cur, symlinks=True)
    run_server(a.binary, a.prikk, cur)
    db = cur / "state.db"
    obs = sqlite3.connect(db)
    obs.execute("PRAGMA wal_checkpoint(TRUNCATE)")
    con = sqlite3.connect(db, isolation_level=None)
    con.execute("PRAGMA busy_timeout = 5000")
    rows = lambda: (con.execute("SELECT COUNT(*) FROM accounts").fetchone()[0], con.execute("SELECT COUNT(*) FROM tokens").fetchone()[0])
    print(f"the current file: {rows()[0]} account(s), {rows()[1]} token(s), {size(db)} bytes")
    creates = [s for s in statements_of(pathlib.Path(a.fresh).read_text()) if re.match(r"CREATE (TABLE|UNIQUE INDEX|INDEX|TRIGGER)", s)]
    wrote_creates = []
    for stmt in creates:
        stmt = re.sub(r"^(CREATE (?:TABLE|UNIQUE INDEX|INDEX|TRIGGER)) (?!IF NOT EXISTS)", r"\1 IF NOT EXISTS ", stmt)
        before = size(str(db) + "-wal")
        con.execute("BEGIN IMMEDIATE")
        con.execute(stmt)
        con.execute("COMMIT")
        if size(str(db) + "-wal") != before:
            wrote_creates.append(stmt.split("\n")[0][:80])
    print(f"{len(creates)} `CREATE ... IF NOT EXISTS` statement(s) of the schema (tables, indexes, triggers), each in its own transaction: "
          f"{'none wrote to the log' if not wrote_creates else 'WROTE: ' + '; '.join(wrote_creates)}")
    print("the data steps of the account step, each in its own transaction (what it wrote to the log, in bytes; how many rows it changed):")
    for label, stmt in DATA_STEPS:
        before = size(str(db) + "-wal")
        con.execute("BEGIN IMMEDIATE")
        cur_ = con.execute(stmt)
        changed = cur_.rowcount if stmt.startswith("UPDATE") else "-"
        con.execute("COMMIT")
        print(f"  {label:62} wrote {size(str(db) + '-wal') - before:>6} byte(s); rows changed (as SQLite counts them): {changed}")
    con.close()
    obs.close()



# ---------------------------------------------------------------------------------------------------------------------- large


def cmd_large(a):
    scratch = pathlib.Path(a.scratch).resolve()
    scratch.mkdir(parents=True)
    d = scratch / "large"
    d.mkdir()
    db = d / "state.db"
    load_dump(a.fresh, db)
    con = sqlite3.connect(db)
    t0 = time.monotonic()
    con.executescript(
        f"WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {int(a.accounts)}) "
        "INSERT INTO accounts (user, display_name, email, password_hash, created_at, handle_key, handle_collides) "
        "SELECT 'user' || i, 'User ' || i, NULL, NULL, 1700000000, 'user' || i, 0 FROM n;"
    )
    con.commit()
    con.execute("PRAGMA wal_checkpoint(TRUNCATE)")
    con.close()
    print(f"built a file with {a.accounts} accounts in {time.monotonic() - t0:.1f} s: {size(db)} bytes")
    for n in range(1, a.starts + 1):
        before_wal = size(str(db) + "-wal")
        obs = sqlite3.connect(db)
        obs.execute("PRAGMA wal_checkpoint(TRUNCATE)")
        lines, code, took, listened = run_server(a.binary, a.prikk, d, timeout=a.timeout)
        print(f"start {n}: {'listened after %.1f s' % took if listened else 'did NOT listen within %d s' % a.timeout}; exit {code}; the log grew by {size(str(db) + '-wal')} bytes")
        obs.close()
        for l in lines:
            if re.search(r"account|accounts|handle|token|rewrite|migrat", l):
                print("    | " + l)
        if not listened:
            break
    shutil.rmtree(d, ignore_errors=True)


# ------------------------------------------------------------------------------------------------------------------- self-test


if "--self-test" in sys.argv:
    import tempfile
    import unittest

    class Parts(unittest.TestCase):
        def snapshot(self, sql):
            with tempfile.TemporaryDirectory() as t:
                p = pathlib.Path(t) / "a.db"
                c = sqlite3.connect(p)
                c.executescript(sql)
                c.commit()
                c.close()
                return rows_of(p)

        def test_no_difference_is_no_line(self):
            a = self.snapshot("CREATE TABLE accounts (user TEXT, handle_key TEXT); INSERT INTO accounts VALUES ('A', NULL);")
            self.assertEqual(compare_rows(a, a), ([], []))

        def test_a_key_that_a_step_adds_is_expected_and_another_change_is_not(self):
            a = self.snapshot("CREATE TABLE accounts (user TEXT, handle_key TEXT); INSERT INTO accounts VALUES ('A', NULL);")
            b = self.snapshot("CREATE TABLE accounts (user TEXT, handle_key TEXT); INSERT INTO accounts VALUES ('A', 'a');")
            lines, unexpected = compare_rows(a, b)
            self.assertEqual(len(lines), 1)
            self.assertEqual(unexpected, [])
            c = self.snapshot("CREATE TABLE accounts (user TEXT, handle_key TEXT); INSERT INTO accounts VALUES ('B', NULL);")
            self.assertEqual(len(compare_rows(a, c)[1]), 1)

        def test_a_dropped_sessions_table_is_expected_a_dropped_other_is_not(self):
            a = self.snapshot("CREATE TABLE sessions (id TEXT); CREATE TABLE other (id TEXT);")
            b = self.snapshot("CREATE TABLE x (id TEXT);")
            lines, unexpected = compare_rows(a, b)
            self.assertEqual(len(unexpected), 1)
            self.assertIn("other", unexpected[0])

        def test_a_masked_random_column_is_not_a_difference(self):
            a = self.snapshot("CREATE TABLE tokens (id TEXT, name TEXT); INSERT INTO tokens VALUES ('x', 'n');")
            b = self.snapshot("CREATE TABLE tokens (id TEXT, name TEXT); INSERT INTO tokens VALUES ('y', 'n');")
            self.assertEqual(compare_rows(a, b, mask=RANDOM_COLUMNS), ([], []))
            self.assertEqual(len(compare_rows(a, b)[0]), 1)

        def test_the_lines_of_two_starts_are_compared_as_sets_without_the_sizes(self):
            self.assertTrue(same_lines(["a 1 MiB", "b"], ["b", "a 2 MiB"]))
            self.assertFalse(same_lines(["a"], ["b"]))

        def test_statements_are_split_at_their_semicolons_not_inside_a_trigger(self):
            text = "-- c\nCREATE TABLE t (a);\nCREATE TRIGGER x BEFORE DELETE ON t BEGIN SELECT 1; END;\nINSERT INTO t VALUES (1);\n"
            self.assertEqual(len(statements_of(text)), 3)

        def test_a_dump_loads_in_wal_mode(self):
            with tempfile.TemporaryDirectory() as t:
                dump = pathlib.Path(t) / "d.sql"
                dump.write_text("-- header\nCREATE TABLE a (x INTEGER);\nINSERT INTO a VALUES (1);\n")
                load_dump(dump, pathlib.Path(t) / "f.db")
                c = sqlite3.connect(pathlib.Path(t) / "f.db")
                self.assertEqual(c.execute("PRAGMA journal_mode").fetchone()[0], "wal")
                self.assertEqual(c.execute("SELECT x FROM a").fetchall(), [(1,)])

    sys.exit(0 if unittest.TextTestRunner(verbosity=1).run(unittest.defaultTestLoader.loadTestsFromTestCase(Parts)).wasSuccessful() else 1)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("what", choices=["open", "operators", "large", "statements"])
    p.add_argument("scratch")
    p.add_argument("--binary", required=True)
    p.add_argument("--prikk", required=True)
    p.add_argument("--corpus")
    p.add_argument("--fresh", required=True)
    p.add_argument("--real")
    p.add_argument("--only", nargs="*")
    p.add_argument("--accounts", type=int, default=100000)
    p.add_argument("--timeout", type=int, default=600)
    p.add_argument("--starts", type=int, default=2, help="how many starts `large` times (each is a full start of the server)")
    a = p.parse_args()
    for name in ("binary", "prikk", "corpus", "fresh", "real"):
        if getattr(a, name):
            setattr(a, name, str(pathlib.Path(getattr(a, name)).resolve()))
    {"open": cmd_open, "operators": cmd_operators, "large": cmd_large, "statements": cmd_statements}[a.what](a)


if __name__ == "__main__":
    main()
