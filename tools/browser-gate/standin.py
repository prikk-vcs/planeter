#!/usr/bin/env python3
"""The stand-in sign-in provider of the browser gate, and the TLS front in front of planeter. TEST ONLY; standard library and `openssl`.

The provider behaves where it matters to a browser as a real one does: its sign-in is a **page of its own with a password form** that POSTs
and answers **303** to the client, and it sends no `Content-Security-Policy`. The redirect back to planeter is therefore a navigation that
**the provider's own page started**. It checks the client, the redirect address, PKCE (S256) and that a code is used once, and signs the ID
token with RS256 (`openssl dgst`).
"""
import base64
import hashlib
import html
import http.client
import json
import secrets
import ssl
import subprocess
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlencode, urlsplit

CLIENT_ID = "planeter-browser-gate"
SUBJECT = "gate-subject-1"
USERNAME = "gate-person"


def b64(data):
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode()


class Provider:
    def __init__(self, directory):
        self.password = secrets.token_urlsafe(12)
        self.key = f"{directory}/idtoken.key"
        subprocess.run(["openssl", "genrsa", "-out", self.key, "2048"], check=True, capture_output=True)
        modulus = subprocess.run(["openssl", "rsa", "-in", self.key, "-noout", "-modulus"], check=True, capture_output=True, text=True)
        n = bytes.fromhex(modulus.stdout.strip().split("=", 1)[1])
        self.jwks = {"keys": [{"kty": "RSA", "kid": "gate", "alg": "RS256", "use": "sig", "n": b64(n), "e": b64(b"\x01\x00\x01")}]}
        self.issuer = None  # set once the port is known
        self.redirect_uri = None  # set once planeter's front is known
        self.codes = {}
        self.lock = threading.Lock()

    def id_token(self, nonce):
        now = int(time.time())
        claims = {"iss": self.issuer, "sub": SUBJECT, "aud": CLIENT_ID, "iat": now, "exp": now + 300, "nonce": nonce}
        head = b64(json.dumps({"alg": "RS256", "kid": "gate", "typ": "JWT"}).encode())
        signed = f"{head}.{b64(json.dumps(claims).encode())}"
        signature = subprocess.run(["openssl", "dgst", "-sha256", "-sign", self.key], input=signed.encode(), check=True, capture_output=True)
        return f"{signed}.{b64(signature.stdout)}"

    def handler(self):
        provider = self

        class H(BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.0"

            def log_message(self, *a):
                pass

            def reply(self, status, body=b"", kind="application/json", location=None):
                self.send_response(status)
                if location:
                    self.send_header("Location", location)
                self.send_header("Content-Type", kind)
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def do_GET(self):
                path, _, query = self.path.partition("?")
                if path == "/.well-known/openid-configuration":
                    i = provider.issuer
                    doc = {"issuer": i, "authorization_endpoint": f"{i}/authorize", "token_endpoint": f"{i}/token", "jwks_uri": f"{i}/jwks"}
                    self.reply(200, json.dumps(doc).encode())
                elif path == "/jwks":
                    self.reply(200, json.dumps(provider.jwks).encode())
                elif path == "/authorize":
                    q = {k: v[0] for k, v in parse_qs(query).items()}
                    if (q.get("client_id"), q.get("redirect_uri"), q.get("code_challenge_method")) != (CLIENT_ID, provider.redirect_uri, "S256"):
                        self.reply(400, b"not this client", "text/plain")
                        return
                    hidden = "".join(
                        f'<input type="hidden" name="{k}" value="{html.escape(q.get(k, ""))}">' for k in ("state", "nonce", "code_challenge")
                    )
                    page = (
                        "<!doctype html><title>Stand-in provider</title><main><h1>Stand-in provider</h1>"
                        f'<form method="post" action="/authorize">{hidden}<input name="username"><input type="password" name="password">'
                        "<button>Sign in</button></form></main>"
                    )
                    self.reply(200, page.encode(), "text/html; charset=utf-8")
                else:
                    self.reply(404, b"{}")

            def do_POST(self):
                length = int(self.headers.get("Content-Length") or 0)
                form = {k: v[0] for k, v in parse_qs(self.rfile.read(length).decode()).items()}
                path = self.path.partition("?")[0]
                if path == "/authorize":
                    if (form.get("username"), form.get("password")) != (USERNAME, provider.password):
                        self.reply(401, b"wrong password", "text/plain")
                        return
                    code = secrets.token_urlsafe(24)
                    with provider.lock:
                        provider.codes[code] = (form.get("nonce"), form.get("code_challenge"))
                    back = f"{provider.redirect_uri}?{urlencode({'code': code, 'state': form.get('state', '')})}"
                    self.reply(303, location=back)
                elif path == "/token":
                    with provider.lock:
                        nonce, challenge = provider.codes.pop(form.get("code"), (None, None))
                    proof = b64(hashlib.sha256(form.get("code_verifier", "").encode()).digest())
                    if nonce is None or proof != challenge or form.get("redirect_uri") != provider.redirect_uri:
                        self.reply(400, b'{"error":"invalid_grant"}')
                        return
                    self.reply(200, json.dumps({"id_token": provider.id_token(nonce), "token_type": "Bearer"}).encode())
                else:
                    self.reply(404, b"{}")

        return H


def front(upstream_port, log=None):
    """The handler of a TLS front in front of planeter's plain port: forwards the request as it came, Host included.
    With `log` (a list), every request is noted: method, path, the `Sec-Fetch-Site` it carried, the names of the cookies it carried, the status,
    and whether the answer was the hop page (a `refresh` to the same address)."""

    class H(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.0"

        def log_message(self, *a):
            pass

        def forward(self):
            length = int(self.headers.get("Content-Length") or 0)
            body = self.rfile.read(length) if length else None
            headers = {k: v for k, v in self.headers.items() if k.lower() not in ("connection", "keep-alive", "transfer-encoding")}
            headers["X-Forwarded-Proto"] = "https"
            upstream = http.client.HTTPConnection("127.0.0.1", upstream_port, timeout=60)
            # the path as the browser sent it: python's http.server collapses a leading `//` into `/` (gh-87389), and the hop looks need the
            # server to see `//x.test` as it is
            path = self.raw_requestline.split()[1].decode("latin-1")
            upstream.request(self.command, path, body=body, headers=headers)
            answer = upstream.getresponse()
            data = answer.read()
            if log is not None:
                cookies = [kv.split("=")[0].strip() for kv in self.headers.get("Cookie", "").split(";") if kv.strip()]
                log.append({"method": self.command, "path": path, "site": self.headers.get("Sec-Fetch-Site"), "cookies": cookies,
                            "status": answer.status, "hop": b'http-equiv="refresh"' in data,
                            "set": [v.split("=")[0] for k, v in answer.getheaders() if k.lower() == "set-cookie"]})
            self.send_response_only(answer.status)
            for k, v in answer.getheaders():
                if k.lower() not in ("connection", "transfer-encoding", "content-length", "keep-alive"):
                    self.send_header(k, v)
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            if self.command != "HEAD":
                self.wfile.write(data)

        do_GET = do_POST = do_HEAD = forward

    return H


def other_site(pages):
    """The handler of another site: `pages` maps a path to its HTML (a page of links to planeter)."""

    class H(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.0"

        def log_message(self, *a):
            pass

        def do_GET(self):
            body = pages.get(self.path.split("?")[0])
            data = (body or "not found").encode()
            self.send_response(200 if body else 404)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

    return H


def serve_tls(handler, certificate, key):
    """Serve `handler` over TLS on a free port of 127.0.0.1, on a thread; returns the server (its port: `server_address[1]`)."""

    class Quiet(ThreadingHTTPServer):
        daemon_threads = True

        def handle_error(self, request, client_address):
            pass  # a browser that drops a connection is not news

    server = Quiet(("127.0.0.1", 0), handler)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(certificate, key)
    server.socket = context.wrap_socket(server.socket, server_side=True)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


def path_of(url):
    """A URL without its query or fragment: what the gate prints."""
    parts = urlsplit(url)
    return f"{parts.scheme}://{parts.netloc}{parts.path}"
