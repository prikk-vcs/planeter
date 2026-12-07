#!/usr/bin/env python3
"""The upgrade look: an older planeter release (with its prikk) makes data, a copy of it is started by the candidate (with its prikk), and the
facts are printed: the start's lines, the sizes of the database before and after, every table's rows, the old cookie, sign-in and token, the
formats of the repositories, a delivery, a new repository, and (once) the older binary started on what the candidate touched.

    upgrade_look.py SCRATCH --old PLANETER --old-prikk DIR --new PLANETER --new-prikk DIR [--client PLANETER-CLIENT --tls-terminator EXAMPLE]
                    [--no-going-back]

SCRATCH is a new directory (it holds throw-away keys and data; the caller deletes it). `--old-prikk` and `--new-prikk` name the directories that
hold the `prikk` each side runs with. The binaries are named by the caller (`tools/upgrade-look/fetch.py` downloads a release's file and checks
it against its published `.sha256`); this program downloads nothing and adds nothing to any trust store. Passwords, tokens and cookies are
never printed. It prints facts and judges nothing: read them. `--self-test` runs the tests of its own parsing and exits."""
import argparse, hashlib, json, os, pathlib, re, secrets, shutil, socket, sqlite3, subprocess, sys, time, urllib.error, urllib.parse, urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[2]
TLS = ROOT / "crates/planeter-client/tests/fixtures/tls"


def arguments(argv):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("scratch")
    parser.add_argument("--old", required=True)
    parser.add_argument("--old-prikk", required=True)
    parser.add_argument("--new", required=True)
    parser.add_argument("--new-prikk", required=True)
    parser.add_argument("--client")
    parser.add_argument("--tls-terminator")
    parser.add_argument("--no-going-back", action="store_true")
    a = parser.parse_args(argv)
    if bool(a.client) != bool(a.tls_terminator):
        parser.error("--client and --tls-terminator go together (a delivery needs both)")
    for name in ("old", "old_prikk", "new", "new_prikk", "client", "tls_terminator"):
        v = getattr(a, name)
        if v and not pathlib.Path(v).exists():
            parser.error(f"--{name.replace('_', '-')}: {v} does not exist")
    a.client = str(pathlib.Path(a.client).resolve()) if a.client else None
    a.tls_terminator = str(pathlib.Path(a.tls_terminator).resolve()) if a.tls_terminator else None
    return a


if "--self-test" in sys.argv:
    import unittest

    class Parsing(unittest.TestCase):
        def test_needs_the_four_files(self):
            with self.assertRaises(SystemExit):
                arguments(["x"])

        def test_client_and_terminator_go_together(self):
            with self.assertRaises(SystemExit):
                arguments(["x", "--old", "/", "--old-prikk", "/", "--new", "/", "--new-prikk", "/", "--client", "/"])

        def test_a_full_line_parses(self):
            a = arguments(["x", "--old", "/", "--old-prikk", "/", "--new", "/", "--new-prikk", "/", "--client", "/", "--tls-terminator", "/"])
            self.assertEqual((a.scratch, a.no_going_back), ("x", False))

        def test_a_missing_file_is_named(self):
            with self.assertRaises(SystemExit):
                arguments(["x", "--old", "/nonexistent-file", "--old-prikk", "/", "--new", "/", "--new-prikk", "/"])

    sys.argv = [sys.argv[0]]
    unittest.main(verbosity=1)

ARGS = arguments(sys.argv[1:])
W, OLD, OLD_PRIKK, NEW, NEW_PRIKK = (pathlib.Path(x).resolve() for x in (ARGS.scratch, ARGS.old, ARGS.old_prikk, ARGS.new, ARGS.new_prikk))
for d in ("data/repos", "data/artifacts", "data/spool", "maint", "maint-keys", "server-home", "client-state"):
    (W / d).mkdir(parents=True)
PATHS = {"old": f"{OLD_PRIKK}:{os.environ['PATH']}", "new": f"{NEW_PRIKK}:{os.environ['PATH']}"}
BIN = {"old": OLD, "new": NEW}

def free_port():
    s = socket.socket(); s.bind(("127.0.0.1", 0)); p = s.getsockname()[1]; s.close(); return p

PORT, TLS_PORT = free_port(), free_port()

def clean(text):
    for secret, name in SECRETS.items():
        text = text.replace(secret, f"<{name}>")
    return text.replace(str(W), "<run>")

SECRETS = {}

def out(*a):
    print(clean(" ".join(str(x) for x in a)), flush=True)

def env(version, data):
    d = W / data
    return dict(PATH=PATHS[version], HOME=str(W / "server-home"), PLANETER_ADDR=f"127.0.0.1:{PORT}", PLANETER_REPOS_ROOT=str(d / "repos"),
                PLANETER_DB=str(d / "state.db"), PLANETER_CONTENT_ORIGIN="https://raw.invalid", PLANETER_ARTIFACT_DIR=str(d / "artifacts"),
                PLANETER_SPOOL_DIR=str(d / "spool"), PLANETER_SPOOL_BUDGET_MB="64")

server = None
def start(version, data):
    global server
    log = W / f"server-{version}.log"
    mark = log.stat().st_size if log.exists() else 0
    server = subprocess.Popen([str(BIN[version])], env=env(version, data), cwd=W, stdout=open(log, "a"), stderr=subprocess.STDOUT)
    for _ in range(600):
        if server.poll() is not None:
            break
        try:
            socket.create_connection(("127.0.0.1", PORT), 0.2).close()
            time.sleep(1.0)
            return log.read_text()[mark:]
        except OSError:
            time.sleep(0.1)
    sys.exit(clean("server did not start: " + log.read_text()))

def stop():
    server.terminate()
    code = server.wait(60)
    out(f"server stopped, exit {code}")

def operator(version, data, *args, password=None):
    cmd = [str(BIN[version]), "operator", *args]
    kw = {}
    if password is not None:
        r_fd, w_fd = os.pipe()
        os.write(w_fd, (password + "\n").encode()); os.close(w_fd)
        cmd += ["--password-fd", str(r_fd)]
        kw["pass_fds"] = (r_fd,)
    r = subprocess.run(cmd, env=env(version, data), cwd=W, capture_output=True, text=True, **kw)
    if password is not None:
        os.close(r_fd)
    if r.returncode:
        sys.exit(clean(f"operator {args}: {r.stdout}{r.stderr}"))
    return r.stdout.strip()

class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *a):
        return None

OPENER = urllib.request.build_opener(NoRedirect)

def http(method, path, body=None, headers=None):
    h = {"Accept-Language": "en"}
    h.update(headers or {})
    rq = urllib.request.Request(f"http://127.0.0.1:{PORT}{path}", data=body, method=method, headers=h)
    try:
        with OPENER.open(rq, timeout=300) as r:
            return r.status, r.headers, r.read()
    except urllib.error.HTTPError as e:
        return e.code, e.headers, e.read()

def cookies_of(headers):
    return {c.split("=", 1)[0]: c.split(";", 1)[0].split("=", 1)[1] for c in headers.get_all("set-cookie") or []}

def sign_in(user, password):
    st, headers, body = http("GET", "/login")
    jar = cookies_of(headers)
    field = re.search(r'name="csrf" value="([^"]+)"', body.decode()).group(1)
    st, headers, body = http("POST", "/login", urllib.parse.urlencode({"csrf": field, "username": user, "password": password}).encode(),
                             {"Content-Type": "application/x-www-form-urlencoded", "Cookie": "; ".join(f"{k}={v}" for k, v in jar.items())})
    jar.update(cookies_of(headers))
    for v in jar.values():
        SECRETS.setdefault(v, "cookie")
    return st, "; ".join(f"{k}={v}" for k, v in jar.items() if v)

def prikk(version, cwd, keys, *args):
    e = dict(PATH=PATHS[version], HOME=str(W / keys), XDG_CONFIG_HOME=str(W / keys))
    r = subprocess.run(["prikk", *args], cwd=cwd, env=e, capture_output=True, text=True)
    if r.returncode:
        sys.exit(clean(f"prikk {args}: {r.stdout}{r.stderr}"))
    return r.stdout.strip()

def find(o, k):
    if isinstance(o, dict):
        if isinstance(o.get(k), str):
            return o[k]
        o = list(o.values())
    if isinstance(o, list):
        for v in o:
            r = find(v, k)
            if r:
                return r
    return None

def framed(magic, meta, payload):
    m = json.dumps(meta).encode()
    return magic + len(m).to_bytes(8, "big") + m + payload

def bearer(extra=None):
    return {"Authorization": f"Bearer {TOKEN}", **(extra or {})}

def api(method, path, body=None, ctype=None):
    st, _, answer = http(method, path, body, bearer({"Content-Type": ctype} if ctype else None))
    try:
        return st, json.loads(answer)
    except ValueError:
        return st, answer

def hosted(data):
    return sorted(p for p in (W / data / "repos").glob("*/*") if (p / ".prikk").is_dir())

def formats(version, data, label):
    for p in hosted(data):
        try:
            v = json.loads(prikk(version, p, "server-home", "format", "show", "--format", "json"))
        except SystemExit:  # a prikk without `format show` (0.60.0): read the marker
            v = {"FORMAT marker": (p / ".prikk/FORMAT").read_text().strip()}
        out(f"  {label}: format of {p.relative_to(W / data / 'repos')}: {json.dumps(v)}")

def read_repo(name):
    st, hist = api("GET", f"/api/v1/repos/alice/{name}/history")
    entries = [e["block_id"][:12] for e in hist["entries"]] if st == 200 else hist
    st2, ver = api("GET", f"/api/v1/repos/alice/{name}/verify")
    st3, tree = api("GET", f"/api/v1/repos/alice/{name}/tree")
    names = f"{len(tree.get('entries', []))} entries" if isinstance(tree, dict) else tree
    out(f"  alice/{name}: history {st} {entries}; verify {st2} ok={ver.get('ok') if isinstance(ver, dict) else ver}; tree {st3} {names}")

# ------------------------------------------------------------------ with the released 0.11.0 and prikk 0.60.0
out("==== the older planeter, with its prikk")
out(subprocess.run([str(OLD), "--version"], capture_output=True, text=True).stdout.strip().replace("\n", "; "))
out(prikk("old", W, "maint-keys", "--version"))
PASSWORD = {u: secrets.token_urlsafe(18) for u in ("alice", "bob")}
for u, p in PASSWORD.items():
    SECRETS[p] = f"password of {u}"
out("start:", start("old", "data").strip())
for u, p in PASSWORD.items():
    out(operator("old", "data", "account", "create", u, "--name", u.title(), password=p))
TOKEN = operator("old", "data", "token", "create", "alice", "--name", "upgrade", "--scope", "full", "--expires-days", "2").splitlines()[-1]
SECRETS[TOKEN] = "token"
st, OLD_COOKIE = sign_in("alice", PASSWORD["alice"])
out("sign-in of alice by the form:", st)

M = W / "maint"
prikk("old", M, "maint-keys", "setup")
(M / "README.md").write_text("# upgrade\n"); (M / "one.txt").write_text("one\n")
prikk("old", M, "maint-keys", "commit", "--from-worktree", "-m", "first"); prikk("old", M, "maint-keys", "seal", "--allow-no-audit")
(M / "two.txt").write_text("two\n")
prikk("old", M, "maint-keys", "commit", "--from-worktree", "-m", "second"); prikk("old", M, "maint-keys", "seal", "--allow-no-audit")
archive = W / "maint.archive"
prikk("old", M, "maint-keys", "archive", "export", str(archive))

for name in ("history", "proposed"):
    st, stage = api("POST", "/api/v1/repos/import", framed(b"PLANETER-IMPORT-1\n", {"owner": "alice", "name": name, "visibility": "private"},
                    archive.read_bytes()), "application/octet-stream")
    assert st in (200, 201), (st, stage)
    adopt = [{"key_id": k["key_id"], "fingerprint": k["fingerprint"]} for k in stage["keys"]]
    stage_id = stage["stage_id"]
    st, done = api("POST", f"/api/v1/repos/import/{stage_id}/confirm", json.dumps({"adopt": adopt}).encode(), "application/json")
    out(f"created alice/{name} from the maintainer's archive: stage, confirm {st}")
    assert st in (200, 201), (st, done)

st, _, have = http("GET", "/api/v1/repos/alice/proposed/transport/have?ref=heads/main", headers=bearer())
(W / "have.bin").write_bytes(have)
(M / "proposed.txt").write_text("proposed\n")
prikk("old", M, "maint-keys", "commit", "--from-worktree", "-m", "third"); prikk("old", M, "maint-keys", "seal", "--allow-no-audit")
artifact = W / "third.artifact"
prikk("old", M, "maint-keys", "sync", "build", "heads/main", "--have", str(W / "have.bin"), "--output", str(artifact))
st, hist = api("GET", "/api/v1/repos/alice/proposed/history")
tip = hist["entries"][0]["block_id"]
st, sent = api("POST", "/api/v1/repos/alice/proposed/transport/propose",
               framed(b"PLANETER-PROPOSE-1\n", {"base": tip, "target_ref": "heads/main", "title": "kept over the upgrade", "client": "upgrade"},
                      artifact.read_bytes()), "application/octet-stream")
out("proposal on alice/proposed:", st, json.dumps(sent)[:200])
assert st in (200, 201), (st, sent)

def proposals_of(name):
    st, p = api("GET", f"/api/v1/repos/alice/{name}/proposals")
    pid = find(p, "id") or find(p, "change_id")
    st2, _, blob = http("GET", f"/api/v1/repos/alice/{name}/proposals/{pid}/revisions/1/artifact", headers=bearer())
    st3, ch = api("GET", f"/api/v1/repos/alice/{name}/proposals/{pid}/revisions/1/changes")
    return pid, f"list {st}; {json.dumps(p)[:260]}; artifact {st2} sha256 {hashlib.sha256(blob).hexdigest()[:16]}; changes {st3}"

PID, before = proposals_of("proposed")
out("  the proposal:", before)
read_repo("history"); read_repo("proposed")
formats("old", "data", "older planeter")
st, _, _ = http("GET", "/alice/history", headers={"Cookie": OLD_COOKIE})
st2, _, _ = http("GET", "/alice/history")
out(f"  a private repository's page: with the signed-in cookie {st}, with none {st2}")
stop()

# ------------------------------------------------------------------ the candidate, on a copy
shutil.copytree(W / "data", W / "upgraded", symlinks=True)
for lock in (W / "upgraded").glob("*.lock"):
    out("a lock file left in the copy:", lock.name)

def database(data):
    db = sqlite3.connect(f"file:{W / data / 'state.db'}?mode=ro", uri=True)
    tables = {}
    for (name,) in db.execute("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'"):
        cols = [c[1] for c in db.execute(f"PRAGMA table_info({name})")]
        tables[name] = (cols, [dict(zip(cols, row)) for row in db.execute(f"SELECT * FROM {name}")])
    return tables

def repo_files(data):
    return {str(p.relative_to(W / data / "repos")): hashlib.sha256(p.read_bytes()).hexdigest() for p in (W / data / "repos").rglob("*") if p.is_file()}

def sizes(data):
    return {p.name: p.stat().st_size for p in (W / data).glob("state.db*")}

def disk(data):
    return sum(p.stat().st_size for p in (W / data).rglob("*") if p.is_file())

old_db, old_files = database("data"), repo_files("data")
out("database files before:", sizes("upgraded"), "; data directory bytes:", disk("upgraded"))
out("==== the candidate, with", prikk("new", W, "maint-keys", "--version"))
out(subprocess.run([str(NEW), "--version"], capture_output=True, text=True).stdout.strip().replace("\n", "; "))
out("what the first start says:\n" + start("new", "upgraded").strip())
stop()
out("database files after the first start:", sizes("upgraded"), "; data directory bytes:", disk("upgraded"))
new_db, new_files = database("upgraded"), repo_files("upgraded")
out("tables gone:", sorted(set(old_db) - set(new_db)) or "none")
out("tables new:", sorted(set(new_db) - set(old_db)) or "none")
for name in sorted(set(old_db) & set(new_db)):
    cols, rows = old_db[name]
    ncols, nrows = new_db[name]
    key = lambda r: json.dumps(r, sort_keys=True, default=repr)
    same = sorted(map(key, rows)) == sorted(map(key, [{c: r.get(c) for c in cols} for r in nrows]))
    extra = [c for c in ncols if c not in cols]
    out(f"  {name}: {len(rows)} rows before, {len(nrows)} after; the old columns {'identical' if same else 'DIFFER'}" + (f"; new columns {extra}" if extra else ""))
gone = sorted(set(old_files) - set(new_files)); added = sorted(set(new_files) - set(old_files))
changed = sorted(k for k in set(old_files) & set(new_files) if old_files[k] != new_files[k])
out(f"repository files after the first start: removed {gone or 'none'}, added {added or 'none'}, changed {changed or 'none'}")

out("a second start says:\n" + start("new", "upgraded").strip())
st, _, _ = http("GET", "/alice/history", headers={"Cookie": OLD_COOKIE})
st2, h2, _ = http("GET", "/account/tokens", headers={"Cookie": OLD_COOKIE})
out(f"the old cookie: private repository page {st}; /account/tokens {st2} {h2.get('location') or ''}")
st, cookie = sign_in("alice", PASSWORD["alice"])
st2, _, _ = http("GET", "/alice/history", headers={"Cookie": cookie})
st3, _, _ = http("GET", "/account/tokens", headers={"Cookie": cookie})
out(f"sign-in with the old password: {st}; then the private page {st2}, /account/tokens {st3}")
st, _ = sign_in("bob", PASSWORD["bob"])
out(f"bob signs in with the old password: {st}")
st, me = api("GET", "/api/v1/repos/alice/history/history")
st0, _, _ = http("GET", "/api/v1/repos/alice/history/history")
out(f"the token made by the older planeter: history of the private repository alice/history {st}; the same with no token {st0}")
read_repo("history"); read_repo("proposed")
formats("new", "upgraded", "after the upgrade")
pid, after = proposals_of("proposed")
out("  the proposal:", after)
out("  the proposal reads the same as before the upgrade:", before == after, "(same id:", pid == PID, ")")

if ARGS.client:
    out("==== a delivery into alice/history, by planeter-client with the candidate's prikk")
    term = subprocess.Popen([str(ARGS.tls_terminator), str(TLS_PORT), str(PORT), str(TLS / "good.pem"), str(TLS / "good.key")],
                            stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    assert "listening" in term.stderr.readline()
    e = dict(PATH=PATHS["new"], HOME=str(W / "maint-keys"), XDG_CONFIG_HOME=str(W / "maint-keys"), PLANETER_TOKEN=TOKEN,
             PLANETER_CLIENT_STATE_DIR=str(W / "client-state"), LANG="C")
    r = subprocess.run([str(ARGS.client), "deliver", f"https://127.0.0.1:{TLS_PORT}/alice/history", "--yes", "--cacert",
                        str(TLS / "ca.pem")], cwd=M, env=e, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=600)
    out(f"planeter-client deliver --yes: exit {r.returncode}\n{r.stdout}{r.stderr}".rstrip())
    term.terminate(); term.wait(10)
    read_repo("history")
    formats("new", "upgraded", "after the delivery")
    pid, last = proposals_of("proposed")
    out("  alice/proposed's proposal after it:", last == after)

else:
    out("==== no delivery (no --client)")

st, made = api("POST", "/api/v1/repos", json.dumps({"owner": "alice", "name": "fresh", "visibility": "private"}).encode(), "application/json")
out("a new repository:", st)
formats("new", "upgraded", "now")
st, ver = api("GET", "/api/v1/repos/alice/fresh/verify")
out("  alice/fresh verify:", st, ver.get("ok") if isinstance(ver, dict) else ver)
stop()

# ------------------------------------------------------------------ going back: 0.11.0 and prikk 0.60.0 on a copy of what the candidate touched
if not ARGS.no_going_back:
    out("==== going back: the older planeter, with its prikk, on a second copy of the data the candidate has touched")
    shutil.copytree(W / "upgraded", W / "back", symlinks=True)
    try:
        said = start("old", "back")
        out("the old binary's start says:\n" + said.strip())
        st, cookie = sign_in("alice", PASSWORD["alice"])
        out(f"sign-in of alice with her password: {st}")
        for name in ("history", "proposed", "fresh"):
            read_repo(name)
        formats("old", "back", "going back")
        stop()
    except SystemExit as e:
        out("the old binary did not start on it:", str(e)[:1500])
