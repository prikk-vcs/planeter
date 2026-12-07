#!/usr/bin/env python3
"""THE BROWSER GATE (RFC 014 Amendment 3, C; IS-95): a person signs in through a provider **in a real browser** and sees the signed-in page
at the first try. A client that applies none of a browser's cookie rules cannot show that.

    tools/browser-gate/gate.py certificates DIR
    tools/browser-gate/gate.py run DIR (--planeter PATH | --image IMAGE) [--chromium PROGRAM] [--layout cross-site|same-site]

`certificates` makes a throw-away certificate authority (DIR/ca.pem) and one server certificate for the test's names. **This program adds
nothing to any trust store.** planeter reaches the provider with the system's `curl`, so the system planeter runs on must trust DIR/ca.pem:

  * `--planeter PATH`: planeter runs here. The caller has added DIR/ca.pem to this system's store and put the two provider names in
    /etc/hosts. **Only for a disposable machine** (a CI runner): never a developer's own.
  * `--image IMAGE`: planeter runs in a container of IMAGE (rootless Podman, with the option of docs/container.md); the authority is added to
    a throw-away image made from it, and this machine is not touched.

Two layouts are run: the provider on **another site** (idp.test, forge.test) and on **the same site** (idp.rig.test, forge.rig.test). In
each, a new browser profile opens planeter's sign-in page, follows the provider link, types the password on the **provider's own page**, and
the first page it ends on must be the home page **showing the person signed in** (not after a reload, not at a second try). Exit status: 0
when both layouts pass, 1 when one fails, 2 when the gate could not run.
"""
import argparse
import base64
import hashlib
import os
import shutil
import socket
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.dont_write_bytecode = True  # no __pycache__ in the working copy
import standin  # noqa: E402
from browser import Chromium  # noqa: E402

LAYOUTS = [
    ("cross-site", "idp.test", "forge.test"),
    ("same-site", "idp.rig.test", "forge.rig.test"),
]
NAMES = [name for _, idp, forge in LAYOUTS for name in (idp, forge)]
ACCOUNT = "gate-account"
LISTENING = "planeter listening on "


class CannotRun(Exception):
    pass


def openssl(*arguments, **more):
    return subprocess.run(["openssl", *arguments], check=True, capture_output=True, **more).stdout


def certificates(directory):
    os.makedirs(directory, mode=0o700, exist_ok=True)
    d = os.path.abspath(directory)
    curve = ["-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes"]
    openssl("req", "-x509", *curve, "-keyout", f"{d}/ca.key", "-out", f"{d}/ca.pem", "-days", "2", "-subj", "/CN=planeter-browser-gate-throwaway",
            "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=critical,keyCertSign,cRLSign")
    openssl("req", *curve, "-keyout", f"{d}/server.key", "-out", f"{d}/server.csr", "-subj", f"/CN={NAMES[0]}")
    with open(f"{d}/server.ext", "w") as f:
        f.write("subjectAltName=" + ",".join(f"DNS:{n}" for n in NAMES) + "\nbasicConstraints=CA:FALSE\nkeyUsage=digitalSignature\n"
                "extendedKeyUsage=serverAuth\nauthorityKeyIdentifier=keyid:always\nsubjectKeyIdentifier=hash\n")
    openssl("x509", "-req", "-in", f"{d}/server.csr", "-CA", f"{d}/ca.pem", "-CAkey", f"{d}/ca.key", "-CAcreateserial",
            "-out", f"{d}/server.pem", "-days", "2", "-extfile", f"{d}/server.ext")
    openssl("verify", "-CAfile", f"{d}/ca.pem", f"{d}/server.pem")
    os.chmod(f"{d}/ca.pem", 0o644)
    print(f"certificates: a throw-away authority and one server certificate (2 days) for {', '.join(NAMES)} in {directory}")


def spki(certificate):
    public = openssl("x509", "-in", certificate, "-noout", "-pubkey")
    der = openssl("pkey", "-pubin", "-outform", "der", input=public)
    return base64.b64encode(hashlib.sha256(der).digest()).decode()


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def wait_listening(process, log, within=60):
    """The server's listening line in its log; if it does not come, how the process ended and the end of the log."""
    end = time.monotonic() + within
    while True:
        status = process.poll()
        with open(log, errors="replace") as f:
            said = f.read().splitlines()
        if any(line.startswith(LISTENING) for line in said):
            return
        if status is not None or time.monotonic() > end:
            how = f"it ended with {status}" if status is not None else "it was still running"
            raise CannotRun("planeter did not listen: " + how + "\n  " + "\n  ".join(said[-40:]))
        time.sleep(0.1)


class Here:
    """planeter's binary, run on this system."""

    def __init__(self, binary, directory, provider=True):
        self.binary = os.path.abspath(binary)
        for _, idp, _ in LAYOUTS if provider else []:
            try:
                found = socket.gethostbyname(idp)
            except OSError:
                found = "nothing"
            if found != "127.0.0.1":
                raise CannotRun(f"--planeter needs `127.0.0.1 {idp}` in /etc/hosts (it resolves to {found}); see tools/browser-gate/README.md")

    def environment(self, work, settings):
        env = {k: v for k, v in os.environ.items() if not k.startswith("PLANETER_")}
        env.update(settings)
        env.update(PLANETER_REPOS_ROOT=f"{work}/repos", PLANETER_DB=f"{work}/planeter.db")
        return env

    def operator(self, work, settings, *words, typed=None, password=None):
        """An operator command against the running server's database (the server makes it at its first start). A password goes in on a
        file descriptor, never as an argument."""
        env = self.environment(work, settings)
        keep = ()
        if password is not None:
            r, w = os.pipe()
            os.write(w, (password + "\n").encode())
            os.close(w)
            words, keep = (*words, "--password-fd", str(r)), (r,)
        done = subprocess.run([self.binary, "operator", *words], cwd=work, env=env, input=typed, capture_output=True, text=True, pass_fds=keep)
        for fd in keep:
            os.close(fd)
        if done.returncode != 0:
            raise CannotRun(f"planeter operator {' '.join(words[:2])} failed: {done.stderr.strip()}")

    def start(self, work, settings, port):
        log = f"{work}/server.log"
        env = self.environment(work, dict(settings, PLANETER_ADDR=f"127.0.0.1:{port}"))
        with open(log, "w") as out:
            process = subprocess.Popen([self.binary], cwd=work, env=env, stdin=subprocess.DEVNULL, stdout=out, stderr=out)
        try:
            wait_listening(process, log)
        except CannotRun:
            process.kill()
            process.wait()
            raise

        def stop():
            process.terminate()
            try:
                process.wait(timeout=30)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()

        return stop

    def close(self):
        pass


class InContainer:
    """An image of planeter, with the throw-away authority added to a throw-away image made from it."""

    def __init__(self, image, directory):
        self.directory = os.path.abspath(directory)
        self.name = f"planeter-browser-gate-{os.getpid()}"
        self.tag = f"localhost/planeter-browser-gate:{os.getpid()}"
        self.volumes = []
        context = f"{self.directory}/image"
        os.makedirs(context, exist_ok=True)
        shutil.copy(f"{self.directory}/ca.pem", f"{context}/ca.pem")
        with open(f"{context}/Containerfile", "w") as f:
            f.write(f"FROM {image}\nUSER root\nCOPY ca.pem /usr/local/share/ca-certificates/gate-ca.crt\nRUN update-ca-certificates\nUSER planeter\n")
        self.podman("build", "-q", "-t", self.tag, "-f", f"{context}/Containerfile", context)

    def podman(self, *words, **more):
        done = subprocess.run(["podman", *words], capture_output=True, text=True, **more)
        if done.returncode != 0:
            raise CannotRun(f"podman {words[0]} failed: {done.stderr.strip()[-1500:]}")
        return done.stdout

    def options(self, work, settings):
        volume = f"planeter-browser-gate-{os.getpid()}-{os.path.basename(work)}"
        if volume not in self.volumes:
            self.volumes.append(volume)
        words = ["--security-opt", "unmask=/proc/*", "--network=host", "-v", f"{volume}:/var/lib/planeter"]
        for _, idp, _ in LAYOUTS:
            words += ["--add-host", f"{idp}:127.0.0.1"]
        for k, v in settings.items():
            words += ["-e", f"{k}={v}"]
        return words

    def operator(self, work, settings, *words, typed=None, password=None):
        """An operator command in the running server's container (its settings are the container's)."""
        if password is not None:
            self.podman("exec", "-i", self.name, "sh", "-c", "planeter operator " + " ".join(words) + " --password-fd 3 3<&0", input=password + "\n")
        else:
            self.podman("exec", "-i", self.name, "planeter", "operator", *words, input=typed or "")

    def start(self, work, settings, port):
        name = self.name
        self.podman("run", "-d", "--name", name, *self.options(work, dict(settings, PLANETER_ADDR=f"127.0.0.1:{port}")), self.tag)

        def stop():
            subprocess.run(["podman", "rm", "-f", "-t", "5", name], capture_output=True)

        end = time.monotonic() + 60
        while True:
            logs = subprocess.run(["podman", "logs", name], capture_output=True, text=True)
            said = (logs.stdout + logs.stderr).splitlines()
            if any(line.startswith(LISTENING) for line in said):
                return stop
            state = subprocess.run(["podman", "inspect", "-f", "{{.State.Status}} {{.State.ExitCode}}", name], capture_output=True, text=True).stdout.strip()
            if not state.startswith("running") or time.monotonic() > end:
                stop()
                raise CannotRun(f"planeter did not listen: the container is `{state}`\n  " + "\n  ".join(said[-40:]))
            time.sleep(0.2)

    def close(self):
        for volume in self.volumes:
            subprocess.run(["podman", "volume", "rm", "-f", volume], capture_output=True)
        subprocess.run(["podman", "rmi", "-f", self.tag], capture_output=True)


def one_layout(name, idp_host, forge_host, directory, planeter, chromium):
    """One first sign-in in a new profile. True when it ends signed in on the home page."""
    work = f"{os.path.abspath(directory)}/work-{name}"
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(f"{work}/profile")
    certificate, key = f"{directory}/server.pem", f"{directory}/server.key"
    provider = standin.Provider(work)
    servers = [standin.serve_tls(provider.handler(), certificate, key)]
    port = free_port()
    servers.append(standin.serve_tls(standin.front(port), certificate, key))
    provider.issuer = f"https://{idp_host}:{servers[0].server_address[1]}"
    forge = f"https://{forge_host}:{servers[1].server_address[1]}"
    provider.redirect_uri = f"{forge}/login/oidc/callback"
    settings = {
        "PLANETER_CONTENT_ORIGIN": "https://raw.invalid",
        "PLANETER_OIDC_ISSUER": provider.issuer,
        "PLANETER_OIDC_ALLOW_PRIVATE_ISSUER": "on",
        "PLANETER_OIDC_CLIENT_ID": standin.CLIENT_ID,
        "PLANETER_OIDC_REDIRECT_URI": provider.redirect_uri,
    }
    stop = browser = None
    try:
        stop = planeter.start(work, settings, port)
        planeter.operator(work, settings, "account", "create", ACCOUNT, "--name", "Gate Person")
        planeter.operator(work, settings, "account", "link-oidc", ACCOUNT, "--issuer", provider.issuer, "--subject", standin.SUBJECT)
        browser = Chromium(chromium, f"{work}/profile", spki(certificate))
        print(f"\n== {name}: provider https://{idp_host}, planeter https://{forge_host}; {browser.version}")

        browser.go(f"{forge}/login")
        if not browser.wait_until("document.querySelector('a[href^=\"/login/oidc\"]')"):
            raise CannotRun(f"planeter's sign-in page has no provider link: {browser.location()}: {browser.text()}")
        browser.js("document.querySelector('a[href^=\"/login/oidc\"]').click()")
        if not browser.wait_until(f"location.origin === {provider.issuer!r} && document.querySelector('input[name=password]')"):
            browser.report(forge)
            raise CannotRun(f"the provider's password page did not come: {browser.location()}: {browser.text()}")
        print("   to the provider's password page:")
        browser.report(forge)

        before = len(browser.requests)
        browser.js(
            "(() => { const p = document.querySelector('input[name=password]');"
            f" document.querySelector('input[name=username]').value = {standin.USERNAME!r}; p.value = {provider.password!r};"
            " p.form.requestSubmit(); })()"
        )
        browser.wait_until(f"location.origin === {forge!r}")
        browser.wait(3)  # whatever planeter's page does next by itself
        print("   the password, submitted on the provider's page (the first sign-in):")
        browser.report(forge, before)

        where = standin.path_of(browser.location())
        signed_in = bool(browser.js("!!document.querySelector('header .who .account')"))
        loads = sum(1 for r in browser.requests[before:] if r["url"] == f"{forge}/")
        passed = where == f"{forge}/" and signed_in and loads == 1
        print(f"   ends on {where}; signed in on that page: {'yes' if signed_in else 'NO'}; the home page was loaded {loads} time(s)")
        print(f"   it says: {browser.text()}")
        print(f"   {name}: {'PASS' if passed else 'FAIL'}")
        return passed
    finally:
        if browser:
            browser.close()
        if stop:
            stop()
        for server in servers:
            server.shutdown()
            server.server_close()


def sign_in(browser, forge, user, password):
    """A sign-in with a password (the hop looks need no provider); True when the first page shows the person signed in."""
    browser.go(f"{forge}/login")
    if not browser.wait_until("document.querySelector('input[name=password]')"):
        raise CannotRun(f"planeter's sign-in page has no password field: {browser.location()}: {browser.text()}")
    browser.js(
        "(() => { const p = document.querySelector('input[name=password]');"
        f" document.querySelector('input[name=username]').value = {user!r}; p.value = {password!r}; p.form.requestSubmit(); }})()"
    )
    browser.wait(2)
    browser.wait_until("document.querySelector('header .who .account')")
    return bool(browser.js("!!document.querySelector('header .who .account')"))


HOP_COOKIE = "planeter_hop"
# What the other site links to: a page of planeter that differs for a signed-in person, and the paths the hop must not repeat.
BAD_PATHS = [("//x.test", "//x.test"), ("/\\x.test", "/\\x.test"), ("/%2f%2fx.test", "/%2f%2fx.test"), ("an overlong path", "/" + "a" * 3000)]


def hop_looks(directory, planeter, chromium):
    """The five looks of RFC 014 Amendment 4, D: a link from another site, in real Chromium, against the real server. {name: bool}."""
    work = f"{os.path.abspath(directory)}/work-hop"
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(f"{work}/profile")
    certificate, key = f"{directory}/server.pem", f"{directory}/server.key"
    password = "hop-look-" + base64.b32encode(os.urandom(10)).decode().lower()
    port = free_port()
    log = []
    servers = [standin.serve_tls(standin.front(port, log), certificate, key)]
    forge = f"https://forge.test:{servers[0].server_address[1]}"
    links = {"private": f"{forge}/account"}
    for index, (_, path) in enumerate(BAD_PATHS):
        links[f"bad{index}"] = forge + path
    # the other site: another host than planeter's, so another site
    page = "<!doctype html><title>another site</title><h1>another site</h1>" + "".join(
        f'<p><a id="{name}" href="{href}">{name}</a></p>' for name, href in links.items()
    )
    servers.append(standin.serve_tls(standin.other_site({"/": page}), certificate, key))
    elsewhere = f"https://idp.test:{servers[1].server_address[1]}/"
    settings = {"PLANETER_CONTENT_ORIGIN": "https://raw.invalid"}
    stop = browser = None
    results = {}

    def arrive(link, tab=None):
        """From the other site's page, follow the link `link`. Returns (the requests planeter saw, where the tab ended, what it says)."""
        if tab:
            browser.use(tab)
        browser.forget(HOP_COOKIE, forge)
        browser.go(elsewhere)
        browser.wait_until(f"document.getElementById({link!r})")
        before = len(log)
        browser.js(f"document.getElementById({link!r}).click()")
        browser.wait_until(f"location.origin === {forge!r}")
        browser.wait(2.5)  # the refresh, if there is one
        return log[before:], browser.location(), browser.text()

    def show(seen):
        for r in seen:
            what = "HOP PAGE" if r["hop"] else ""
            print(f"     {r['method']} {r['path'][:60]}{'…' if len(r['path']) > 60 else ''} -> {r['status']} {what}   Sec-Fetch-Site: {r['site']}   cookies sent: [{' '.join(r['cookies'])}]   set: [{' '.join(r['set'])}]")

    def mark(name, ok, why):
        results[name] = ok
        print(f"   {name}: {'PASS' if ok else 'FAIL'}: {why}")

    try:
        stop = planeter.start(work, settings, port)
        planeter.operator(work, settings, "account", "create", ACCOUNT, "--name", "Gate Person", password=password)
        browser = Chromium(chromium, f"{work}/profile", spki(certificate))
        print(f"\n== hop: planeter {forge}, another site {elsewhere}; {browser.version}")

        # (5) a typed address or a bookmark: `Sec-Fetch-Site: none`, never hopped. Signed out: this is what a signed-out person sees.
        before = len(log)
        browser.go(f"{forge}/account")
        browser.wait_until("document.body")
        browser.wait(2.5)
        typed = log[before:]
        typed_text = browser.text()
        print("\n   (5) a typed address, signed out:")
        show(typed)
        print(f"       it says: {typed_text}")
        mark("5 typed address", bool(typed) and typed[0]["path"] == "/account" and typed[0]["site"] == "none" and not any(r["hop"] for r in typed),
             "the first request is /account with Sec-Fetch-Site none, and no answer is a hop page")

        # (1, signed out) the same link from the other site: one hop, then what the signed-out person sees.
        seen, where, text = arrive("private")
        print("\n   (1) a link from the other site to /account, signed out:")
        show(seen)
        print(f"       ends on {standin.path_of(where)}; it says: {text}")
        hops = sum(1 for r in seen if r["hop"])
        mark("1a signed out", hops == 1 and text == typed_text, f"{hops} hop page; the same words as the typed address")

        # sign in
        if not sign_in(browser, forge, ACCOUNT, password):
            raise CannotRun("the sign-in of the hop looks did not end signed in")
        browser.forget(HOP_COOKIE, forge)
        # a form open in another tab (the token page: its CSRF value is in the form and in the cookie)
        form_tab = browser.session
        browser.go(f"{forge}/account/tokens")
        browser.wait_until("document.querySelector('form[action=\"/account/tokens\"]')")
        other_tab = browser.new_tab()

        # (1, signed in) + (2): the link arrives signed in, at the first try, one hop, the address bar is the target's
        seen, where, text = arrive("private", other_tab)
        signed = bool(browser.js("!!document.querySelector('header .who .account')"))
        print("\n   (1) a link from the other site to /account, signed in (a second tab):")
        show(seen)
        print(f"       ends on {standin.path_of(where)}; signed in on that page: {'yes' if signed else 'NO'}; it says: {text}")
        hops = sum(1 for r in seen if r["hop"])
        target_requests = [r for r in seen if r["path"] == "/account"]
        only_hop_cookie = all(r["set"] == [HOP_COOKIE] for r in seen if r["hop"])
        mark("1b signed in", signed and only_hop_cookie and hops == 1 and len(target_requests) == 2 and target_requests[-1]["status"] == 200 and "session" not in " ".join(target_requests[0]["cookies"]),
             f"signed in at the first try; the hop page set only {HOP_COOKIE}; {hops} hop page, {len(target_requests)} requests to /account (the hop page, then the page)")
        mark("2 address bar", where == links["private"] and all(r["path"] == "/account" for r in seen),
             f"the address bar is {standin.path_of(where)}, the target's, and every request was for /account")
        # (3) the form open in the first tab is still accepted after that arrival from the other site
        browser.use(form_tab)
        browser.js("document.querySelector('#t-name').value = 'hop-look'; document.querySelector('input[name=scope]').checked = true")
        before = len(log)
        browser.js("document.querySelector('form[action=\"/account/tokens\"]').requestSubmit()")
        browser.wait_until("document.querySelector('#made-token') || document.querySelector('#tokens-error') || document.title")
        browser.wait(2)
        made = bool(browser.js("!!document.querySelector('#made-token')"))
        print("\n   (3) the form that was open in the first tab, submitted after the arrival:")
        show(log[before:])
        print(f"       it says: {browser.text()}")
        mark("3 form still accepted (IS-99)", made, "the token was made: the CSRF cookie the form was made with was not replaced by the arrival")

        # a second arrival within ten seconds is not hopped (the cookie), and a browser that keeps calling the refresh cross-site cannot loop
        arrive("private", other_tab)  # a fresh hop: the cookie is set now
        browser.go(elsewhere)
        browser.wait_until("document.getElementById('private')")
        before = len(log)
        browser.js("document.getElementById('private').click()")
        browser.wait_until(f"location.origin === {forge!r}")
        browser.wait(2.5)
        second = log[before:]
        print("   a second arrival right after (the hop cookie is still there):")
        show(second)

        # the second arrival: not hopped
        mark("4a not hopped twice", not any(r["hop"] for r in second) and bool(second), "the arrival within ten seconds went straight to the page")

        # (4) the paths that must not be repeated: no hop page, still on planeter
        print("\n   (4) links from the other site whose path must not be repeated:")
        all_ok = True
        for index, (name, _) in enumerate(BAD_PATHS):
            seen, where, text = arrive(f"bad{index}", other_tab)
            on_site = standin.path_of(where).startswith(forge)
            hopped = [r for r in seen if r["hop"]]
            print(f"     {name}: {len(seen)} request(s), {len(hopped)} hop page(s); the tab is on {standin.path_of(where)[:80]}")
            show(seen)
            all_ok &= on_site and not hopped and bool(seen)
        mark("4 hop count and bad paths", all_ok, "none of the four was hopped, and none left planeter (the good link was hopped once: 1b)")
    finally:
        if browser:
            browser.close()
        if stop:
            stop()
        for server in servers:
            server.shutdown()
            server.server_close()
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("certificates").add_argument("directory")
    run = commands.add_parser("run")
    run.add_argument("directory")
    how = run.add_mutually_exclusive_group(required=True)
    how.add_argument("--planeter")
    how.add_argument("--image")
    run.add_argument("--chromium", default=None)
    run.add_argument("--layout", choices=[layout[0] for layout in LAYOUTS] + ["hop"], default=None)
    arguments = parser.parse_args()
    if arguments.command == "certificates":
        certificates(arguments.directory)
        return 0
    chromium = arguments.chromium or next((p for p in ("chromium", "google-chrome", "chromium-browser") if shutil.which(p)), None)
    if chromium is None:
        raise CannotRun("no Chromium found (name one with --chromium)")
    if arguments.planeter:
        planeter = Here(arguments.planeter, arguments.directory, provider=arguments.layout != "hop")
    else:
        planeter = InContainer(arguments.image, arguments.directory)
    try:
        passed = {
            name: one_layout(name, idp, forge, arguments.directory, planeter, chromium)
            for name, idp, forge in LAYOUTS
            if arguments.layout in (None, name)
        }
        if arguments.layout in (None, "hop"):
            looks = hop_looks(arguments.directory, planeter, chromium)
            passed["hop (" + ", ".join(f"{k.split()[0]} {'PASS' if v else 'FAIL'}" for k, v in looks.items()) + ")"] = bool(looks) and all(looks.values())
    finally:
        planeter.close()
    print("\nbrowser gate: " + "; ".join(f"{name} {'PASS' if ok else 'FAIL'}" for name, ok in passed.items()))
    return 0 if all(passed.values()) else 1


if __name__ == "__main__":
    try:
        sys.exit(main())
    except CannotRun as why:
        print(f"browser gate: could not run: {why}", file=sys.stderr)
        sys.exit(2)
