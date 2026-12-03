# A provider with a private certificate authority, and the real sui-id through a running server — Implementation Handoff (v1)

| | |
|---|---|
| Document | **The last package before the 0.12.0 candidate** (SCHEDULE D-160, W4; RFC 014 Amendment 2, part E). **Evidence, not contents:** the release does not depend on its result. It starts with three small commits left over from the last review. |
| Status | Assigned 2026-12-03. |
| Basis | `.git-exclude/reviewed/client-words-followup-review-v1.md`; `planeter-core/src/fetch.rs` (the confined `curl`; it binds `/etc/ssl`, `/etc/ca-certificates`, `/etc/pki`); `docs/accounts.md` (the identity-provider part: "No private certificate authority yet … put the authority in the system store", **a sentence nobody has measured**); ledger ID-11 to ID-13 (the in-process test against sui-id 0.92.0); RFC 014 open question 4; the `Dockerfile` and its header (what the sandbox needs in a container). |
| Audience | Dev team. **Heat: one heavy job at a time, through the runner, and none while another build or test is running on the machine** (the last package's logs show the CPU at about 96 °C with other projects' builds beside ours). **No whole-suite run.** |

## 0. First, three commits
1. **Two sentences that are only partly true** (a file over 4 MiB meets a constant): `too_large.body` becomes *"This is too large for this server to show. You can download it, or tell the person who runs this server."* /「これは大きすぎて、このサーバーでは表示できません。ダウンロードするか、このサーバーを運用している人に伝えてください。」; `error.too_large.hint` becomes *"Download it from the content origin, or tell the operator."* /「コンテンツ配信元からダウンロードするか、運用者に伝えてください。」. `docs/glossary.md`'s row changes with it and is marked **Derived**; the assertion in `admission_http.rs` follows; add both keys to the test of the hints that ask nobody to raise a limit.
2. **A server's block cannot pose as the client's lines:** every line **after the first** of a block value (`Msg::block`, and the `(detail)` of `report`) is indented by two spaces. A test with a server `detail` of several lines, one of which imitates a sentence of the client: it arrives indented, with and without `--verbose`.
3. **Two statements to take back:** the CHANGELOG's IS-65 bullet says **"prikk cannot divide work"** and two test comments (`planeter-client/tests/catalog.rs`, `planeter-web/tests/catalog_checks.rs`) cite PK-89 for it. **That was my error: PK-89 is about splitting a `sync seal` batch only.** Remove the claim. And the CHANGELOG headline **"No sentence sends you to ask for what nobody can do"** claims more than is true (IS-85 is open): name what was corrected instead.

## 1. Step one: can a running server reach a provider with a private CA, with no change of code?
**This is the question. Answer it before anything of step two is built.**
- **Never add a test authority to this machine's own trust store.** Use a disposable `podman` container (the project's image, run as the `Dockerfile` header says, or a plain image of the same base with the built binary), or an unprivileged mount namespace. **If neither can run the sandbox, stop and report** what failed.
- The server runs as an operator would run it: `PLANETER_OIDC_ISSUER` on a private address with `PLANETER_OIDC_ALLOW_PRIVATE_ISSUER=on`. **No sui-id yet:** any small HTTPS server that serves a discovery document and a key set under a throw-away CA is enough.
- **Two runs:** (a) the authority **not** in the store: the provider call is refused (record what the person sees and what the log says: is the cause findable by an operator?); (b) the authority added to the store of **the server's environment**, by the distribution's own means (`update-ca-certificates` or its equivalent): discovery and keys are fetched. Record the exact commands.
- **If (b) fails: stop.** Report why. That makes RFC 014 open question 4 the owner's, and nothing is built.

## 2. Step two (only if step one passed): the real sui-id, once
- The **newest tagged sui-id** (say tag and commit), built **once**, through the runner. If the build or the rig cannot be made to work in one honest attempt, stop and say where; the claim in the documents then stays as it is.
- Through the **running server** and a real browser flow (`curl` with a cookie jar is enough), with TLS on both sides: (i) a linked account signs in and reaches `/account`; (ii) **it makes a token on the tokens page** (the 15-minute recent-sign-in rule is met by a provider sign-in) and the token works against the API; (iii) the password page says it does not apply (an account with no local password); (iv) the sign-ins page lists the sign-in, and signing out ends it; (v) an unlinked subject is refused, with the same page as before.
- **No secret** (client secret, codes, tokens, cookies, keys) in a saved log or file; the throw-away data is deleted afterwards.

## 3. What gets written
`docs/accounts.md`: the private-authority sentence says what was **measured** (how, in a container, and with which commands), or that it does not work; the sui-id part says exactly what was run, with the version, or stays as it is. `CHANGELOG.md`: one line. **The ledger, threat model and security review are mine.** No product code changes in §1–§3: if something does not work, report it.

## Non-change scope
No code of the provider sign-in, the fetcher or the sandbox; no new setting; no dependency, pin, version or floor; no change to this machine's trust store; no edit of STATUS, SCHEDULE, ledgers; no tag, no publish.

## Required evidence
Commits (hash → what); for §0 the tests; for §1 the two runs' commands and outputs and the answer in one sentence; for §2 the versions, the five observations with status codes, and what was deleted; the heat lines of the runner; commit tiers' exits; CI green on the last commit, all jobs; deviations and open questions. Final reply: the review-request path only.
