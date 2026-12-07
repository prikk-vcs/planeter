# The browser gate

**What it shows** (RFC 014 Amendment 3, C): a person signs in through a provider **in a real browser** and sees the signed-in page at the
first try. Every other test signs in with a client that applies none of a browser's cookie rules; that is how a fault went unseen from
0.2.0 to 0.11.0 (IS-95).

A **stand-in provider** (`standin.py`) shows its own password page, which POSTs and answers 303, so that the way back to planeter is a
navigation **the provider's page started**. Both sides are TLS under a throw-away authority. A headless Chromium with a new profile
(`browser.py`, over the DevTools protocol on two pipes) runs it with the two hosts on **two sites** (`idp.test`, `forge.test`) and on **one**
(`idp.rig.test`, `forge.rig.test`). A layout passes only if the first page after the password is the home page **showing the person signed
in**, loaded once.

**The hop looks** (RFC 014 Amendment 4, D; `--layout hop`, and part of a plain `run`): planeter on `forge.test`, **another site** on `idp.test`
(a page of links), a password sign-in (no provider). Five looks, in real Chromium, with a request log kept by the TLS front (path as sent, the
`Sec-Fetch-Site` it carried, the cookies it carried and set, whether the answer was the hop page): **(1)** a link from the other site to
`/account`, signed out (one hop, then what a signed-out person sees: the same words as a typed address) and signed in (second tab: the page, signed
in, at the first try, one hop, the hop page setting only `planeter_hop`); **(2)** the address bar is the target's; **(3)** a form open in the
first tab is still accepted after the arrival (IS-99); **(4)** the hop count is one, and `//x.test`, `/\x.test`, `/%2f%2fx.test` and an overlong
path are **not** hopped and the tab stays on planeter; **(5)** a typed address (`Sec-Fetch-Site: none`) is not hopped. It also shows that a second
arrival within ten seconds is not hopped (the `planeter_hop` cookie) and what that arrival meets. It targets `/account` because the gate has no
repository; the same `Strict` session cookie decides it. Chromium only: Firefox and Safari are not measured.

Standard library Python and `openssl`; no package.

## In CI

The `build` job of `.github/workflows/ci.yml`. It adds the throw-away authority to the runner's certificate store and the four names to its
`/etc/hosts`, because planeter reaches the provider with the system's `curl`. **Only on a disposable machine.**

## On your own machine

**Never add the test authority to your own certificate store.** Run planeter in a container instead (rootless Podman); the authority goes
into a throw-away image made from the one you name, and image, container and volumes are removed afterwards:

```sh
python3 tools/browser-gate/gate.py certificates .git-exclude/tmp/browser-gate/run
python3 tools/browser-gate/gate.py run .git-exclude/tmp/browser-gate/run --image <an image of planeter>
```

The browser accepts the certificate by the hash of its key, for that process only, and maps `*.test` to this machine itself.

Exit status: 0 both layouts and the hop looks pass; 1 one failed; 2 the gate could not run.
