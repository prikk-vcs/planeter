#!/usr/bin/env python3
"""A headless Chromium driven over its DevTools protocol, through the two pipes of `--remote-debugging-pipe` (file descriptors 3 and 4;
NUL-separated JSON). TEST ONLY; standard library.

The profile is a new empty directory. `*.test` names are mapped to 127.0.0.1. The throw-away certificate is accepted **by the hash of its
public key, for this process only**: nothing is added to any trust store. What is recorded of a request: its address without the query, the
status, and the **names** of the cookies sent and withheld, with the browser's reason. No cookie value is kept.
"""
import fcntl
import json
import os
import select
import subprocess
import sys
import time

from standin import path_of


class Chromium:
    def __init__(self, program, profile, spki):
        to_browser = os.pipe()
        from_browser = os.pipe()
        # above 9, so that the child can put them on 3 and 4 without touching anything else
        read_end = fcntl.fcntl(to_browser[0], fcntl.F_DUPFD, 10)
        write_end = fcntl.fcntl(from_browser[1], fcntl.F_DUPFD, 11)
        self.out, self.into = from_browser[0], to_browser[1]
        place = "import os,sys; os.dup2(int(sys.argv[1]),3); os.dup2(int(sys.argv[2]),4); os.execvp(sys.argv[3], sys.argv[3:])"
        arguments = [
            program, "--headless=new", "--remote-debugging-pipe", f"--user-data-dir={profile}", "--host-resolver-rules=MAP *.test 127.0.0.1",
            f"--ignore-certificate-errors-spki-list={spki}", "--no-first-run", "--no-default-browser-check", "--disable-gpu",
            "--disable-background-networking", "--password-store=basic", "about:blank",
        ]
        self.process = subprocess.Popen(
            [sys.executable, "-I", "-c", place, str(read_end), str(write_end), *arguments],
            pass_fds=(read_end, write_end), stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        for fd in (to_browser[0], from_browser[1], read_end, write_end):
            os.close(fd)
        self.pending = b""
        self.number = 0
        self.requests = []  # document requests, in order: {"id", "url", "status", "sent", "withheld"}
        self.cookie_notes = {}  # request id -> one list of associated cookies per hop
        self.version = self.call("Browser.getVersion")["product"]
        self.session = self.new_tab()
        self.use(self.session)

    def new_tab(self):
        """Open another tab; returns its session. `use` makes it the one the other methods speak to."""
        target = self.call("Target.createTarget", {"url": "about:blank"})["targetId"]
        session = self.call("Target.attachToTarget", {"targetId": target, "flatten": True})["sessionId"]
        for domain in ("Network", "Page", "Runtime"):
            self.call(f"{domain}.enable", None, session)
        return session

    def use(self, session):
        self.session = session

    def forget(self, name, url):
        """Delete one cookie of `url` (the looks of the hop start each arrival with none of its own cookie)."""
        self.page("Network.deleteCookies", {"name": name, "url": url})

    # -- the protocol
    def _next(self, within):
        end = time.monotonic() + within
        while b"\0" not in self.pending:
            ready, _, _ = select.select([self.out], [], [], max(0.0, end - time.monotonic()))
            if not ready:
                return None
            chunk = os.read(self.out, 1 << 16)
            if not chunk:
                raise RuntimeError("the browser closed its pipe")
            self.pending += chunk
        message, self.pending = self.pending.split(b"\0", 1)
        return json.loads(message)

    def call(self, method, params=None, session=None):
        self.number += 1
        wanted = self.number
        message = {"id": wanted, "method": method, "params": params or {}}
        if session:
            message["sessionId"] = session
        os.write(self.into, json.dumps(message).encode() + b"\0")
        while True:
            got = self._next(60)
            if got is None:
                raise RuntimeError(f"the browser did not answer {method}")
            if got.get("id") == wanted:
                if "error" in got:
                    raise RuntimeError(f"{method}: {got['error'].get('message')}")
                return got["result"]
            self._event(got)

    def page(self, method, params=None):
        return self.call(method, params, self.session)

    def wait(self, seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            got = self._next(end - time.monotonic())
            if got is not None:
                self._event(got)

    # -- what is recorded
    def _event(self, message):
        method, p = message.get("method"), message.get("params", {})
        if method == "Network.requestWillBeSent" and p.get("type") == "Document":
            if "redirectResponse" in p:
                self._status(p["requestId"], p["redirectResponse"]["status"])
            hop = sum(1 for r in self.requests if r["id"] == p["requestId"])
            self.requests.append({"id": p["requestId"], "hop": hop, "url": p["request"]["url"], "status": None})
        elif method == "Network.requestWillBeSentExtraInfo":
            self.cookie_notes.setdefault(p["requestId"], []).append(p.get("associatedCookies", []))
        elif method == "Network.responseReceived" and p.get("type") == "Document":
            self._status(p["requestId"], p["response"]["status"])

    def _status(self, request_id, status):
        for r in reversed(self.requests):
            if r["id"] == request_id:
                r["status"] = status
                return

    def cookies_of(self, request):
        """(names sent, names withheld with the browser's reason) for one recorded request."""
        notes = self.cookie_notes.get(request["id"], [])
        cookies = notes[request["hop"]] if request["hop"] < len(notes) else []
        sent = [c["cookie"]["name"] for c in cookies if not c["blockedReasons"]]
        withheld = [f"{c['cookie']['name']} ({','.join(c['blockedReasons'])})" for c in cookies if c["blockedReasons"]]
        return sent, withheld

    def report(self, origin, since=0):
        for r in self.requests[since:]:
            line = f"     {path_of(r['url'])} -> {r['status']}"
            if r["url"].startswith(origin):
                sent, withheld = self.cookies_of(r)
                line += f"   sent: [{' '.join(sent)}]   withheld: [{' '.join(withheld)}]"
            print(line)

    # -- the page
    def js(self, expression):
        return self.page("Runtime.evaluate", {"expression": expression, "returnByValue": True})["result"].get("value")

    def wait_until(self, expression, within=20):
        """Poll until `expression` is true on a loaded page; False if it did not become so."""
        end = time.monotonic() + within
        while time.monotonic() < end:
            self.wait(0.2)
            try:
                if self.js(f"document.readyState === 'complete' && Boolean({expression})"):
                    return True
            except RuntimeError:
                pass  # between two documents
        return False

    def go(self, url):
        self.page("Page.navigate", {"url": url})

    def location(self):
        return self.js("location.href")

    def text(self):
        return self.js("(document.querySelector('main') ?? document.body).innerText.replace(/\\s+/g, ' ').slice(0, 200)")

    def close(self):
        try:
            self.call("Browser.close")
        except RuntimeError:
            pass
        try:
            self.process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait()
        os.close(self.into)
        os.close(self.out)
