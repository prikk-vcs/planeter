# The browser gate

**What it shows** (RFC 014 Amendment 3, C): a person signs in through a provider **in a real browser** and sees the signed-in page at the
first try. Every other test signs in with a client that applies none of a browser's cookie rules; that is how a fault went unseen from
0.2.0 to 0.11.0 (IS-95).

A **stand-in provider** (`standin.py`) shows its own password page, which POSTs and answers 303, so that the way back to planeter is a
navigation **the provider's page started**. Both sides are TLS under a throw-away authority. A headless Chromium with a new profile
(`browser.py`, over the DevTools protocol on two pipes) runs it with the two hosts on **two sites** (`idp.test`, `forge.test`) and on **one**
(`idp.rig.test`, `forge.rig.test`). A layout passes only if the first page after the password is the home page **showing the person signed
in**, loaded once.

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

Exit status: 0 both layouts pass; 1 one failed; 2 the gate could not run.
