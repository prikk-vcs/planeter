# A provider sign-in completes in a browser, at the first try (IS-95; RFC 014 Amendment 3) — Implementation Handoff (v1)

| | |
|---|---|
| Document | **Release-blocking for 0.12.0.** With the provider on another site, planeter refuses the redirect that the provider's own page starts: you measured it. It has been so since 0.2.0. |
| Status | Written 2026-12-04. Do before the workspace dependencies. |
| Basis | RFC 014 **Amendment 3** (read it first); your sui-id run and its rig; `planeter-web/src/{cookies,ui,security}.rs`; `.git-exclude/reviewed/sui-id-real-run-review-v1.md`; ledger ID-14. |
| Audience | Dev team. **Heat: CI does the heavy work; locally one heavy job at a time through the runner, waiting for a quiet machine in the same command; no whole-suite run. sui-id is not built again.** |

## 0. First: a server that does not listen says why (IS-98)
Where a test waits for the listening line and the server ends or stays silent without it, the failure prints the exit status and the end of the server's log. Test helpers only; **no retry**.

## 1. The gate, red first (Amendment 3 C)
- A script under `tools/`: a **stand-in provider** whose sign-in is a password page that POSTs and answers 303 (no `form-action` of its own), TLS under a throw-away authority, planeter behind TLS; hosts on **two sites** (`idp.test`, `forge.test`) and on **one** (`*.rig.test`); a real headless Chromium with a throw-away profile; your `chromium.mjs` is the start. It succeeds only if the **first** sign-in ends on the destination page **showing the person signed in** (that first page, not after a reload).
- **Show it failing on the cross-site layout on `main` before the fix.**
- A CI step on Linux runs it. **No new third-party package or action** without bringing it to me. A throw-away authority may be added to the disposable runner's store; **never to this machine's** (locally, in a container as before).

## 2. The fix (Amendment 3 A, B)
- `planeter_oidc_state` is `SameSite=Lax` (still `HttpOnly`, `Secure`). **Every other cookie is unchanged**; a test lists each cookie's attributes.
- A **successful** callback answers `200`, a page of planeter's own: it sets the session cookie, clears the state cookie, **sets no CSRF cookie**, is `Cache-Control: no-store`, moves on with `<meta http-equiv="refresh" content="0; url=…">` to the same destination as today (the fixed list only), and shows one sentence and a link there. No script, no inline style, CSP unchanged.
- Words (follow the glossary and the existing Japanese): title and heading "Signed in"; sentence "You are signed in."; link "Continue".
- Every failure answer of the callback is unchanged.
- Tests: the page for each destination (and the tokens page's "sign in again" returns to the form through it); a destination never comes from the request; both languages; the existing tests that follow the 303 adjusted (list them). Mutations: `Strict` back on the state cookie; the redirect back; a CSRF cookie set on the page — each fails a test (say whether the browser gate or a unit test catches it).

## 3. Observe only (IS-97)
With the same browser: a signed-in person follows a link **from another site** to a private repository of theirs. Report what is sent and what they see. If Firefox is installed, run §1's cross-site case once in it too and report. **Change nothing for either.**

## 4. The documents
- Apply your `accounts-md-proposed.patch`, with the planeter point rewritten: fixed after the run, shown with a stand-in provider in Chromium (and Firefox only if you ran it), **not** with sui-id again; sui-id 0.96.0's stop at the first try stays. Add that a provider session still signed in satisfies "sign in again" without a password.
- `tested_with_claims_ok`: `0.96.0` may be named **only inside that section**, which must carry its limits (a test for each: outside the section, a missing limit, another version). The one "tested with sui-id 0.92.0 …" sentence stays the only such claim.
- `CHANGELOG.md`: your entry becomes the fix, saying since when it was so (0.2.0) and who met it (provider on another site, first sign-in).

## Non-change scope
Session and CSRF cookie attributes, CSP, local password sign-in, the provider protocol (no `prompt`, no `max_age`), settings, dependencies, pins; no edit of STATUS, SCHEDULE, ledgers, RFCs; no tag, no publish; nothing sent to sui-id.

## Required evidence
Commits (hash → what); the gate red on `main` and green after, both layouts, with what was sent and withheld; the CI run ids; the cookie table; tests and mutations; §3's observations; CI green on the last commit, all jobs; heat lines; deviations and open questions. Final reply: the review-request path only.
