#!/usr/bin/env python3
"""Seed one planeter release with its own binary and keep its database as a text dump (the corpus of 0.15.0, package A).

    seed.py SCRATCH RELEASE --binary PLANETER --prikk DIR --prikk-version V --asset-sha256 HEX --published DATE --out DUMP.sql
                [--build-commit HEX] [--keep-data DIR]
    seed.py --self-test

The release's **own binary** runs on a fresh data directory with its prikk first on `PATH` (nothing is compiled; `tools/upgrade-look/fetch.py` fetches
the files and checks them against their published `.sha256`). It does what the upgrade look's seeding does, **as far as that release can**: two accounts
with passwords, an access token, a signed-in session, two repositories (one with history, one with an open proposal). An old release has less: before
0.10.0 there is no command that makes an account, and a sign-in needs a provider that this machine cannot be (the address must be public https), so
those releases are **started once and stopped cleanly**: what they made at the start is their database. What each step did is **written into the
dump's header**, and nothing is invented: no row is added by SQL.

Then the server is stopped (SIGTERM, which is its clean stop), and the database is read **after** the stop and written as text: the schema and the
rows (Python's `iterdump`), under a header comment holding the provenance. **Never a binary database file.** Passwords, tokens and cookies are
throw-away, made for this run, printed nowhere. SCRATCH is a new directory (the caller deletes it). Standard library only; run with `python3 -I`."""
import argparse
import hashlib
import json
import os
import pathlib
import re
import secrets
import shutil
import signal
import socket
import sqlite3
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request


def version_tuple(v):
    return tuple(int(x) for x in v.split("."))


def header(release, published, asset_sha, build_commit, prikk_version, steps, user_version, journal, exit_status, made):
    lines = [
        "-- planeter corpus dump: the database of one release, made by that release's own binary (a text dump, never a binary file)",
        f"-- release: {release} (published {published})",
        f"-- planeter asset: planeter-x86_64-unknown-linux-gnu.tar.gz, sha256 {asset_sha} (equal to the published .sha256)",
        f"-- build commit: {build_commit or 'not recorded'}",
        f"-- prikk: {prikk_version} (the prikk this release needs; its asset was checked against its published .sha256)",
        f"-- made: {made}; the server was stopped with SIGTERM (exit status {exit_status}) and the file was read after the stop",
        f"-- the file as it was: PRAGMA user_version = {user_version}; journal_mode = {journal}",
        "-- seeded by tools/schema-corpus/seed.py (the upgrade look's seeding, as far as the release can):",
    ]
    lines += [f"--   {s}" for s in steps]
    lines += [
        "-- passwords, tokens and sign-in cookies are throw-away (made for this run, kept nowhere else); no row was added by SQL;",
        "-- the one thing written over is the run's directory in `repositories.path`, which reads /corpus here (no path of a machine is kept)",
        "-- load it:  sqlite3 FILE < this-file   (or Python's executescript); the file's own pages (free pages, the log) are not in a dump",
        "",
    ]
    return "\n".join(lines)


def dump_text(db_path, scratch=None):
    """The schema and the rows of a database file, read after the server stopped, as text. `scratch`, when given, is the directory the run was made in:
    its path (the one place it is stored is `repositories.path`) is written as `/corpus`, so that no path of a person's machine is in a fixture."""
    tmp = pathlib.Path(str(db_path) + ".read")
    shutil.copy(db_path, tmp)
    for suffix in ("-wal", "-shm"):
        src = pathlib.Path(str(db_path) + suffix)
        if src.exists():
            shutil.copy(src, str(tmp) + suffix)
    con = sqlite3.connect(tmp)
    user_version = con.execute("PRAGMA user_version").fetchone()[0]
    journal = con.execute("PRAGMA journal_mode").fetchone()[0]
    body = "\n".join(con.iterdump()) + "\n"
    if scratch:
        body = body.replace(str(scratch), "/corpus")
    con.close()
    for p in (tmp, pathlib.Path(str(tmp) + "-wal"), pathlib.Path(str(tmp) + "-shm")):
        p.unlink(missing_ok=True)
    return body, user_version, journal


if "--self-test" in sys.argv:
    import tempfile
    import unittest

    class Parts(unittest.TestCase):
        def test_the_header_says_where_it_came_from(self):
            h = header("0.12.0", "2026-12-07", "ab" * 32, "cd" * 20, "0.63.0", ["accounts"], 0, "wal", 0, "2026-12-26")
            for needle in ("release: 0.12.0", "sha256 " + "ab" * 32, "prikk: 0.63.0", "SIGTERM", "user_version = 0", "no row was added by SQL"):
                self.assertIn(needle, h)
            self.assertTrue(all(line.startswith("--") for line in h.splitlines() if line))

        def test_a_dump_loads_back_to_the_same_rows(self):
            with tempfile.TemporaryDirectory() as d:
                p = pathlib.Path(d) / "a.db"
                con = sqlite3.connect(p)
                con.execute("PRAGMA journal_mode=WAL")
                con.execute("CREATE TABLE t (k TEXT PRIMARY KEY, v INTEGER)")
                con.execute("INSERT INTO t VALUES ('a', 1)")
                con.commit()
                body, uv, journal = dump_text(p)
                con.close()
                self.assertEqual((uv, journal), (0, "wal"))
                other = sqlite3.connect(":memory:")
                other.executescript(body)
                self.assertEqual(other.execute("SELECT * FROM t").fetchall(), [("a", 1)])

        def test_the_scratch_path_is_not_in_the_dump(self):
            with tempfile.TemporaryDirectory() as d:
                p = pathlib.Path(d) / "a.db"
                con = sqlite3.connect(p)
                con.execute("CREATE TABLE r (path TEXT)")
                con.execute("INSERT INTO r VALUES (?)", (f"{d}/data/repos/x",))
                con.commit()
                con.close()
                body, _, _ = dump_text(p, d)
                self.assertNotIn(d, body)
                self.assertIn("/corpus/data/repos/x", body)

        def test_versions_compare_as_numbers(self):
            self.assertLess(version_tuple("0.9.0"), version_tuple("0.10.0"))

    sys.argv = [sys.argv[0]]
    sys.exit(0 if unittest.TextTestRunner(verbosity=1).run(unittest.defaultTestLoader.loadTestsFromTestCase(Parts)).wasSuccessful() else 1)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("scratch")
    p.add_argument("release")
    p.add_argument("--binary", required=True)
    p.add_argument("--prikk", required=True, help="the directory that holds the prikk this release runs with")
    p.add_argument("--prikk-version", required=True)
    p.add_argument("--asset-sha256", required=True)
    p.add_argument("--published", required=True)
    p.add_argument("--build-commit")
    p.add_argument("--out", required=True)
    p.add_argument("--fresh", action="store_true", help="start and stop only: a database made by the binary and never used (the reference)")
    p.add_argument("--keep-data", help="copy the seeded data directory here (the real route of the inventory); never into the repository")
    a = p.parse_args()

    W = pathlib.Path(a.scratch).resolve()
    BIN, PRIKK = pathlib.Path(a.binary).resolve(), pathlib.Path(a.prikk).resolve()
    for d in ("data/repos", "data/artifacts", "data/spool", "maint", "maint-keys", "server-home"):
        (W / d).mkdir(parents=True)
    path = f"{PRIKK}:{os.environ['PATH']}"
    steps, secrets_seen = [], {}

    def s():
        sock = socket.socket()
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
        sock.close()
        return port

    PORT = s()
    env = dict(
        PATH=path, HOME=str(W / "server-home"), PLANETER_ADDR=f"127.0.0.1:{PORT}", PLANETER_REPOS_ROOT=str(W / "data/repos"),
        PLANETER_DB=str(W / "data/state.db"), PLANETER_CONTENT_ORIGIN="https://raw.invalid", PLANETER_ARTIFACT_DIR=str(W / "data/artifacts"),
        PLANETER_SPOOL_DIR=str(W / "data/spool"), PLANETER_SPOOL_BUDGET_MB="64",
    )

    def clean(text):
        for secret, name in secrets_seen.items():
            text = text.replace(secret, f"<{name}>")
        return text.replace(str(W), "<run>")

    log = W / "server.log"
    server = subprocess.Popen([str(BIN)], env=env, cwd=W, stdout=open(log, "a"), stderr=subprocess.STDOUT)
    for _ in range(600):
        if server.poll() is not None:
            sys.exit(clean(f"the server did not start (exit {server.returncode}): {log.read_text()}"))
        try:
            socket.create_connection(("127.0.0.1", PORT), 0.2).close()
            time.sleep(1.0)
            break
        except OSError:
            time.sleep(0.1)
    else:
        sys.exit("the server did not listen")
    steps.append("started the release's own binary on a fresh data directory, its prikk first on PATH")

    def operator(*args, password=None):
        cmd = [str(BIN), "operator", *args]
        kw = {}
        if password is not None:
            r_fd, w_fd = os.pipe()
            os.write(w_fd, (password + "\n").encode())
            os.close(w_fd)
            cmd += ["--password-fd", str(r_fd)]
            kw["pass_fds"] = (r_fd,)
        r = subprocess.run(cmd, env=env, cwd=W, capture_output=True, text=True, **kw)
        if password is not None:
            os.close(r_fd)
        return r.returncode, r.stdout.strip(), r.stderr.strip()

    class NoRedirect(urllib.request.HTTPRedirectHandler):
        def redirect_request(self, *x):
            return None

    opener = urllib.request.build_opener(NoRedirect)

    def http(method, path_, body=None, headers=None):
        rq = urllib.request.Request(f"http://127.0.0.1:{PORT}{path_}", data=body, method=method, headers={"Accept-Language": "en", **(headers or {})})
        try:
            with opener.open(rq, timeout=300) as r:
                return r.status, r.headers, r.read()
        except urllib.error.HTTPError as e:
            return e.code, e.headers, e.read()

    can_operate = not a.fresh and version_tuple(a.release) >= (0, 10, 0)  # `operator account` and `operator token` arrive in 0.10.0
    token = None
    if can_operate:
        passwords = {u: secrets.token_urlsafe(18) for u in ("alice", "bob")}
        for u, pw in passwords.items():
            secrets_seen[pw] = f"password of {u}"
            code, out, err = operator("account", "create", u, "--name", u.title(), password=pw)
            steps.append(f"operator account create {u}: " + ("done" if code == 0 else f"refused (exit {code}): {clean(err or out)[:120]}"))
        code, out, err = operator("token", "create", "alice", "--name", "corpus", "--scope", "full", "--expires-days", "2")
        if code == 0:
            token = out.splitlines()[-1]
            secrets_seen[token] = "token"
        steps.append("operator token create alice: " + ("done" if code == 0 else f"refused (exit {code}): {clean(err or out)[:120]}"))
        st, headers, body = http("GET", "/login")
        jar = {c.split("=", 1)[0]: c.split(";", 1)[0].split("=", 1)[1] for c in headers.get_all("set-cookie") or []}
        m = re.search(r'name="csrf" value="([^"]+)"', body.decode(errors="replace"))
        if st == 200 and m:
            st, headers, _ = http(
                "POST", "/login", urllib.parse.urlencode({"csrf": m.group(1), "username": "alice", "password": passwords["alice"]}).encode(),
                {"Content-Type": "application/x-www-form-urlencoded", "Cookie": "; ".join(f"{k}={v}" for k, v in jar.items())},
            )
            steps.append(f"sign-in of alice by the form: status {st} (a session was made)" if st in (302, 303) else f"sign-in of alice by the form: status {st} (no session)")
        else:
            steps.append(f"sign-in page: status {st}, no csrf field found; no sign-in made")
    elif a.fresh:
        steps.append("nothing: the binary was started once and stopped, and the database is as it made it (the reference every other file is held to)")
    else:
        steps.append(
            "no account, token or session: before 0.10.0 no command makes an account and a sign-in needs a provider at a public https address "
            "(not possible here); the release was started and stopped, and what it made at the start is its database"
        )

    def prikk(cwd, *args):
        e = dict(PATH=path, HOME=str(W / "maint-keys"), XDG_CONFIG_HOME=str(W / "maint-keys"))
        r = subprocess.run(["prikk", *args], cwd=cwd, env=e, capture_output=True, text=True)
        return r.returncode, (r.stdout + r.stderr).strip()

    def api(method, path_, body=None, ctype=None):
        h = {"Authorization": f"Bearer {token}"}
        if ctype:
            h["Content-Type"] = ctype
        st, _, answer = http(method, path_, body, h)
        try:
            return st, json.loads(answer)
        except ValueError:
            return st, answer

    def framed(magic, meta, payload):
        m = json.dumps(meta).encode()
        return magic + len(m).to_bytes(8, "big") + m + payload

    if token:
        M = W / "maint"
        ok = True
        for args in (("setup",),):
            code, out = prikk(M, *args)
            ok = ok and code == 0
        (M / "README.md").write_text("# corpus\n")
        (M / "one.txt").write_text("one\n")
        for msg, extra in (("first", "one.txt"), ("second", "two.txt")):
            if msg == "second":
                (M / "two.txt").write_text("two\n")
            for args in (("commit", "--from-worktree", "-m", msg), ("seal", "--allow-no-audit")):
                code, out = prikk(M, *args)
                if code:
                    ok = False
                    steps.append(f"prikk {' '.join(args)}: refused (exit {code}): {clean(out)[:140]}")
        archive = W / "maint.archive"
        code, out = prikk(M, "archive", "export", str(archive))
        if code or not archive.exists():
            steps.append(f"prikk archive export: refused (exit {code}): {clean(out)[:140]}; no repository could be made from an archive")
        else:
            made = []
            for name in ("history", "proposed"):
                st, stage = api(
                    "POST", "/api/v1/repos/import", framed(b"PLANETER-IMPORT-1\n", {"owner": "alice", "name": name, "visibility": "private"}, archive.read_bytes()),
                    "application/octet-stream",
                )
                if st not in (200, 201):
                    steps.append(f"creating alice/{name} from an archive: stage refused, status {st}: {clean(str(stage))[:120]}")
                    continue
                adopt = [{"key_id": k["key_id"], "fingerprint": k["fingerprint"]} for k in stage["keys"]]
                st, done = api("POST", f"/api/v1/repos/import/{stage['stage_id']}/confirm", json.dumps({"adopt": adopt}).encode(), "application/json")
                steps.append(f"created alice/{name} from the maintainer's archive (the keys adopted): status {st}")
                if st in (200, 201):
                    made.append(name)
            if "proposed" in made:
                st, _, have = http("GET", "/api/v1/repos/alice/proposed/transport/have?ref=heads/main", headers={"Authorization": f"Bearer {token}"})
                (W / "have.bin").write_bytes(have)
                (M / "proposed.txt").write_text("proposed\n")
                for args in (("commit", "--from-worktree", "-m", "third"), ("seal", "--allow-no-audit")):
                    prikk(M, *args)
                code, out = prikk(M, "sync", "build", "heads/main", "--have", str(W / "have.bin"), "--output", str(W / "third.artifact"))
                st, hist = api("GET", "/api/v1/repos/alice/proposed/history")
                if code == 0 and st == 200 and hist.get("entries"):
                    tip = hist["entries"][0]["block_id"]
                    st, sent = api(
                        "POST", "/api/v1/repos/alice/proposed/transport/propose",
                        framed(b"PLANETER-PROPOSE-1\n", {"base": tip, "target_ref": "heads/main", "title": "corpus proposal", "client": "corpus"}, (W / "third.artifact").read_bytes()),
                        "application/octet-stream",
                    )
                    steps.append(f"a proposal on alice/proposed: status {st}")
                else:
                    steps.append(f"a proposal on alice/proposed: not made (sync build exit {code}, history status {st}): {clean(out)[:100]}")

    server.send_signal(signal.SIGTERM)
    try:
        status = server.wait(60)
    except subprocess.TimeoutExpired:
        server.kill()
        sys.exit("the server did not stop at SIGTERM")
    steps.append(f"stopped the server with SIGTERM: exit status {status}")
    start_lines = [l for l in clean(log.read_text()).splitlines() if l.strip()]
    steps.append("what the server printed (" + str(len(start_lines)) + " lines): " + " | ".join(start_lines)[:400])

    body, user_version, journal = dump_text(W / "data/state.db", W)
    made = time.strftime("%Y-%m-%d", time.localtime())
    out = pathlib.Path(a.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(header(a.release, a.published, a.asset_sha256, a.build_commit, a.prikk_version, steps, user_version, journal, status, made) + body, encoding="utf-8")
    if a.keep_data:
        shutil.copytree(W / "data", a.keep_data, symlinks=True)
    print(f"{a.release}: {len(body.splitlines())} lines, {out.stat().st_size} bytes -> {out}")
    for st_ in steps[:-1]:
        print("  " + st_[:200])


main()
