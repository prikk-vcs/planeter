#!/usr/bin/env python3
"""The equality look: does this build answer exactly as the released one did? One installation is seeded by the OLDER planeter (with its
prikk), copied twice, and the older binary is started on one copy and the NEWER on the other. One fixed script of requests (pages and `/api`
reads of everything seeded, as a signed-in person, by token and as nobody; a fixed list of writes; the operator commands) is replayed against
both, request by request, and every status, header and body is compared **byte for byte**. Then, with both servers stopped, every table's
rows and `sqlite_master` of the two copies are compared. It prints every difference and exits 1 if there is one, prints `equal` and exits 0
otherwise (exit 2: the look itself could not be carried out).

    equality_look.py SCRATCH --old PLANETER --old-prikk DIR --new PLANETER --new-prikk DIR --client PLANETER-CLIENT --tls-terminator EXAMPLE
                     [--plant body|row]

**What differs by nature is named, never guessed.** `NORMALIZATIONS` below is the one table of what is replaced before comparing, each with
its reason; it is printed at the start of every run. A rule names a place (a header, a JSON key, a form field, a column) or one exact value
that was made at random for one side and is known to the look (an id a reply gave, a port): never a pattern over bodies. **A field not in the
table that differs is a difference.** A run that crosses a minute (pages print the time to the minute) is not a verdict: it exits 2.

`--plant body` alters one word in one body of the NEWER side's replies; `--plant row` alters one cell of one row of its database: each must
be reported, and nothing else (the proof that the look sees what it is for). `--self-test` runs the tests of its own parsing and exits.

The binaries are named by the caller (`tools/upgrade-look/fetch.py` fetches a release and checks it against its `.sha256`); nothing is
downloaded here and nothing is added to any trust store. The seed's delivery uses `planeter-client` and `tls_terminator` as `upgrade-look`
does. Passwords, tokens and cookies are never printed. Standard library only. The SCRATCH directory is new and deleted by the caller."""
import argparse, hashlib, http.client, json, os, pathlib, re, secrets, shutil, socket, sqlite3, subprocess, sys, time, urllib.parse

ROOT = pathlib.Path(__file__).resolve().parents[2]
TLS = ROOT / "crates/planeter-client/tests/fixtures/tls"

# ---------------------------------------------------------------------------------------------------------------- what is normalized
# (kind, place, reason). The only table; printed in every run. Nothing outside it is replaced.
NORMALIZATIONS = [
    ("header", "date", "the clock: the two servers answer a few milliseconds apart"),
    ("header", "connection", "hop-by-hop: the HTTP server adds `connection: close` when it closes after a request whose body it did not read; "
                              "that depends on timing, and says nothing about the answer"),
    ("header", "content-length", "derived from the body, which is compared (a port or an id of another length would change it)"),
    ("header", "set-cookie: the value", "a session handle, a CSRF value: random for each side (the name and every attribute are compared)"),
    ("form field", "input name=csrf (value)", "a CSRF token: random for each page of each side"),
    ("form field", "input id=made-token (value)", "the secret of a token just made: random; kept by the look as a captured value"),
    ("port", ":PORT", "each side listens on a port of its own (the exact text `:PORT` of that side)"),
    ("form action", "/account/sessions/HANDLE/end (the handle)", "the handle of a sign-in: random for each sign-in of each side"),
    ("path", "the side's data directory", "the two copies live in directories of their own (shown as `<data>` where a column holds a path)"),
    ("captured", "an id a reply gave, or the one the database gave a repository made while looking", "a comment, proposal, revision, token, stage or delivery id made at random on one side: the exact value, replaced "
                                      "by its name wherever that side shows it (bodies, operator output, database cells)"),
    ("json key", "opened_at updated_at created_at landed_at closed_at expires_at last_used_at started_at decided_at hidden_at at "
                 "ends_at last_seen_at", "clocks: a thing made while the look runs is made at slightly different seconds on each side"),
    ("column", "every column named below in CLOCK_COLUMNS", "the same clocks, as stored"),
    ("column", "RANDOM_COLUMNS", "salted hashes and random handles stored for a thing made while the look runs"),
]
CLOCK_JSON_KEYS = ("opened_at", "updated_at", "created_at", "landed_at", "closed_at", "expires_at", "last_used_at", "started_at",
                   "decided_at", "hidden_at", "at", "ends_at", "last_seen_at")
CLOCK_COLUMNS = {"created_at", "updated_at", "expires_at", "last_used_at", "opened_at", "closed_at", "landed_at", "decided_at", "hidden_at",
                 "at", "started_at", "disabled_at", "completed_at", "finished_at", "superseded_at", "password_changed_at", "since_unix",
                 "recorded_at", "ended_at"}
# A column that looks like a clock and is not in CLOCK_COLUMNS stops the look (the table must be complete, not lucky).
LOOKS_LIKE_A_CLOCK = ("_at", "_since", "_secs", "_unix")
RANDOM_COLUMNS = {("accounts", "password_hash"), ("login_sessions", "id_hash"), ("login_sessions", "handle"), ("tokens", "id"),
                  ("tokens", "hash"), ("intents", "intent_id")}


def clock_json(text):
    """Replace the value of each named clock key by `<clock>` (the key is matched whole, as JSON writes it; the bytes round it stay)."""
    for key in CLOCK_JSON_KEYS:
        text = re.sub(r'("%s"\s*:\s*)(-?\d+(\.\d+)?|null)' % re.escape(key), r"\1<clock>", text)
    return text


def session_handle(text):
    return re.sub(r'(/account/sessions/)[^/"]+(/end")', r"\1<handle>\2", text)


def csrf_field(text):
    return re.sub(r'(<input[^>]*name="csrf"[^>]*value=")[^"]*(")', r"\1<csrf>\2", text)


def cookie_value(line):
    """`name=VALUE; attrs` -> `name=<value>; attrs`."""
    name, _, rest = line.partition("=")
    _, sep, attrs = rest.partition(";")
    return f"{name}=<value>{sep}{attrs}"


def arguments(argv):
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("scratch")
    for name in ("old", "old-prikk", "new", "new-prikk", "client", "tls-terminator"):
        p.add_argument(f"--{name}", required=True)
    p.add_argument("--plant", choices=("body", "row"))
    a = p.parse_args(argv)
    for name in ("old", "old_prikk", "new", "new_prikk", "client", "tls_terminator"):
        if not pathlib.Path(getattr(a, name)).exists():
            p.error(f"--{name.replace('_', '-')}: {getattr(a, name)} does not exist")
        setattr(a, name, str(pathlib.Path(getattr(a, name)).resolve()))
    return a


if "--self-test" in sys.argv:
    import unittest

    class Normalizing(unittest.TestCase):
        def test_a_clock_key_is_replaced_whole_and_a_longer_key_is_not(self):
            self.assertEqual(clock_json('{"opened_at": 1797068171, "reopened_at": 5, "at":7}'), '{"opened_at": <clock>, "reopened_at": 5, "at":<clock>}')

        def test_other_numbers_stay(self):
            self.assertEqual(clock_json('{"revision_count": 2, "patch_count": 1}'), '{"revision_count": 2, "patch_count": 1}')

        def test_only_the_handle_of_a_sign_in_changes(self):
            self.assertEqual(session_handle('action="/account/sessions/Ab-_9/end"'), 'action="/account/sessions/<handle>/end"')
            self.assertEqual(session_handle('action="/account/sessions/end-others"'), 'action="/account/sessions/end-others"')

        def test_only_the_csrf_input_changes(self):
            html = '<input type="hidden" name="csrf" value="abc"><input name="username" value="abc">'
            self.assertEqual(csrf_field(html), '<input type="hidden" name="csrf" value="<csrf>"><input name="username" value="abc">')

        def test_a_cookie_keeps_its_name_and_attributes(self):
            self.assertEqual(cookie_value("planeter_session=XYZ; Path=/; HttpOnly"), "planeter_session=<value>; Path=/; HttpOnly")
            self.assertEqual(cookie_value("a=b"), "a=<value>")

        def test_the_arguments_need_every_file(self):
            with self.assertRaises(SystemExit):
                arguments(["x"])

        def test_a_missing_file_is_named(self):
            with self.assertRaises(SystemExit):
                arguments(["x", "--old", "/nonexistent", "--old-prikk", "/", "--new", "/", "--new-prikk", "/", "--client", "/", "--tls-terminator", "/"])

    sys.argv = [sys.argv[0]]
    unittest.main(verbosity=1)

ARGS = arguments(sys.argv[1:])
W = pathlib.Path(ARGS.scratch).resolve()
for d in ("seed/repos", "seed/artifacts", "seed/spool", "maint", "maint-keys", "server-home", "client-state"):
    (W / d).mkdir(parents=True)


def free_port():
    s = socket.socket(); s.bind(("127.0.0.1", 0)); p = s.getsockname()[1]; s.close(); return p


SECRETS = {}


def clean(text):
    for secret, name in SECRETS.items():
        text = text.replace(secret, f"<{name}>")
    return text.replace(str(W), "<run>")


def out(*a):
    print(clean(" ".join(str(x) for x in a)), flush=True)


def stop_look(why):
    out("the look could not be carried out:", why)
    sys.exit(2)


# ---------------------------------------------------------------------------------------------------------------- one server
class Side:
    def __init__(self, label, binary, prikk_dir, data):
        self.label, self.binary, self.prikk_dir, self.data = label, binary, prikk_dir, W / data
        self.port = free_port()
        self.captured = {}  # name -> the value this side was given at random
        self.process = None
        self.jars = {}

    def env(self):
        d = self.data
        return dict(PATH=f"{self.prikk_dir}:{os.environ['PATH']}", HOME=str(W / "server-home"), PLANETER_ADDR=f"127.0.0.1:{self.port}",
                    PLANETER_REPOS_ROOT=str(d / "repos"), PLANETER_DB=str(d / "state.db"), PLANETER_CONTENT_ORIGIN="https://raw.invalid",
                    PLANETER_ARTIFACT_DIR=str(d / "artifacts"), PLANETER_SPOOL_DIR=str(d / "spool"), PLANETER_SPOOL_BUDGET_MB="64")

    def start(self):
        log = W / f"server-{self.label}.log"
        self.process = subprocess.Popen([self.binary], env=self.env(), cwd=W, stdout=open(log, "a"), stderr=subprocess.STDOUT)
        for _ in range(600):
            if self.process.poll() is not None:
                break
            try:
                socket.create_connection(("127.0.0.1", self.port), 0.2).close()
                time.sleep(0.5)
                return
            except OSError:
                time.sleep(0.1)
        stop_look(f"the {self.label} server did not start: {log.read_text()[-600:]}")

    def stop(self):
        self.process.terminate()
        try:
            self.process.wait(60)
        except subprocess.TimeoutExpired:
            self.process.kill()
            stop_look(f"the {self.label} server did not stop")

    def request(self, method, path, body=None, headers=None, jar=None):
        h = {"Accept-Language": "en"}
        h.update(headers or {})
        if jar is not None and self.jars.get(jar):
            h["Cookie"] = "; ".join(f"{k}={v}" for k, v in self.jars[jar].items())
        conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=300)
        conn.request(method, path, body=body, headers=h)
        r = conn.getresponse()
        data = r.read()
        heads = [(k.lower(), v) for k, v in r.getheaders()]
        conn.close()
        if jar is not None:
            for k, v in heads:
                if k == "set-cookie":
                    name, _, rest = v.partition("=")
                    value = rest.partition(";")[0]
                    if value:
                        self.jars.setdefault(jar, {})[name] = value
                        SECRETS.setdefault(value, "cookie")
                    else:
                        self.jars.get(jar, {}).pop(name, None)
        return r.status, heads, data

    def operator(self, *args, password=None):
        cmd = [self.binary, "operator", *args]
        kw = {}
        if password is not None:
            r_fd, w_fd = os.pipe()
            os.write(w_fd, (password + "\n").encode()); os.close(w_fd)
            cmd += ["--password-fd", str(r_fd)]
            kw["pass_fds"] = (r_fd,)
        r = subprocess.run(cmd, env=self.env(), cwd=W, capture_output=True, text=True, **kw)
        if password is not None:
            os.close(r_fd)
        return r.returncode, r.stdout, r.stderr


def prikk(prikk_dir, cwd, *args):
    e = dict(PATH=f"{prikk_dir}:{os.environ['PATH']}", HOME=str(W / "maint-keys"), XDG_CONFIG_HOME=str(W / "maint-keys"))
    r = subprocess.run(["prikk", *args], cwd=cwd, env=e, capture_output=True, text=True)
    if r.returncode:
        stop_look(f"prikk {args}: {r.stdout}{r.stderr}")
    return r.stdout.strip()


def framed(magic, meta, payload):
    m = json.dumps(meta).encode()
    return magic + len(m).to_bytes(8, "big") + m + payload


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


def form_fields(html):
    return html.decode("utf-8", "replace")


def csrf_of(html):
    m = re.search(r'name="csrf"[^>]*value="([^"]+)"|value="([^"]+)"[^>]*name="csrf"', form_fields(html))
    return (m.group(1) or m.group(2)) if m else None


# ---------------------------------------------------------------------------------------------------------------- the seed (older planeter)
PRIKK_OLD, PRIKK_NEW = ARGS.old_prikk, ARGS.new_prikk
seed = Side("seed", ARGS.old, PRIKK_OLD, "seed")
PASSWORD = {u: secrets.token_urlsafe(18) for u in ("alice", "bob", "carol")}
for u, p in PASSWORD.items():
    SECRETS[p] = f"password of {u}"
TOKEN = {}


def api(side, method, path, token, body=None, ctype=None, extra=None):
    h = {"Authorization": f"Bearer {token}"} if token else {}
    if ctype:
        h["Content-Type"] = ctype
    h.update(extra or {})
    st, heads, data = side.request(method, path, body, h)
    try:
        return st, json.loads(data)
    except ValueError:
        return st, data


def ok(what, got, wanted=(200, 201)):
    if got[0] not in wanted:
        stop_look(f"the seed: {what}: {got[0]} {str(got[1])[:300]}")
    return got[1]


def form_post(side, jar, get_path, post_path, fields, status_ok=(200, 302, 303)):
    """GET the page (its CSRF field and cookie), POST the form. Returns both responses."""
    got = side.request("GET", get_path, jar=jar)
    csrf = csrf_of(got[2])
    if csrf is None:
        stop_look(f"no CSRF field on {get_path} ({got[0]})")
    body = urllib.parse.urlencode({"csrf": csrf, **fields}).encode()
    sent = side.request("POST", post_path, body, {"Content-Type": "application/x-www-form-urlencoded"}, jar=jar)
    return got, sent


def sign_in(side, jar, user, password):
    return form_post(side, jar, "/login", "/login", {"username": user, "password": password})


out("==== seeding, with the older planeter")
out(subprocess.run([ARGS.old, "--version"], capture_output=True, text=True).stdout.strip().replace("\n", "; "))
seed.start()
for u in ("alice", "bob", "carol"):
    rc, so, se = seed.operator("account", "create", u, "--name", u.title(), password=PASSWORD[u])
    assert rc == 0, (so, se)
for u in ("alice", "bob"):
    rc, so, se = seed.operator("token", "create", u, "--name", "equality", "--scope", "full", "--expires-days", "2")
    assert rc == 0, (so, se)
    TOKEN[u] = so.strip().splitlines()[-1]
    SECRETS[TOKEN[u]] = f"token of {u}"
sign_in(seed, "alice-seed", "alice", PASSWORD["alice"])
SEED_COOKIE = dict(seed.jars["alice-seed"])

M = W / "maint"
prikk(PRIKK_OLD, M, "setup")
(M / "README.md").write_text("# equality\n"); (M / "one.txt").write_text("one\n")
prikk(PRIKK_OLD, M, "commit", "--from-worktree", "-m", "first"); prikk(PRIKK_OLD, M, "seal", "--allow-no-audit")
(M / "two.txt").write_text("two\n")
prikk(PRIKK_OLD, M, "commit", "--from-worktree", "-m", "second"); prikk(PRIKK_OLD, M, "seal", "--allow-no-audit")
archive = W / "maint.archive"
prikk(PRIKK_OLD, M, "archive", "export", str(archive))
for name, visibility in (("history", "private"), ("proposed", "private"), ("open", "public")):
    stage = ok(f"stage {name}", api(seed, "POST", "/api/v1/repos/import", TOKEN["alice"],
                                    framed(b"PLANETER-IMPORT-1\n", {"owner": "alice", "name": name, "visibility": visibility}, archive.read_bytes()),
                                    "application/octet-stream"))
    adopt = [{"key_id": k["key_id"], "fingerprint": k["fingerprint"]} for k in stage["keys"]]
    ok(f"confirm {name}", api(seed, "POST", f"/api/v1/repos/import/{stage['stage_id']}/confirm", TOKEN["alice"], json.dumps({"adopt": adopt}).encode(), "application/json"))
st, _, have = seed.request("GET", "/api/v1/repos/alice/proposed/transport/have?ref=heads/main", headers={"Authorization": f"Bearer {TOKEN['alice']}"})
(W / "have.bin").write_bytes(have)
(M / "proposed.txt").write_text("proposed\n")
prikk(PRIKK_OLD, M, "commit", "--from-worktree", "-m", "third"); prikk(PRIKK_OLD, M, "seal", "--allow-no-audit")
A1 = W / "third.artifact"
prikk(PRIKK_OLD, M, "sync", "build", "heads/main", "--have", str(W / "have.bin"), "--output", str(A1))
(M / "more.txt").write_text("more\n")
prikk(PRIKK_OLD, M, "commit", "--from-worktree", "-m", "fourth"); prikk(PRIKK_OLD, M, "seal", "--allow-no-audit")
A2 = W / "fourth.artifact"
prikk(PRIKK_OLD, M, "sync", "build", "heads/main", "--have", str(W / "have.bin"), "--output", str(A2))
TIP = ok("history", api(seed, "GET", "/api/v1/repos/alice/proposed/history", TOKEN["alice"]))["entries"][0]["block_id"]


def propose(side, repo, token, artifact, title, change=None):
    meta = {"base": TIP, "target_ref": "heads/main", "title": title, "client": "equality-look"}
    if change:
        meta = {"base": TIP, "proposal": change, "client": "equality-look"}  # a revision names the proposal and no title or target
    return api(side, "POST", f"/api/v1/repos/alice/{repo}/transport/propose", token, framed(b"PLANETER-PROPOSE-1\n", meta, artifact.read_bytes()),
               "application/octet-stream")


SEEDED = {}
for repo, title in (("proposed", "kept"), ("history", "to review"), ("open", "to close")):
    r = ok(f"propose {repo}", propose(seed, repo, TOKEN["alice"], A1, title))
    SEEDED[repo] = r["proposal_id"]
ok("a revision pushed", propose(seed, "proposed", TOKEN["alice"], A2, "kept", change=SEEDED["proposed"]))
rc, so, se = seed.operator("account", "grant", "alice/history", "bob", "--role", "write")
assert rc == 0, (so, se)
base = f"/api/v1/repos/alice/history/proposals/{SEEDED['history']}"
c1 = ok("comment 1", api(seed, "POST", f"{base}/comments", TOKEN["bob"], json.dumps({"body": "a comment anyone may read"}).encode(), "application/json"))
c2 = ok("comment 2", api(seed, "POST", f"{base}/comments", TOKEN["bob"], json.dumps({"body": "a comment that is hidden"}).encode(), "application/json"))
hidden_id = find(c2, "id") or find(c2, "comment_id")
ok("hide", api(seed, "POST", f"{base}/comments/{hidden_id}/hide", TOKEN["alice"], json.dumps({"reason": "off topic"}).encode(), "application/json"))
ok("decision", api(seed, "POST", f"{base}/decisions", TOKEN["bob"], json.dumps({"decision": "approve", "revision": 1}).encode(), "application/json"))
ok("a changed decision", api(seed, "POST", f"{base}/decisions", TOKEN["bob"], json.dumps({"decision": "request-changes", "note": "on second thought", "revision": 1}).encode(), "application/json"))
ok("close", api(seed, "POST", f"/api/v1/repos/alice/open/proposals/{SEEDED['open']}/close", TOKEN["alice"], json.dumps({"reason": "not needed"}).encode(), "application/json"))
rc, so, se = seed.operator("account", "grant", "alice/proposed", "carol", "--role", "read")
assert rc == 0, (so, se)
(M / "fifth.txt").write_text("fifth\n")
prikk(PRIKK_OLD, M, "commit", "--from-worktree", "-m", "fifth"); prikk(PRIKK_OLD, M, "seal", "--allow-no-audit")
tls_port = free_port()
term = subprocess.Popen([ARGS.tls_terminator, str(tls_port), str(seed.port), str(TLS / "good.pem"), str(TLS / "good.key")],
                        stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
assert "listening" in term.stderr.readline()
e = dict(PATH=f"{PRIKK_OLD}:{os.environ['PATH']}", HOME=str(W / "maint-keys"), XDG_CONFIG_HOME=str(W / "maint-keys"), PLANETER_TOKEN=TOKEN["alice"],
         PLANETER_CLIENT_STATE_DIR=str(W / "client-state"), LANG="C")
r = subprocess.run([ARGS.client, "deliver", f"https://127.0.0.1:{tls_port}/alice/open", "--yes", "--cacert", str(TLS / "ca.pem")], cwd=M, env=e,
                   stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=600)
term.terminate(); term.wait(10)
if r.returncode:
    stop_look(f"the seed's delivery: {r.stdout}{r.stderr}")
seed.stop()
out("seeded: 3 accounts, 2 tokens, a session, 3 repositories (one public), 3 proposals (one with a pushed revision, one with a visible and a hidden comment and a changed decision, one closed), 2 grants, a delivery, key events")

# ---------------------------------------------------------------------------------------------------------------- two copies
shutil.copytree(W / "seed", W / "A", symlinks=True)
shutil.copytree(W / "seed", W / "B", symlinks=True)
OLD = Side("old", ARGS.old, PRIKK_OLD, "A")
NEW = Side("new", ARGS.new, PRIKK_NEW, "B")
SIDES = (OLD, NEW)
for s in SIDES:
    s.jars["seed"] = dict(SEED_COOKIE)
out("==== the replay: the older", subprocess.run([ARGS.old, "--version"], capture_output=True, text=True).stdout.splitlines()[0], "| the newer",
    subprocess.run([ARGS.new, "--version"], capture_output=True, text=True).stdout.strip().replace("\n", "; "))
out("what is normalized (everything else is compared as it is):")
for kind, place, reason in NORMALIZATIONS:
    out(f"  {kind:11} {place}: {reason}")

# ---------------------------------------------------------------------------------------------------------------- comparing
DIFFS, COUNT, PLANTED = [], [0], [False]


def normalize(side, text):
    text = text.replace(f":{side.port}", ":<port>").replace(str(side.data), "<data>")
    for name, value in side.captured.items():
        text = text.replace(value, f"<{name}>")
    return text


def shown(side, status, heads, data):
    lines = [str(status)]
    for k, v in sorted(heads):
        if k in ("date", "connection", "content-length"):
            continue
        if k == "set-cookie":
            v = cookie_value(v)
        lines.append(f"{k}: {normalize(side, v)}")
    try:
        body = data.decode("utf-8")
        body = normalize(side, csrf_field(session_handle(clock_json(body))))
    except UnicodeDecodeError:
        body = f"<binary, {len(data)} bytes, sha256 {hashlib.sha256(data).hexdigest()}>"
    return "\n".join(lines) + "\n\n" + body


def compare(label, old, new):
    COUNT[0] += 1
    a, b = shown(OLD, *old), shown(NEW, *new)
    if ARGS.plant == "body" and not PLANTED[0] and label.endswith("api alice token GET /api/v1/repos/alice/proposed/proposals") and '"open"' in b:
        b = b.replace('"open"', '"opeN"', 1)
        PLANTED[0] = True
    if a != b:
        DIFFS.append((label, a, b))


def both(label, call):
    """Run `call(side)` against each side; it returns one response or a list of them. Each is compared."""
    got = [call(s) for s in SIDES]
    first = got[0] if isinstance(got[0], list) else [got[0]]
    second = got[1] if isinstance(got[1], list) else [got[1]]
    for i, (a, b) in enumerate(zip(first, second)):
        compare(label if len(first) == 1 else f"{label} [{i}]", a, b)


def capture(side, name, value):
    if value:
        side.captured[name] = value
        SECRETS.setdefault(value, name)


minute = int(time.time() // 60)
wait = 60 - (time.time() % 60)
if wait < 40:  # begin early in a minute, so that the whole replay stays inside it
    time.sleep(wait + 1)
minute = int(time.time() // 60)
for s in SIDES:
    s.start()

BEARER = lambda token: {"Authorization": f"Bearer {token}"}
REPOS = ("history", "proposed", "open")
JAR = ["seed"]  # alice's signed-in jar: the seeded session first, a fresh sign-in after the writes
who = {"alice token": lambda s: (BEARER(TOKEN["alice"]), None), "bob token": lambda s: (BEARER(TOKEN["bob"]), None),
       "nobody": lambda s: ({}, None), "alice cookie": lambda s: ({}, JAR[0])}


def reads(tag):
    for repo in REPOS:
        pid = SEEDED[repo]
        api_paths = [f"/api/v1/repos/alice/{repo}/{p}" for p in ("history", "tree", "refs", "verify", "file?path=README.md", "raw?path=one.txt",
                                                                 "proposals", f"proposals/{pid}", f"proposals/{pid}/revisions/1/changes")]
        api_paths.append(f"/api/v1/repos/alice/{repo}/recovery")
        for who_name, make in who.items():
            for path in api_paths:
                both(f"{tag} api {who_name} GET {path}",
                     lambda s, make=make, path=path: s.request("GET", path, headers=make(s)[0], jar=make(s)[1]))
        pages = [f"/alice/{repo}", f"/alice/{repo}/tree/", f"/alice/{repo}/blob/README.md", f"/alice/{repo}/history", f"/alice/{repo}/refs",
                 f"/alice/{repo}/verify", f"/alice/{repo}/proposals", f"/alice/{repo}/proposals/{pid}",
                 f"/alice/{repo}/proposals/{pid}/revisions/1/changes"]
        for who_name in ("alice cookie", "nobody"):
            make = who[who_name]
            for path in pages:
                both(f"{tag} page {who_name} GET {path}", lambda s, make=make, path=path: s.request("GET", path, headers=make(s)[0], jar=make(s)[1]))
    for path in ("/api/v1/openapi.json",):
        both(f"{tag} api nobody GET {path}", lambda s, path=path: s.request("GET", path))
    for path in ("/", "/login", "/new", "/account", "/account/tokens", "/account/password", "/account/sessions", "/account/log", "/nobody/none"):
        for who_name in ("alice cookie", "nobody"):
            make = who[who_name]
            both(f"{tag} page {who_name} GET {path}", lambda s, make=make, path=path: s.request("GET", path, headers=make(s)[0], jar=make(s)[1]))


def operator_reads(tag):
    for args in (("account", "list"), ("account", "show", "alice"), ("account", "show", "bob"), ("token", "list", "alice")):
        got = [s.operator(*args) for s in SIDES]
        compare(f"{tag} operator {' '.join(args)}", (got[0][0], [], f"{got[0][1]}\n--stderr--\n{got[0][2]}".encode()),
                (got[1][0], [], f"{got[1][1]}\n--stderr--\n{got[1][2]}".encode()))


out("==== replaying")
operator_reads("before")
reads("before")

# sign-ins (two for alice: the one that stays and the one that is ended), a refusal
for who_name, jar in (("alice", "a1"), ("alice", "a2")):
    both(f"sign in {who_name} ({jar})", lambda s, jar=jar: list(sign_in(s, jar, "alice", PASSWORD["alice"])))
both("sign in with a wrong password", lambda s: list(sign_in(s, "wrong", "alice", "not the password at all")))

# writes
both("create a repository", lambda s: s.request("POST", "/api/v1/repos", json.dumps({"owner": "alice", "name": "fresh", "visibility": "private"}).encode(),
                                               {**BEARER(TOKEN["alice"]), "Content-Type": "application/json"}))
made = {}


def w_propose(s):
    first = s.request("POST", "/api/v1/repos/alice/open/transport/propose",
                      framed(b"PLANETER-PROPOSE-1\n", {"base": TIP, "target_ref": "heads/main", "title": "pushed while looking", "client": "equality-look"},
                             A1.read_bytes()), {**BEARER(TOKEN["alice"]), "Content-Type": "application/octet-stream"})
    try:
        made[s.label] = json.loads(first[2])
    except ValueError:
        made[s.label] = None
    second = s.request("POST", "/api/v1/repos/alice/open/transport/propose",
                       framed(b"PLANETER-PROPOSE-1\n", {"base": TIP, "target_ref": "heads/main", "title": "pushed again", "client": "equality-look"},
                              A2.read_bytes()), {**BEARER(TOKEN["alice"]), "Content-Type": "application/octet-stream"})
    return [first, second]


both("push a proposal (and again with another artifact)", w_propose)
for s in SIDES:
    r = made[s.label]
    if isinstance(r, dict):
        capture(s, "new proposal id", r.get("proposal_id"))
        capture(s, "new revision id", (r.get("revision") or {}).get("id"))
NP = {s.label: s.captured.get("new proposal id") for s in SIDES}


def with_ids(call):
    return lambda s: call(s, NP[s.label])


def w_comment(s, pid):
    r = s.request("POST", f"/api/v1/repos/alice/open/proposals/{pid}/comments", json.dumps({"body": "a comment made while looking"}).encode(),
                  {**BEARER(TOKEN["bob"] if False else TOKEN["alice"]), "Content-Type": "application/json"})
    try:
        capture(s, "new comment id", find(json.loads(r[2]), "id") or find(json.loads(r[2]), "comment_id"))
    except ValueError:
        pass
    return r


if all(NP.values()):
    both("comment on the new proposal", with_ids(w_comment))
    both("hide it", with_ids(lambda s, pid: s.request("POST", f"/api/v1/repos/alice/open/proposals/{pid}/comments/{s.captured.get('new comment id')}/hide",
                                                      json.dumps({"reason": "looking"}).encode(), {**BEARER(TOKEN["alice"]), "Content-Type": "application/json"})))
    both("unhide it", with_ids(lambda s, pid: s.request("POST", f"/api/v1/repos/alice/open/proposals/{pid}/comments/{s.captured.get('new comment id')}/unhide",
                                                        json.dumps({}).encode(), {**BEARER(TOKEN["alice"]), "Content-Type": "application/json"})))
    both("decide", with_ids(lambda s, pid: s.request("POST", f"/api/v1/repos/alice/open/proposals/{pid}/decisions",
                                                     json.dumps({"decision": "approve"}).encode(), {**BEARER(TOKEN["bob"]), "Content-Type": "application/json"})))
    both("close the new proposal", with_ids(lambda s, pid: s.request("POST", f"/api/v1/repos/alice/open/proposals/{pid}/close",
                                                                     json.dumps({"reason": "done looking"}).encode(), {**BEARER(TOKEN["alice"]), "Content-Type": "application/json"})))
    both("read the new proposal", with_ids(lambda s, pid: s.request("GET", f"/api/v1/repos/alice/open/proposals/{pid}", headers=BEARER(TOKEN["alice"]))))
    both("read the new proposal's page", with_ids(lambda s, pid: s.request("GET", f"/alice/open/proposals/{pid}", jar="a1")))
else:
    DIFFS.append(("the push of a proposal gave no proposal id on one side", repr([made[s.label][1] for s in SIDES][0])[:300], repr([made[s.label][1] for s in SIDES][1])[:300]))

# grants and accounts, by the operator
for args in (("account", "grant", "alice/history", "carol", "--role", "read"), ("account", "revoke", "alice/proposed", "carol")):
    got = [s.operator(*args) for s in SIDES]
    compare(f"operator {' '.join(args)}", (got[0][0], [], f"{got[0][1]}\n--stderr--\n{got[0][2]}".encode()), (got[1][0], [], f"{got[1][1]}\n--stderr--\n{got[1][2]}".encode()))

# a token by the page, and its revoke
def token_ids(s):
    page = s.request("GET", "/account/tokens", jar="a1")
    return set(re.findall(r'/account/tokens/([^/"]+)/revoke', page[2].decode("utf-8", "replace")))


def w_token(s):
    before = token_ids(s)
    got, sent = form_post(s, "a1", "/account/tokens", "/account/tokens", {"name": "page-token", "scope": "full", "days": "2"})
    m = re.search(r'id="made-token"[^>]*value="([^"]+)"|value="([^"]+)"[^>]*id="made-token"', sent[2].decode("utf-8", "replace"))
    if m:
        capture(s, "made token", m.group(1) or m.group(2))
    new = token_ids(s) - before
    capture(s, "new token id", next(iter(new)) if len(new) == 1 else None)
    return [got, sent]


both("make a token on the page", w_token)
both("revoke it", lambda s: list(form_post(s, "a1", "/account/tokens", f"/account/tokens/{s.captured.get('new token id')}/revoke", {})))

# the password: change it (this sign-in stays, the other ends), sign in with the new one, end the others
NEW_PASSWORD = secrets.token_urlsafe(18)
SECRETS[NEW_PASSWORD] = "new password of alice"
both("change the password", lambda s: list(form_post(s, "a1", "/account/password", "/account/password",
                                                     {"current": PASSWORD["alice"], "new": NEW_PASSWORD, "again": NEW_PASSWORD})))
both("the ended sign-in", lambda s: s.request("GET", "/account", jar="a2"))
both("sign in with the new password", lambda s: list(sign_in(s, "a3", "alice", NEW_PASSWORD)))
both("end the other sign-ins", lambda s: list(form_post(s, "a3", "/account/sessions", "/account/sessions/end-others", {})))
both("the sign-in that stays", lambda s: s.request("GET", "/account", jar="a3"))
both("the log", lambda s: s.request("GET", "/account/log", jar="a3"))
both("the sessions page", lambda s: s.request("GET", "/account/sessions", jar="a3"))

# the operator: a password
BOB_NEW = secrets.token_urlsafe(18)
SECRETS[BOB_NEW] = "new password of bob"
got = [s.operator("account", "set-password", "bob", password=BOB_NEW) for s in SIDES]
compare("operator account set-password bob", (got[0][0], [], f"{got[0][1]}\n--stderr--\n{got[0][2]}".encode()), (got[1][0], [], f"{got[1][1]}\n--stderr--\n{got[1][2]}".encode()))
both("sign in as bob with the operator's password", lambda s: list(sign_in(s, "b1", "bob", BOB_NEW)))
both("sign in as bob with the old one", lambda s: list(sign_in(s, "b2", "bob", PASSWORD["bob"])))
operator_reads("after")
JAR[0] = "a3"
reads("after")

if ARGS.plant == "body" and not PLANTED[0]:
    stop_look("--plant body found no reply to alter")
crossed = int(time.time() // 60) != minute
for s in SIDES:
    s.stop()
if crossed:
    stop_look("the replay crossed a minute, and pages print the time to the minute: run it again (this is not a verdict)")

# ---------------------------------------------------------------------------------------------------------------- the databases
def database(side):
    db = sqlite3.connect(f"file:{side.data / 'state.db'}?mode=ro", uri=True)
    master = [tuple(r) for r in db.execute("SELECT type, name, tbl_name, sql FROM sqlite_master ORDER BY type, name")]
    tables = {}
    for (name,) in db.execute("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name"):
        cols = [c[1] for c in db.execute(f'PRAGMA table_info("{name}")')]
        for c in cols:
            if (c.endswith(LOOKS_LIKE_A_CLOCK) or c in ("at", "ts", "time")) and c not in CLOCK_COLUMNS:
                stop_look(f"column {name}.{c} looks like a clock and is not in CLOCK_COLUMNS: say what it is")
        try:
            rows = list(db.execute(f'SELECT * FROM "{name}" ORDER BY rowid'))
        except sqlite3.OperationalError:
            rows = list(db.execute(f'SELECT * FROM "{name}"'))
        tables[name] = (cols, rows)
    db.close()
    return master, tables


def cell(side, table, col, v):
    if (table, col) in RANDOM_COLUMNS:
        return "<random>"
    if col in CLOCK_COLUMNS:
        return "<clock>" if v is not None else None
    if isinstance(v, bytes):
        return f"<blob {hashlib.sha256(v).hexdigest()}>"
    if isinstance(v, str):
        return normalize(side, v)
    return v


out("==== the databases")
(m_old, t_old), (m_new, t_new) = database(OLD), database(NEW)
for side, tables in ((OLD, t_old), (NEW, t_new)):
    fresh = [r[0] for r in tables["repositories"][1] if r[tables["repositories"][0].index("name")] == "fresh"]
    capture(side, "fresh repository id", fresh[0] if len(fresh) == 1 else None)
if ARGS.plant == "row":
    cols, rows = t_new["repositories"]
    i = cols.index("name")
    rows[0] = tuple(v + "X" if j == i else v for j, v in enumerate(rows[0]))
db_diffs = []
if m_old != m_new:
    db_diffs.append(("sqlite_master", "\n".join(map(repr, m_old)), "\n".join(map(repr, m_new))))
for name in sorted(set(t_old) | set(t_new)):
    if name not in t_old or name not in t_new:
        db_diffs.append((f"table {name}", "present" if name in t_old else "absent", "present" if name in t_new else "absent"))
        continue
    (ca, ra), (cb, rb) = t_old[name], t_new[name]
    if ca != cb:
        db_diffs.append((f"table {name}: columns", repr(ca), repr(cb)))
        continue
    na = [[cell(OLD, name, c, v) for c, v in zip(ca, r)] for r in ra]
    nb = [[cell(NEW, name, c, v) for c, v in zip(cb, r)] for r in rb]
    if na != nb:
        for i, (x, y) in enumerate(zip(na, nb)):
            if x != y:
                db_diffs.append((f"table {name}, row {i + 1}", json.dumps(dict(zip(ca, x)), ensure_ascii=False), json.dumps(dict(zip(cb, y)), ensure_ascii=False)))
        if len(na) != len(nb):
            db_diffs.append((f"table {name}: row count", str(len(na)), str(len(nb))))
out(f"{len(t_old)} tables compared, {sum(len(r) for _, r in t_old.values())} rows on the older side, {sum(len(r) for _, r in t_new.values())} on the newer; sqlite_master: {len(m_old)} and {len(m_new)} objects")

# ---------------------------------------------------------------------------------------------------------------- the verdict
total = len(DIFFS) + len(db_diffs)
out(f"==== {COUNT[0]} replies compared byte for byte (statuses, headers, bodies), {len(DIFFS)} differ; the databases: {len(db_diffs)} differ")
for label, a, b in DIFFS + db_diffs:
    out(f"DIFFERENCE: {label}")
    al, bl = a.splitlines(), b.splitlines()
    shown_lines = 0
    for i in range(max(len(al), len(bl))):
        x, y = (al[i] if i < len(al) else "<nothing>"), (bl[i] if i < len(bl) else "<nothing>")
        if x != y:
            out(f"  older: {x[:400]}")
            out(f"  newer: {y[:400]}")
            shown_lines += 1
            if shown_lines >= 3:
                break
if ARGS.plant:
    out(f"(a change was planted in the newer side's {ARGS.plant}; planted: {PLANTED[0] if ARGS.plant == 'body' else True})")
out("equal" if total == 0 else f"NOT equal: {total} difference(s)")
sys.exit(1 if total else 0)
