# The real sui-id through a running server — Implementation Handoff (v1)

| | |
|---|---|
| Document | **§2 and §3 of `provider-private-ca-and-sui-id-handoff-v1.md`, taken up now that the server starts its sandbox** (its §0 is done, its §1 is answered: an authority added to the system's store is honoured). **Evidence, not contents:** 0.12.0 does not depend on the result. It starts with one small test change. |
| Status | Written 2026-12-04. Supersedes the unfinished sections of the earlier handoff. |
| Basis | `.git-exclude/reviewed/sandbox-follow-ups-review-v1.md`; RFC 014 Amendment 2, part E; ledger ID-10 to ID-13; `crates/planeter-auth/tests/fixtures/sui-id-interop/` (written for 0.92.0); `docs/accounts.md` (the provider part); `docs/container.md`; your `rig/` of the private-authority package. |
| Audience | Dev team. **Heat: one heavy job at a time, through the runner, and none while another build or test is running on the machine. No whole-suite run.** |

## 0. First: a plan that is read once (IS-94)
- One helper per test file: ask the plan again, every 250 ms for at most 5 s, **only while every blocker is `foreign_process` or `processes_uninspected`**; any other blocker, or a plan not clean at the end, fails and prints the whole plan.
- Use it at every assertion that a **read-only plan over the real process table** is clean or may run unattended: `planeter/tests/propose_kill.rs` and `planeter-web/tests/recovery.rs` (list them in your request). Assertions that something **stops** a run are unchanged. No product code.
- `docs/propose.md`, after "…look once": one sentence, that a plan can therefore name a process that was only just ending, and asking again shows whether it stays.
- Evidence: a test of the helper with the injected table (a process there once: passes; another blocker: fails at once), and one CI run of 4 × 20 rounds of the three binaries from a temporary branch.

## 1. The real sui-id, once
- The **newest tagged sui-id** at the time you start (say tag and commit), built **once**, through the runner. 0.96.0 changed behaviour our ledger records (as you noted) and rebuilt its console, so the 0.92.0 rig may need work. **One honest attempt:** if the build or the rig cannot be made to work, stop and say where; the documents' claim then stays as it is.
- planeter as an operator runs it: **the image built from `main`**, with the options of `docs/container.md`, the private authority added to the image's store as `docs/accounts.md` now says. Never touch this machine's trust store.
- Through the running server and a real browser flow (`curl` with a cookie jar is enough), TLS on both sides: (i) a linked account signs in and reaches `/account`; (ii) it makes a token on the tokens page and the token works against the API; (iii) the password page says it does not apply; (iv) the sign-ins page lists the sign-in, and signing out ends it; (v) an unlinked subject is refused with the same page as before.
- **Also observe, and only report:** whether the ID token carries `auth_time`, and what planeter's recency check does with a provider session that is older than 15 minutes if you can make one cheaply (a clock or setting of sui-id's; do not wait for it, and change nothing of planeter).
- **No secret** (client secret, codes, tokens, cookies, keys) in a saved log or file; the throw-away data, containers and images are deleted.

## 2. What gets written
`docs/accounts.md`: the sui-id part says exactly what was run, with the version, or stays as it is. `CHANGELOG.md`: one line. **The ledger, threat model and security review are mine.** If something does not work, report it; fix nothing in the product.

## Non-change scope
No product code; no setting, dependency, pin, version or floor; no edit of STATUS, SCHEDULE, ledgers, RFCs; no tag, no publish; nothing sent to sui-id.

## Required evidence
Commits (hash → what); §0's list of assertions, its test and the rounds' run id; §1: versions, the commands, the five observations with status codes, what you observed of `auth_time`, what was deleted; the heat lines; CI green on the last commit, all jobs; deviations and open questions. Final reply: the review-request path only.
