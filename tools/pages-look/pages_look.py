#!/usr/bin/env python3
"""The pages look: the account pages (sign in, make a token and use it, revoke it, change the password, end another sign-in, the log) in a real
headless Chromium, in English with the keyboard only and in Japanese by language cookie, against an image (rootless Podman) or a binary. It
saves the text and a screenshot of each page and prints what happened.

    pages_look.py SCRATCH OUT (--image IMAGE | --binary PLANETER) [--chromium PROGRAM] [--width PX] [--zoom PERCENT]

SCRATCH is a new directory (throw-away certificates, profiles and data; the caller deletes it). OUT gets `NAME.txt` and `NAME.png` per page; the
one-time token is replaced on the page before it is saved, and no password, token or cookie is printed. The browser accepts the certificate by
the hash of its key, for its own process only; **nothing is added to any trust store**, and `curl` is given the authority for its one call.
`--binary` needs `prikk` and `bwrap` on this system's PATH (a disposable runner or a machine you mean to run planeter on); `--image` starts a
container of the image by a name it makes and removes it and its volume at the end (it never removes the image, and never prunes).
`--width` is the browser window's width in pixels and `--zoom` its page zoom, as a person sets them: the page lays out in width x 100 / zoom CSS
pixels (320 and 100: a narrow window; 1280 and 400: 320 CSS pixels at 400 %; 1100 and 200: text enlarged to 200 %). `--self-test` runs the tests of its own
parsing and exits."""
import base64, http.client, json, os, pathlib, secrets, socket, ssl, subprocess, sys, time

sys.dont_write_bytecode = True
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "browser-gate"))
import gate, standin  # noqa: E402
from browser import Chromium  # noqa: E402

import argparse


def arguments(argv):
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("scratch")
    p.add_argument("out")
    how = p.add_mutually_exclusive_group(required=True)
    how.add_argument("--image")
    how.add_argument("--binary")
    p.add_argument("--chromium", default="chromium")
    p.add_argument("--width", type=int, default=1100)
    p.add_argument("--zoom", type=int, default=100)
    a = p.parse_args(argv)
    if not (200 <= a.width <= 4000 and 25 <= a.zoom <= 500):
        p.error("--width is 200 to 4000 and --zoom 25 to 500")
    if a.binary and not pathlib.Path(a.binary).is_file():
        p.error(f"--binary: {a.binary} is not a file")
    return a


if "--self-test" in sys.argv:
    import unittest

    class Parsing(unittest.TestCase):
        def test_needs_a_way_to_run(self):
            with self.assertRaises(SystemExit):
                arguments(["s", "o"])

        def test_not_both(self):
            with self.assertRaises(SystemExit):
                arguments(["s", "o", "--image", "i", "--binary", "/"])

        def test_defaults_and_bounds(self):
            a = arguments(["s", "o", "--image", "i"])
            self.assertEqual((a.width, a.zoom, a.chromium), (1100, 100, "chromium"))
            with self.assertRaises(SystemExit):
                arguments(["s", "o", "--image", "i", "--zoom", "1000"])

    sys.argv = [sys.argv[0]]
    unittest.main(verbosity=1)

ARGS = arguments(sys.argv[1:])
RUN, OUT = pathlib.Path(ARGS.scratch).resolve(), pathlib.Path(ARGS.out).resolve()
RUN.mkdir(parents=True, exist_ok=True)
OUT.mkdir(parents=True, exist_ok=True)
gate.certificates(str(RUN))
PIN = gate.spki(f"{RUN}/server.pem")
PORT = gate.free_port()
FRONT = standin.serve_tls(standin.front(PORT), f"{RUN}/server.pem", f"{RUN}/server.key")
HOST = "forge.test"
ORIGIN = f"https://{HOST}:{FRONT.server_address[1]}"

def podman(*words, **more):
    done = subprocess.run(["podman", *words], capture_output=True, text=True, **more)
    if done.returncode:
        sys.exit(f"podman {words[0]} failed: {done.stderr.strip()[-800:]}")
    return done.stdout

def api(method, path, token=None, body=None):
    """With curl, as the handoff says: the throw-away authority named for this one call only, the name mapped to this machine."""
    port = FRONT.server_address[1]
    cmd = ["curl", "-s", "-o", "-", "-w", "\n%{http_code}", "--cacert", f"{RUN}/ca.pem", "--resolve", f"{HOST}:{port}:127.0.0.1",
           "-X", method, f"https://{HOST}:{port}{path}", "-H", "Accept-Language: en"]
    if token:
        cmd += ["-H", f"Authorization: Bearer {token}"]
    if body:
        cmd += ["-H", "Content-Type: application/json", "--data-binary", body]
    done = subprocess.run(cmd, capture_output=True)
    data, _, status = done.stdout.rpartition(b"\n")
    return int(status or 0), data

class Person:
    """One browser with its own new profile, asking for one language."""

    def __init__(self, label, lang):
        profile = RUN / f"profile-{label}"
        profile.mkdir()
        self.b = Chromium(ARGS.chromium, str(profile), PIN)
        # the language by its cookie, as a person's choice is kept (planeter_lang); no Accept-Language is sent but the browser's own
        self.b.page("Network.setCookie", {"name": "planeter_lang", "value": lang, "url": ORIGIN + "/", "secure": True, "sameSite": "Lax"})
        self.b.page("Emulation.setDeviceMetricsOverride", {"width": round(ARGS.width * 100 / ARGS.zoom), "height": 900, "deviceScaleFactor": ARGS.zoom / 100, "mobile": False})

    def at(self, path):
        self.b.go(ORIGIN + path)
        self.loaded()

    def loaded(self, expression="true"):
        self.b.wait(0.6)
        if not self.b.wait_until(expression):
            sys.exit(f"the page did not come: {self.where()}: {self.b.text()}")

    def where(self):
        return self.b.location().replace(ORIGIN, "")

    def text(self, length=1200):
        return self.b.js(f"(document.querySelector('main') ?? document.body).innerText.replace(/\\s+/g, ' ').slice(0, {length})")

    def save(self, name):
        (OUT / f"{name}.txt").write_text(f"{self.where()}\n{self.b.js('document.documentElement.lang')}\n"
                                         f"{self.b.js('document.body.innerText')}\n")
        shot = self.b.page("Page.captureScreenshot", {"format": "png", "captureBeyondViewport": True})["data"]
        (OUT / f"{name}.png").write_bytes(base64.b64decode(shot))
        print(f"      saved {name}: {self.where()} lang={self.b.js('document.documentElement.lang')}: {self.text(260)}")

    def fill(self, selector, value):
        self.b.js(f"document.querySelector({selector!r}).value = {value!r}")

    def submit(self, form_selector):
        self.b.js(f"document.querySelector({form_selector!r}).requestSubmit()")
        self.loaded()

    def sign_in(self, user, password):
        self.at("/login")
        self.fill("input[name=username]", user)
        self.fill("input[name=password]", password)
        self.submit("form[action='/login']")
        return bool(self.b.js("!!document.querySelector('header .who .account')"))

    # -- the keyboard only: real key events, nothing set by script
    def key(self, key, code, number, text=None):
        down = {"type": "keyDown", "key": key, "code": code, "windowsVirtualKeyCode": number, "nativeVirtualKeyCode": number}
        if text:
            down.update(text=text, unmodifiedText=text)
        self.b.page("Input.dispatchKeyEvent", down)
        self.b.page("Input.dispatchKeyEvent", {"type": "keyUp", "key": key, "code": code, "windowsVirtualKeyCode": number})
        self.b.wait(0.05)

    def tab_to(self, selector, most=60):
        for n in range(1, most + 1):
            self.key("Tab", "Tab", 9)
            if self.b.js(f"document.activeElement && document.activeElement.matches({selector!r})"):
                ring = self.b.js("(() => { const s = getComputedStyle(document.activeElement); return s.outlineStyle + ' ' + s.outlineWidth; })()")
                print(f"      {n} Tab(s) to {selector}; focus outline: {ring}")
                return
        sys.exit(f"Tab never reached {selector} on {self.where()}")

    def type(self, text):
        self.b.page("Input.insertText", {"text": text})

    def enter(self):
        self.key("Enter", "Enter", 13, "\r")

FAILED = []


def check(ok, what):
    """What the look expects of 0.12.0's pages; a failure is listed at the end and makes the exit status 1 (CI)."""
    if not ok:
        FAILED.append(what)
        print(f"      EXPECTED, BUT NOT SO: {what}")


def run(lang, user, keyboard):
    print(f"\n==== {lang}: account {user}" + ("; sign-in and making the token by keyboard only" if keyboard else ""))
    first, second = secrets.token_urlsafe(18), secrets.token_urlsafe(18)
    SERVER.create_account(user, first)
    a = Person(f"{lang}-a", lang)
    other = Person(f"{lang}-b", lang)
    try:
        print("   1. sign in with a password")
        if keyboard:
            a.at("/login")
            a.tab_to("input[name=username]"); a.type(user)
            a.tab_to("input[name=password]"); a.type(first)
            a.enter(); a.loaded("document.querySelector('header .who .account')")
        else:
            assert a.sign_in(user, first)
        a.save(f"{lang}-1-signed-in")

        print("   2. make a token on the tokens page, and use it")
        if keyboard:
            a.tab_to("header a[href='/account']"); a.enter(); a.loaded("location.pathname.startsWith('/account')")
            if a.where() != "/account/tokens":
                a.tab_to("a[href='/account/tokens']"); a.enter(); a.loaded("location.pathname === '/account/tokens'")
            a.tab_to("#t-name"); a.type("kbd-token")
            a.tab_to("input[name=scope]")
            for _ in range(4):
                if a.b.js("document.activeElement.value") == "full":
                    break
                a.key("ArrowDown", "ArrowDown", 40)
            a.key(" ", "Space", 32, " ")
            chosen = a.b.js("document.querySelector('input[name=scope]:checked').value")
            print(f"      scope chosen: {chosen}")
            a.tab_to("#t-days")
            a.b.js("document.activeElement.select()")  # as Ctrl+A would: the field offers 90 and takes 2 instead
            a.type("2")
            a.enter(); a.loaded("document.querySelector('#made-token')")
        else:
            a.at("/account/tokens")
            a.fill("#t-name", "page-token")
            a.b.js("document.querySelector('input[name=scope][value=full]').checked = true")
            a.fill("#t-days", "2")
            a.submit("form[action='/account/tokens']")
        token = a.b.js("document.querySelector('#made-token').value")
        a.b.js("document.querySelector('#made-token').value = '<the token, shown once>'")
        a.save(f"{lang}-2-token-made")
        repo = f"made-{lang}"
        st, _ = api("POST", "/api/v1/repos", token, json.dumps({"owner": user, "name": repo, "visibility": "private"}))
        st2, _ = api("GET", f"/api/v1/repos/{user}/{repo}/history", token)
        st3, _ = api("GET", f"/api/v1/repos/{user}/{repo}/history")
        print(f"      with the token: create a private repository {st}, read it {st2}; the same read without it {st3}")
        check((st, st2, st3) == (201, 200, 404), f"{lang}: the token creates (201) and reads (200), and the same read without it is 404")
        a.at("/account/tokens")
        again = token in a.b.js('document.documentElement.outerHTML')
        print(f"      the token is on the page again: {again}")
        check(not again, f"{lang}: the one-time token is not on the page again")

        print("   3. revoke it, and see it refused")
        if keyboard:
            a.tab_to("form[action$='/revoke'] button"); a.enter(); a.loaded()
        else:
            a.b.js("document.querySelector(\"form[action$='/revoke'] button\").click()"); a.loaded()
        a.save(f"{lang}-3-token-revoked")
        st, body = api("GET", f"/api/v1/repos/{user}/{repo}/history", token)
        print(f"      the revoked token reads the private repository: {st} {body.decode()[:120]}")
        st, body = api("POST", "/api/v1/repos", token, json.dumps({"owner": user, "name": repo + "-2", "visibility": "private"}))
        print(f"      the revoked token creates a repository: {st} {body.decode()[:160]}")
        check(st in (401, 403), f"{lang}: the revoked token is refused when it creates a repository")

        print("   4. change the password")
        assert other.sign_in(user, first)
        a.at("/account/password")
        a.fill("#p-current", first); a.fill("#p-new", second); a.fill("#p-again", second)
        a.submit("form[action='/account/password']")
        a.save(f"{lang}-4-password-changed")
        other.at("/account/tokens")
        gets = other.where().split('?')[0]
        print(f"      the other browser, signed in before the change, now gets: {gets}")
        check(gets == "/login", f"{lang}: the other sign-in ended with the password change")
        old = other.sign_in(user, first)
        print(f"      the old password signs in: {old}")
        check(not old, f"{lang}: the old password no longer signs in")
        new = other.sign_in(user, second)
        print(f"      the new password signs in: {new}")
        check(new, f"{lang}: the new password signs in")

        print("   5. end another sign-in")
        a.at("/account/sessions")
        a.save(f"{lang}-5a-sessions-before")
        others = "document.querySelectorAll('form.inline[action$=\\'/end\\'] button').length"
        buttons = a.b.js(others)
        print(f"      'End' buttons for other sign-ins: {buttons}")
        check(buttons == 1, f"{lang}: one End button for the one other sign-in")
        a.b.js("document.querySelector(\"form.inline[action$='/end'] button\").click()"); a.loaded()
        a.save(f"{lang}-5b-sessions-after")
        other.at("/account/tokens")
        gets = other.where().split('?')[0]
        print(f"      the ended browser now gets: {gets}")
        check(gets == "/login", f"{lang}: the ended sign-in is signed out")
        a.at("/account/tokens")
        still = a.where() == '/account/tokens'
        print(f"      this browser is still signed in: {still}")
        check(still, f"{lang}: this sign-in is still signed in")

        print("   6. read the log")
        a.at("/account/log")
        a.save(f"{lang}-6-log")
        print(f"      the log says: {a.text(1500)}")
    finally:
        a.b.close()
        other.b.close()

class InImage:
    """A container of the image (rootless Podman); made and removed here by its own name, the image left alone."""

    def __init__(self, image):
        self.image, self.name = image, f"planeter-look-{os.getpid()}"
        self.volume = f"{self.name}-data"

    def start(self):
        podman("run", "-d", "--name", self.name, "--security-opt", "unmask=/proc/*", "--network=host", "-v", f"{self.volume}:/var/lib/planeter",
               "-e", f"PLANETER_ADDR=127.0.0.1:{PORT}", "-e", "PLANETER_CONTENT_ORIGIN=https://raw.invalid", self.image)
        for _ in range(300):
            logs = self.log()
            if "planeter listening on " in logs:
                return
            time.sleep(0.2)
        sys.exit("planeter did not listen:\n" + self.log())

    def log(self):
        done = subprocess.run(["podman", "logs", self.name], capture_output=True, text=True)
        return done.stdout + done.stderr

    def create_account(self, user, password):
        # the password goes in on a file descriptor, never as an argument
        podman("exec", "-i", self.name, "sh", "-c", f"planeter operator account create {user} --name {user.title()} --password-fd 3 3<&0", input=password + "\n")

    def versions(self):
        print(podman("exec", self.name, "planeter", "--version").strip())
        print(podman("exec", self.name, "prikk", "--version").strip())
        print(podman("exec", self.name, "bwrap", "--version").strip())
        print(podman("exec", self.name, "dpkg-query", "-W", "-f", "${Package} ${Version}\n", "bubblewrap", "curl", "ca-certificates", "util-linux").strip())

    def close(self):
        subprocess.run(["podman", "rm", "-f", "-t", "5", self.name], capture_output=True)
        subprocess.run(["podman", "volume", "rm", "-f", self.volume], capture_output=True)


class OfBinary:
    """planeter's binary, run on this system, with the `prikk` and `bwrap` it finds on PATH."""

    def __init__(self, binary):
        self.binary = str(pathlib.Path(binary).resolve())
        self.data = RUN / "data"
        for d in ("repos", "artifacts", "spool"):
            (self.data / d).mkdir(parents=True, exist_ok=True)
        self.process = None
        self.logfile = RUN / "server.log"

    def env(self):
        env = {k: v for k, v in os.environ.items() if not k.startswith("PLANETER_")}
        env.update(PLANETER_ADDR=f"127.0.0.1:{PORT}", PLANETER_CONTENT_ORIGIN="https://raw.invalid", PLANETER_REPOS_ROOT=str(self.data / "repos"),
                   PLANETER_DB=str(self.data / "state.db"), PLANETER_ARTIFACT_DIR=str(self.data / "artifacts"), PLANETER_SPOOL_DIR=str(self.data / "spool"),
                   HOME=str(RUN / "home"))
        (RUN / "home").mkdir(exist_ok=True)
        return env

    def start(self):
        with open(self.logfile, "w") as out:
            self.process = subprocess.Popen([self.binary], env=self.env(), cwd=RUN, stdin=subprocess.DEVNULL, stdout=out, stderr=out)
        for _ in range(300):
            if "planeter listening on " in self.log():
                return
            if self.process.poll() is not None:
                break
            time.sleep(0.2)
        sys.exit("planeter did not listen:\n" + self.log())

    def log(self):
        return self.logfile.read_text(errors="replace") if self.logfile.exists() else ""

    def create_account(self, user, password):
        r, w = os.pipe()
        os.write(w, (password + "\n").encode())
        os.close(w)
        done = subprocess.run([self.binary, "operator", "account", "create", user, "--name", user.title(), "--password-fd", str(r)], env=self.env(), cwd=RUN,
                              pass_fds=(r,), capture_output=True, text=True)
        os.close(r)
        if done.returncode:
            sys.exit(f"planeter operator account create failed: {done.stderr.strip()[-600:]}")

    def versions(self):
        for program in ([self.binary, "--version"], ["prikk", "--version"], ["bwrap", "--version"]):
            print(subprocess.run(program, capture_output=True, text=True, env=self.env()).stdout.strip())

    def close(self):
        if self.process and self.process.poll() is None:
            self.process.terminate()
            try:
                self.process.wait(30)
            except subprocess.TimeoutExpired:
                self.process.kill()


SERVER = InImage(ARGS.image) if ARGS.image else OfBinary(ARGS.binary)
try:
    SERVER.start()
    SERVER.versions()
    run("en", "alice", keyboard=True)
    run("ja", "bob", keyboard=False)
    print("\n==== the server's log\n" + SERVER.log().strip())
finally:
    SERVER.close()
    FRONT.shutdown()
print("\n" + (f"{len(FAILED)} expectation(s) not met: " + "; ".join(FAILED) if FAILED else "every expectation met"))
sys.exit(1 if FAILED else 0)
