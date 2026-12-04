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

    def __init__(self, binary, directory):
        self.binary = os.path.abspath(binary)
        for _, idp, _ in LAYOUTS:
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

    def operator(self, work, settings, *words, typed=None):
        """An operator command against the running server's database (the server makes it at its first start)."""
        env = self.environment(work, settings)
        done = subprocess.run([self.binary, "operator", *words], cwd=work, env=env, input=typed, capture_output=True, text=True)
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

    def operator(self, work, settings, *words, typed=None):
        """An operator command in the running server's container (its settings are the container's)."""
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
    run.add_argument("--layout", choices=[layout[0] for layout in LAYOUTS], default=None)
    arguments = parser.parse_args()
    if arguments.command == "certificates":
        certificates(arguments.directory)
        return 0
    chromium = arguments.chromium or next((p for p in ("chromium", "google-chrome", "chromium-browser") if shutil.which(p)), None)
    if chromium is None:
        raise CannotRun("no Chromium found (name one with --chromium)")
    if arguments.planeter:
        planeter = Here(arguments.planeter, arguments.directory)
    else:
        planeter = InContainer(arguments.image, arguments.directory)
    try:
        passed = {
            name: one_layout(name, idp, forge, arguments.directory, planeter, chromium)
            for name, idp, forge in LAYOUTS
            if arguments.layout in (None, name)
        }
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
