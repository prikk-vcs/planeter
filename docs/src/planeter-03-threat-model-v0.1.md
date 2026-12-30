# planeter — Threat Model

| | |
|---|---|
| Document | planeter Threat Model (security) |
| Version | v0.16.0 (candidate, 2026-12-30 — **the prikk floor is 0.71.0; the server clears the five locks of a failed archive export itself, under strict conditions (C-23p); the recovery reads two harmless warnings of an object container as no problem and refuses a report that names another prikk command (C-23q); what it does not do is RR-30.** *Before:* v0.15.0 (2026-12-28 — **the database file knows its own version: every program that opens it brings it up to date or refuses it, before any write, and says so (C-23n); an open of a current file writes nothing and the account step's quadratic recompute is gone (C-23o; IS-139); RR-29**); v0.14.0 (2026-12-26 — **the prikk floor is 0.70.0: a forged maintainer signature under a retired key's id is prikk's refusal, and planeter's floor is what makes it ours (C-17e, C-20l)**; history prikk set aside is shown, not hidden (C-17f); a tag is a tag (C-17g); RR-28); v0.13.0 (2026-12-16 — **the storage is one interface of whole operations: a check and the act that relies on it are one operation in the engine, on every path (C-23l; IS-118 and IS-119 closed; Amendment 1 of RFC 016)**; a grant is read again once the repository's lease is held (C-23m; IS-130 the one residue); RR-27); v0.12.2 (2026-12-12 — a delivery's previous generation is removed only by a completed install (C-20k, IS-116); a session is opened, and a person's password changed, only for an account still as verified (C-23k, C-22e, IS-117); a failed `COMMIT` rolls back (IS-120 a); RR-26); v0.12.1 (2026-12-08 — a link from another site arrives signed in in a browser that sends the `Sec-Fetch-*` headers (RFC 014 Amendment 4; C-23h, IS-97 and IS-99 closed there, Chromium measured); the first start's rewrite is finished and not forgotten, and does not start without room (C-23i, IS-111); the workspace's one `unsafe` call (C-23j); `serde_json` 1.0.157 for RUSTSEC-2026-0649 and -0650 (IS-113, RR-25)); v0.12 (2026-12-06 — T-23 a person's own access pages and the sessions behind them (RFC 014 step 2); sessions kept as hashes; provider sign-in across sites (the state cookie is `Lax`, the callback answers a page); the sandbox proved before the server listens; repository format 10 and the trust anchor; the prikk floor 0.63.0 and the pinned checksum of its archive; the container options' cost (IS-91); the stated limits IS-96, IS-97, IS-99, IS-101; RR-24; the client's terminal safety (IS-83) and its residual); v0.11 (2026-12-02 — history received under a key a repository has not adopted: prikk 0.60.0 reports it as `received_unadopted[]` with exit 0, and planeter reads it (C-17d, C-20j); the floor is prikk 0.60.0; the development-machine budget is a gate property, not a service one (RFC 010 Amendment 2)); v0.10 (2026-11-28 — T-22 accounts, tokens and the sign-in provider: the operator's account and token commands beside a live server, the account's own log, disabling without deleting, the provider's private-issuer allowance, `email_verified`, session lifetime, local passwords off (RFC 014 step 1); INV-12; RR-22, RR-23; IS-74 and IS-75 under T-9; the throw-away private keys kept out of published packages (T-11)); v0.9 (2026-11-24 — T-21 maintainer keys after creation: the operator's add, the record of where each key came from, the bound of 64 (RFC 013); RR-21; RR-20's wording corrected: keys can now be added and still cannot be removed; v0.8 (2026-11-19 — T-20 delivery: a maintainer's sealed history replaces the project's branch (RFC 008); INV-2 restated for the install; RR-20; v0.7 (2026-11-17 — T-19 the file-by-file review view: hostile file names and contents shown to a reviewer, and the cost of showing them; T-15's accept classification (a failed accept is refused only on evidence, 0.6.0); v0.6 (2026-10-30 — T-18 the client helper and a hostile server; T-11 status: no standing advisory ignore, the OIDC verifier on the aws-lc backend, a per-crate licence exception for the Mozilla root list; RR-17 (the C library in the sign-in path), RR-18 (the container image must run the binary); v0.5 2026-10-27 — the inbound write and review surfaces of RFC 004/005 as built: T-15 hostile proposals, T-16 review abuse and dishonest status, T-17 repository creation from a hostile archive and key trust; INV-10, INV-11; RR-12…RR-16; C-4f for `extract`; no change to T-1…T-14; v0.4 2026-10-17 — release 0.3.0 status lines under T-2, T-6, T-7 and T-9: constant-work sign-in and the auth gate, host-gated raw content, cache directives, the bounded read and auth paths; no new threat or control id; v0.3 2026-09-24 — 0.2.0: OpenID Connect under T-2/C-2a, the trusted-proxy client-IP rule and per-client-IP throttle under RR-11, the first egress-guard caller under T-8; the two residual risks v0.2 added are renumbered RR-10/RR-11 because v0.2 reused the ids RR-6/RR-7 already held by the CI-runner and supply-chain risks; v0.2 2026-09-23 recorded implementation status through 0.1.x under T-2/T-6/T-8; v0.1 2026-09-15 was the review draft) |
| Date | 2026-09-24 (v0.3); 2026-09-23 (v0.2); 2026-09-15 (v0.1) |
| Basis | planeter Requirements v0.1 (PU/NG/CAP/STD/SEC/INT/OPS/BN/UD/OQ) and External Design v0.1 (BD/AC/TX/WEB/API/AUTH/CI/REG/HOOK/PK/FL/CT/OP/GATED); **forge-commons** (the standards frame); prikk reality (2026-09-15 survey, prikk `HEAD f6cbd057`); project rules (a threat model is a first-class release deliverable) |
| ID scheme | `A-` asset · `TB-` trust boundary · `T-` threat · `C-` control · `INV-` security invariant · `RR-` residual risk · `ASSUME-` assumption |
| Not | code, an API, or a dependency-audit report. It states what planeter must defend, against whom, and how — so the design and tests can be checked against it. |

**The essence, in one paragraph.** planeter is the opposite of stikk on the axis that matters most for
security: **it holds authority, faces the network, and serves many mutually-distrusting users.** It
accepts untrusted input from anonymous clients (web requests, pushed prikk artifacts, uploaded files),
it *renders* attacker-controlled content in a privileged web origin, it *runs* attacker-controlled code
in CI, and it *decides* who may read, push and merge. Its two signature dangers follow directly:
(1) **manufactured prikk-verified history** — the forge, or an attacker who owns the forge, producing
repository history that prikk's own `verify` would accept though no legitimate maintainer sealed it; and
(2) **the forge as the internet's highest-value target** — a single network-facing service that, if
breached, exposes every private repository, every credential, and (if it holds one) the key that signs
history. Everything below defends those two, plus the familiar web-service surface (auth, authz, XSS,
SSRF, CI RCE, DoS, supply chain) that a forge inherits by being a forge. The modern landscape adds one
genuinely **new** class — AI *in the loop* (prompt injection through attacker-controlled repository
text, AI-scaled contribution abuse, dependency hallucination), atop an *acceleration* of the classic
attacks — answered by keeping AI outside the trust boundary and treating all content as data, never
instructions (T-13). **The single most important design consequence — that planeter should hold no
history-signing key by default — is derived here (T-1, INV-2), and is this document's answer to the
requirements' OQ-1.**

---

## 1. Assets (A-…)

- **A-HISTORY — the integrity and prikk-verifiability of hosted repository history.** The crown jewel.
  Its value is that a client, offline, can `verify` what planeter served and get the truth. planeter
  must never be *able* to make false history that prikk accepts (SEC-1).
- **A-SIGNING-KEYS — any key that can seal prikk history.** The highest-value secret in the system,
  because it forges A-HISTORY directly. Under this model's recommendation planeter holds **none**
  (INV-2); that absence is itself a primary control.
- **A-AUTHZ — the authorization state** (who may read/push/merge, org/team membership). Corruption
  grants unauthorized access or writes.
- **A-CREDS — user credentials, sessions, tokens, and registered SSH public keys.** A forge is a
  credential honeypot; account takeover is the common path to everything else.
- **A-CONTENT — private repository content and private forge metadata.** Source (which may hold
  committed secrets), private issues, private reviews. Confidentiality.
- **A-HOST — the planeter server(s), database, object storage, and the CI runners.**
- **A-AVAILABILITY — the service itself.** A forge is infrastructure teams depend on; downtime is a real
  cost, and a familiar target for extortion.
- **A-SUPPLY — planeter's own dependency supply chain and the third-party CI-action ecosystem.**

## 2. Trust boundaries (TB-…)

| ID | Boundary | Direction & trust |
|---|---|---|
| **TB-1** | **anonymous internet → planeter** | **Untrusted in.** The public web/API surface; every byte attacker-controllable. |
| **TB-2** | **authenticated user → planeter** | Semi-trusted, *scoped by authorization*. An account may be compromised or its owner malicious; authority is never ambient (default-deny). |
| **TB-3** | **pushed content / uploaded prikk artifacts → planeter** | **Untrusted repository bytes over the network** — brygge's defining boundary, now remote. Parsed by the prikk subprocess and later *rendered* in the web UI. |
| **TB-4** | **planeter → prikk subprocess** | planeter drives prikk; **prikk is the verifier and the source of truth** (BN-2/INT-4). The process boundary is also a *containment* boundary for a prikk parser fault (C-4c). |
| **TB-5** | **CI workflow → runner** | **Untrusted code execution.** The largest RCE surface; a workflow, including one from a fork, is arbitrary code planeter agreed to run. |
| **TB-6** | **planeter → external services** | Outbound: webhooks, OAuth/OIDC providers, repository mirrors, package pulls, import sources. Every user-influenced URL is an SSRF vector (C-8). |
| **TB-7** | **planeter → viewer's browser** | Rendered content crosses into a privileged origin; the XSS boundary (C-6). |
| **TB-8** | **operator ↔ planeter** | Trusted. The operator deploys, configures, and backs up (AC-05); planeter trusts the host and its configuration (ASSUME-1). |
| **TB-9** | **the seal-signing boundary** | Where the maintainer signature on a merge is produced. Under the recommendation it is **client-side, outside planeter** (T-1); its location is the requirements' OQ-1. |

## 3. Threats and controls (T-…, C-…)

### T-1 (Spoofing / Tampering) — manufactured prikk-verified history
The forge, or an attacker who has compromised it, produces repository history that prikk's `verify`
accepts though no legitimate maintainer sealed it. This is the ecosystem-defining failure: a *prikk*
forge exists to offer stronger verifiability than a Git forge, and this threat is that promise broken
(A-HISTORY, A-SIGNING-KEYS).

- **C-1a — authority sits *above* verification and never substitutes for it** (SEC-1). planeter decides
  *who may* push/merge; prikk decides *whether the result verifies*. "Approved on planeter" and
  "verified by prikk" are distinct, both shown (WEB-06). A forge decision never becomes a prikk
  signature.
- **C-1b — planeter holds no history-signing key (the recommended posture, OQ-1 answer).** The seal on a
  merge is produced **client-side by the merging maintainer's own prikk** (TB-9 outside planeter); the
  forge stores and re-verifies it. A total forge compromise then **cannot** manufacture a seal that any
  client's prikk will accept — the worst case is serving unsigned or invalid data, which offline `verify`
  rejects. *This control is the reason to prefer OQ-1 option (a): it removes the catastrophic asset
  (A-SIGNING-KEYS) from the most-attacked component entirely.*
- **C-1c — verification is always re-runnable by the client** (INT-4). A client re-verifies on fetch
  against its own trusted maintainer keys; planeter is never the sole or final verifier. Trust does not
  terminate at the server.
- **C-1d — if server-side signing (OQ-1 option b) is ever enabled, it is contained, not casual.** It is
  **per-repository opt-in**, the key lives in an isolated signer (not the web tier), each use is scoped
  to an authenticated action and audited, and the resulting seal is **attributed to the forge identity,
  not a human** so a reader can tell a forge-sealed merge from a maintainer-sealed one (WEB-06). This
  bounds — but cannot eliminate — the blast radius (RR-2), which is exactly why (b) is never the silent
  default.

> **Usability note (answering OQ-1's real tension).** "Strict verification (a) vs. easy one-click (b)"
> is a *false* dilemma the design can dissolve: prikk separates **planning** a merge (`merge-plan`,
> `merge-evidence` — read-only, no key) from **sealing** it (`merge`/`seal` — needs the key). planeter
> can therefore do all the heavy preparation **server-side** and hand the maintainer's client a
> ready-to-seal plan that their prikk signs in **one action** — approaching (b)'s convenience while
> keeping (a)'s integrity and holding no key. This likely needs a small prikk-side affordance ("seal
> this prepared plan"), tracked as a prikk dependency; the internal design confirms it. The point for
> this threat model: **(a) is not doomed to be unusable, so its integrity advantage is not paid for in
> friction.**

### T-2 (Spoofing / Elevation) — authentication and session attacks
Credential stuffing, password reuse, session hijacking, token theft, OAuth/OIDC misconfiguration, SSH
key confusion — the common road to account takeover (A-CREDS).

- **C-2a — standard, audited auth only** (STD-2): OAuth 2.0 (code + PKCE) / OIDC; Argon2id for any local
  passwords; **TOTP and WebAuthn** second factors, **required for privileged accounts** (SEC-3).
- **C-2b — resist guessing**: rate-limited and lockout-protected authentication (SEC-5).
- **C-2c — session safety** (STD-6): `Secure` + `HttpOnly` + `SameSite` cookies; CSRF tokens for
  cookie-authenticated writes; short-lived, **scoped** tokens for machines, revocable and rotable.

**Status (0.1.x–0.2.0, 2026-09-23/24).** *New inbound flow:* browser sign-in — `POST /login` (TB-1 → TB-2)
creates an opaque random session id stored server-side (SQLite) and returned in an `HttpOnly` +
`SameSite=Strict` + `Secure` cookie; every cookie-authenticated `POST` carries a CSRF double-submit
token compared in constant time; the API accepts the same session cookie or a bearer token through one
principal extractor. *Implemented:* C-2a **partially** — Argon2id for local passwords, SHA-256 +
constant-time compare for scoped tokens, ed25519 SSH keys; **OAuth 2.0 / OIDC implemented 2026-09-24**
(authorization-code flow with PKCE, state one-shot and server-side, nonce-bound ID tokens verified by
`kid` against the provider's JWKS with `jsonwebtoken`'s RustCrypto backend; accounts linked to
`(issuer, subject)` administratively, never auto-provisioned; provider traffic only through C-8 + a
confined `curl`) and **no second factor yet** (RR-10).
C-2b **implemented as a per-account throttle** (5 consecutive failures → 15-minute lock, a correct
password refused while locked) **and a per-client-IP throttle** (20 failures across any accounts; client
IP via the trusted-proxy rules; RR-11). C-2c **implemented** as above; token revocation is by deleting the
stored hash.

**Status (0.3.0, 2026-10-17).** *Corrected:* through 0.2.0 sign-in was **not** indistinguishable between
"no such account" and "wrong password": an unknown or password-less account returned without an Argon2id
verification (≈ 0 ms against ≈ 9 ms), an account-existence timing oracle that this model's wording denied
(IS-31; found by measurement, 2026-10-15). *Implemented in 0.3.0:* every password sign-in performs exactly one
verification (an unknown or password-less account against a dummy hash made at start), so the response and the
work no longer reveal existence (C-2b); password verification, token and session checks run off the async
workers, and password verification is bounded by its own gate (`PLANETER_AUTH_CONCURRENCY`, default
`min(CPUs, 4)`, bounded wait then `503` + `Retry-After`; the refusal is the same for existing and unknown
names and is not counted as a failed attempt) (→ C-9b). *Known limit:* a stored hash made with other Argon2id
parameters than the dummy would cost differently; there is no rehash-on-upgrade yet.

### T-3 (Elevation) — authorization bypass / confused deputy
A user reaches a repository, ref, or action they are not entitled to: insecure direct object references,
missing checks on a code path, a low-scope token performing a high-scope action, privilege escalation
through org/team membership (A-AUTHZ, A-CONTENT).

- **C-3a — default-deny, least-privilege, everywhere** (SEC-5, AUTH-03): per-repository and **per-ref**
  authorization enforced on **every** access path — web, API, and the TX push/fetch endpoints alike —
  not just in the UI.
- **C-3b — scope enforced per endpoint** (STD-3): a token's scope is checked at each API endpoint; a
  read token cannot write, a one-repo token cannot reach another.
- **C-3c — protected refs** (AUTH-03): required review and checks, no force-replace or deletion on
  protected refs, so authorization cannot be sidestepped by rewriting history.

### T-4 (Tampering / DoS / Elevation) — hostile pushed content
A crafted prikk artifact or repository content exploits the prikk subprocess, escapes the server's repo
store via path traversal, or exhausts the host with decompression/delta bombs, pathological object
counts, or deep trees (A-HOST, A-HISTORY). This is brygge's TB-1, arriving over the network from anyone
who can push.

- **C-4a — all pushed bytes are untrusted** (TB-3). No server path assumes well-formed input; malformed
  input is a refusal with a named reason, never undefined behaviour.
- **C-4b — planeter never executes content-provided code.** It does not run repository hooks, filters,
  or scripts carried in pushed content; such content is data, stored, never invoked. **(INV-3.)**
- **C-4c — the prikk subprocess is the parser, and it is confined** (TB-4). planeter drives prikk over
  on-disk repos; a prikk parser fault is contained in a **separate, sandboxed process** (restricted
  user, filesystem and syscall confinement, no ambient credentials), so it cannot become forge-wide
  compromise — the network analogue of brygge's subprocess isolation (RR-3).
- **C-4d — server-declared paths are never write targets.** Repository content names data *inside*
  prikk's model; planeter never uses pushed path strings as server filesystem destinations, and confines
  every repo's storage to its own location.
- **C-4e — bounded, refuse rather than exhaust** (→ T-9): declared ceilings on artifact size, object
  count, path depth, and decompression ratio, per push; a ceiling hit is a clean refusal.

### T-5 (Elevation / RCE) — CI arbitrary code execution
A workflow runs attacker code (especially from a fork), exfiltrates secrets, escapes the runner, or
poisons build outputs; a malicious third-party action does the same through the supply chain
(A-HOST, A-SUPPLY, A-CREDS).

- **C-5a — runners are isolated and disposable** (CI-02, OPS-4): separate hosts from the forge,
  containerized, **ephemeral** (fresh per job), in a different trust domain, reaching planeter only over
  HTTPS with a scoped token.
- **C-5b — untrusted changes get no secrets** (CI-03): secrets are **withheld from fork-originated
  workflows** by default and require maintainer approval to run at all — closing the "pwn request".
- **C-5c — least-privilege job identity**: the job token is short-lived, scoped to that job, and is
  **never a prikk signing key** — CI does not seal history on a maintainer's behalf.
- **C-5d — pin the action supply chain** (T-11): third-party actions pinned by commit digest, not a
  mutable tag; reviewed before adoption.
- **C-5e — bound every job**: time, resource, and log-size limits (→ T-9).

### T-6 (Information disclosure) — XSS via rendered untrusted content
A forge continually renders attacker-controllable input (Markdown, repository files, issue comments,
uploaded assets). Rendering it into the app origin, or serving raw files from it, is account takeover
(A-CREDS, A-CONTENT, TB-7).

- **C-6a — strict CSP, designed in from the start** (STD-6): a bug becomes a non-event, not a takeover.
- **C-6b — sanitize on render**: Markdown/HTML stripped of scripts, handlers, and dangerous URL schemes
  before it reaches the page.
- **C-6c — isolate raw content on a separate origin** (STD-6): raw file views, uploaded attachments,
  avatars, and hosted pages come from a different domain than the application, so a malicious file
  executes in a throwaway origin with no session and no access to the forge DOM.

**Status (0.1.x, 2026-09-23).** *Implemented:* C-6a — a strict CSP on every response (`script-src 'self'`,
`style-src 'self'`, `object-src 'none'`, `frame-ancestors 'none'`, `base-uri 'none'`; no inline script
or style anywhere in the UI, whose one stylesheet is served from the app origin), plus `nosniff`,
`X-Frame-Options`, `Referrer-Policy`; C-6b — `ammonia` sanitization of all Markdown/HTML before it reaches
a page (scripts, handlers, `javascript:`/`data:` URLs stripped; tested); C-6c — raw repository bytes
served only as inert downloads (`Content-Disposition: attachment`, `nosniff`, a `sandbox` CSP) from the
configured isolated content origin, which the UI links to and never inlines.

**Status (0.3.0, 2026-10-17).** C-6c is now **enforced, not only configured** (IS-16): the raw route answers only
on the content origin's host (the `Host` header, or the last `X-Forwarded-Host` only from a trusted proxy) and
answers `404` `raw_elsewhere` elsewhere, decided before any repository lookup; a non-loopback bind whose content
origin has the application's host **refuses to start**, and a loopback bind warns; a port-only difference is not
isolation (cookies ignore ports). *Limits, stated:* the process knows its bound address, not its public name, so a
content origin equal to the application's public name behind a wildcard bind passes the check and isolates
nothing (IS-34); and the content host still answers the application's other routes (host-scoped cookies keep the
session off it). The operator supplies DNS and the proxy; planeter enforces the gate.

### T-7 (Information disclosure) — confidentiality of private content
Private repository content or metadata leaks: an authorization gap (T-3), cross-tenant bleed, secrets
committed *inside* repository history, or content in logs (A-CONTENT).

*Status (0.3.0, 2026-10-17):* the planeter-side caches no longer leak by default — every dynamic response is
`Cache-Control: private, no-cache` with `Vary: Cookie, Authorization` (`no-store` for credential flows), so a
browser or shared cache neither serves a private page to someone else nor skips revalidation (IS-29); API errors
are one fixed-sentence shape that never carries a path, tool output or a repository's existence, and a hidden
repository is byte-identical to an absent one (IS-28). An operator's proxy may override the cache directives.

- **C-7a — access control on every read path** (C-3a); private-by-default where appropriate (SEC-3).
- **C-7b — planeter does not worsen secrets-in-history exposure, and states the risk.** prikk carries
  repository content faithfully, so history may contain committed secrets; planeter's access control is
  the boundary, but it cannot un-leak a secret already committed. planeter states this plainly (as
  brygge does) so operators rotate/scrub **in the repository**; planeter does not silently redact
  (which would corrupt history) (RR-1).
- **C-7c — no sensitive content in logs**: diagnostics name repos, actors, and counts, not private
  content; audit logs (C-12) hold events, not payloads.

### T-8 (Elevation) — SSRF via user-supplied URLs
Webhooks, repository mirroring, avatar-by-URL, OIDC discovery, and import sources all make the *server*
fetch a URL a user chose; without controls, a user turns planeter into a proxy into its own
infrastructure (A-HOST).

- **C-8 — SSRF egress controls on every user-supplied URL** (STD-4/STD-6): block loopback, link-local,
  and private ranges by default, applied uniformly to webhooks, mirrors, imports, and OIDC — widened
  only by deliberate operator allowlist. This is the item most often missed and most damaging.

**Status (0.1.x, 2026-09-23).** *Implemented* as `planeter_core::egress::StdEgressGuard`: HTTPS only
(plain HTTP by explicit opt-in), userinfo refused, the host resolved via the OS resolver and **every**
answer required to be public unicast (loopback, private, CGNAT, link-local incl. `169.254.169.254`,
unspecified/multicast/reserved/documentation, and the IPv6 equivalents including IPv4-mapped and NAT64
forms all refused), returning the **pinned** addresses the caller must connect to and re-check on every
redirect; a private-target opt-in exists for internal webhook receivers. **First caller (2026-09-24): OIDC discovery,
JWKS and token exchange**, through `planeter_core::fetch::CurlFetcher` — the guard's pinned address is
passed to a bubblewrap-confined `curl` (`--resolve`, `--proto =https`, no redirects, byte and time
bounds). Webhooks and mirrors must take the same path — that is the review check for every future
outbound feature.

### T-9 (Denial of service) — resource exhaustion and availability
Enormous repositories and pushes, expensive prikk operations, CI abuse, API hammering, and disk fill —
a normal operating condition as much as an attack (A-AVAILABILITY, A-HOST).

- **C-9a — rate limits and quotas** (STD-3): API rate limits with `429`/`Retry-After`; per-account and
  per-repo quotas; bounded page sizes.
- **C-9b — bounded operations** (C-4e, C-5e): pushes, prikk invocations, and CI jobs are size/time/
  resource-bounded; a ceiling hit is a refusal, not an OOM.
- **C-9c — meter and alert** (OPS-5): disk especially (repos, artifacts and packages only grow); alert
  before exhaustion, not after an outage.

**Status (0.3.0, 2026-10-17).** *Implemented for the read and sign-in paths:* every read-path prikk invocation
goes through a bounded gate (`PLANETER_PRIKK_CONCURRENCY`, `PLANETER_PRIKK_QUEUE_WAIT_SECS`) off the async
workers (IS-4), and password verification through a second, separate gate (IS-24); past the bounded wait the
request is `503` with `Retry-After`, counted, and the rest of the server stays responsive (tested with a full
gate). *Not yet:* C-9a rate limits and quotas, fairness between tenants (IS-25), and C-9c metering.

**Status (main after 0.3.0, 2026-10-18; RFC 011 handoff 1, in the next release).** The sandboxed call is now
`bwrap` as the server's direct child (no `timeout` hop): `--die-with-parent` removes the sandbox when the server
dies (verified by killing a real server mid-call), the wall-time bound is kept by the server (SIGKILL at the
deadline), and the call can carry a **per-call data ceiling** through a `prlimit` prefix (`prlimit` is a
runtime prerequisite probed at start). A call that hits its ceiling is an `unavailable` outcome and never a
verification result. The ceiling is not yet set by anything: memory-weighted admission and the size bounds are
the next handoff, so the open exposure of IS-36 (memory not bounded by the gate; `file` unbounded) remains until
then.

**Status (main after 0.3.0, 2026-10-19; RFC 011 complete, in the next release).** C-9b is now **enforced by memory,
not only by count**: each read is admitted by an estimated cost (a worst-case multiple of the repository's store
size, per verb, measured on the prikk floor) against a byte budget (`PLANETER_PRIKK_MEMORY_BUDGET_MB`; default a
quarter of usable memory, between 256 MiB and 8 GiB), split into a small pool for cheap reads and a large pool
for the rest so cheap reads are never queued behind expensive ones; a read that can never fit is `422 too_large`
at once, one that has to wait too long is `503 busy`; every call also runs under a data ceiling of 1.5 × its
estimate, and a call that hits it is `unavailable`, never a verification result. `file` is bounded (4 MiB) and
raw keeps its cap (25 MiB). Counters record admissions and refusals. *Limits, stated:* estimates are
worst-case multiples that over-reserve (up to ~2× for most verbs, far more for `show`), the cost table must be
re-measured at each prikk re-baseline, and per-tenant fairness and metering (IS-25, C-9c) remain open.

### T-10 (Tampering) — the forge metadata store as a false source of truth
An attacker who corrupts planeter's database or cache makes the *web view* show false history, or tries
to make the forge itself the authority for what history *is* (A-HISTORY).

- **C-10 — prikk is the source of truth; the store is cache + forge-owned data** (INT-4/NG-6). History
  and verification are re-derived from prikk over the hosted `.prikk`; a client re-verifies against its
  own trusted keys (C-1c). A DB compromise can mislead a *rendered page* but **cannot** produce history a
  client's prikk accepts — the integrity of A-HISTORY does not rest on the forge database.

### T-11 (Supply chain) — planeter's own dependencies and the CI-action ecosystem
planeter's crates and the third-party CI actions it runs are attack and audit surface (A-SUPPLY).

- **C-11 — pin, lock, minimize, audit**: exact versions with a committed lockfile; `cargo-deny` /
  `cargo-audit` in CI failing on a new advisory; a minimal, justified dependency set; planeter's own
  crates `forbid(unsafe_code)` outside any isolated FFI; new dependencies get architect review — the
  ecosystem's standing discipline. CI actions pinned by digest (C-5d).
- *Status 2026-10-30 (D-50, IS-54):* **no advisory is ignored** (`deny.toml` and `audit.toml` carry `ignore = []`); the two
  advisories of October (`tokio` `AsyncFd`, `crypto-bigint` timing) were removed by a lock update and by taking the
  RustCrypto curve stack out of the tree: `jsonwebtoken` verifies OIDC ID tokens through **aws-lc-rs** (AWS-LC, C, built
  from source), which also retired the standing `rsa` ignore. A test pins that production code of `planeter-auth` can never
  sign (no `EncodingKey`, no `encode(`), so no private key is ever used by the server. The client helper adds a
  separate dependency set (`ureq`, `rustls`, `webpki-roots`) that the server crates may not depend on (the boundary check
  fails if they do); `webpki-roots` carries the Mozilla root list under `CDLA-Permissive-2.0`, allowed for that crate only.

### T-12 (Repudiation) — who did what
Disputes over who pushed, merged, or changed permissions (A-AUTHZ, A-HISTORY).

- **C-12a — audit log, off-box** (SEC-5, OPS-5): security-relevant events (sign-in, push, merge,
  permission and admin changes) logged durably off the server.
- **C-12b — cryptographic attribution of history is prikk's** — and is *better under OQ-1 (a)*: a
  client-side seal attributes a merge to the **human maintainer's** key; a forge-side seal (b) attributes
  it only to the forge. Non-repudiation of merges is therefore another reason the (a) posture is
  stronger (C-1b/C-1d).

### T-13 (Spoofing / Tampering / Elevation) — the AI-era threat surface
Modern attacks add one genuinely **new** class — an AI *in the loop* — on top of an *acceleration* of
the classic ones. The new class matters because a forge is saturated with attacker-controllable natural
language (repository files, commit messages, issues, review comments, and context files such as
`AGENTS.md`), and AI systems act on natural language (A-CONTENT, A-CREDS, A-HISTORY, A-AVAILABILITY).
Three concrete vectors, and one honest non-vector:

- **Prompt injection / AI-in-the-loop hijack.** An assistant, review bot, or autonomous agent that
  ingests repository content, an issue, or an `AGENTS.md` can be steered by instructions an attacker
  planted in that text — to leak private code, approve a malicious change, or take an authorized action.
- **AI-scaled abuse of the contribution surface.** Machine-generated pull requests and issues at volume
  — plausible-looking "slop", subtly back-doored code, automated vulnerability probing — aimed at
  overwhelming review or slipping a change past a tired maintainer.
- **Dependency hallucination ("slopsquatting").** An AI suggests a package or action name that does not
  exist; an attacker pre-registers it; it enters a build through the registry (REG) or CI (T-5/T-11).
- **The non-vector, stated to avoid hype:** most "AI attacks" on credentials, social engineering, and
  exploit generation are the *classic* threats (T-2, T-5, T-11) made cheaper and faster, not new ones
  (RR-8). They are answered by making the existing controls stronger, not by new machinery.

Controls follow forge-commons' AI verdict (*defer built-in AI; passive, privacy-preserving conventions
only*) — the forge's safety comes from **never being in the instruction-following position**:

- **C-13a — AI stays outside the trust boundary.** planeter builds no AI with **autonomous authority**:
  no AI can push, merge, seal, or change permissions on its own. Any AI assistance is advisory, and the
  authority path (AUTH, TX, the seal) has no AI actor in it. **(INV-9.)**
- **C-13b — content is data, never instructions.** Repository files, issues, comments, and context files
  like `AGENTS.md` are treated as untrusted input to *display or pass through*, never as commands the
  forge (or a forge-hosted integration) obeys. This is the structural defense against prompt injection:
  a system that never takes instructions from content cannot be injected through content. It is the same
  instruction-source discipline this project itself is built on.
- **C-13c — no default egress of private content to AI, no vendor baked in** (forge-commons AI). private
  repository content is never sent to an external AI service without explicit, per-use opt-in; the
  privacy-respecting integration point is the [API](#), where a *user* builds an integration that runs on
  infrastructure they control. The forge does not become the leak.
- **C-13d — AI-scaled abuse is bounded like any abuse.** The untrusted-change controls already required —
  review-required and CI-gated changes with **secrets withheld from forks** (C-3c/C-5b), rate limits and
  new-contributor trust gates (C-9a) — blunt volume; a maintainer is never obligated to review unbounded
  machine output. (The moderation problem federation raises, arriving early via AI.)
- **C-13e — hallucinated dependencies meet the same supply-chain controls.** Registry **immutability +
  scoped publish** (REG-02) and **digest-pinned** dependencies and actions (C-5d/C-11) deny a
  pre-registered phantom package an easy path in; a modern reason those controls are not optional.

### T-14 (Information disclosure) — secrets committed to repositories, at scale
Independent of AI, the most common real-world forge incident is a **secret committed to a repository**
(an API key, a token, a credential). prikk carries repository content faithfully (C-7b), so a committed
secret is exposed to everyone who could read that repository, for as long as it lives in history
(A-CONTENT).

- **C-14a — access control is the boundary; the risk is stated, not silently scrubbed** (C-7b). planeter
  does not redact history (which would corrupt it); it states plainly that history may contain secrets so
  the owner rotates them **in the repository**.
- **C-14b — optional secret scanning, as detection.** planeter may offer to scan pushes and existing
  history for likely secrets and **alert** the author/operator so they rotate promptly — running the scan
  **in-process / self-hosted with no third-party egress** (consistent with C-13c). This is *detection,
  not prevention*: a committed secret is already exposed (RR-9); scanning shortens time-to-rotate, it does
  not un-leak.

---

### T-15 (Tampering / DoS / Elevation) — hostile proposals: the keyless accept (RFC 004 D-3, RFC 005; v0.5)
Anyone permitted to `propose` (default: repository members; optionally any signed-in user, never anonymous) sends
a prikk artifact that the forge **accepts into the repository** (`sync accept`). An accepted patch **cannot be
removed** from a prikk store (PK-41), so the harm is not only exhaustion in the moment but permanent disk growth and
a pending set that every later accept and read must carry (A-HOST, A-HISTORY).

- **C-15a — authorization and bounds before the body.** `Propose` is default-deny; the route is **bearer-only** (a
  browser's session cookie is removed before authentication, so a page on another site cannot propose); the read gate,
  the `propose` check, the recovery flag, the declared length (required) and the size bound are all decided **before a
  byte of the body is read**; the body is streamed to disk and hashed, never held in memory; per-caller rate limits.
- **C-15b — the accept is confined and bounded by measurement.** `bwrap`-direct, the artifact mounted read-only from a
  per-proposal working directory (no whole-directory mounts), a memory ceiling from a **measured** model (10 MiB +
  7.0 × the artifact + 2 KiB × the object bound, ×1.5; ledger PK-69), an object bound (default 5,000) and a wall-time
  deadline (600 s) from the measured one-flush-per-object cost (PK-68), admission against the same byte budget as
  reads, and the repository's **write lease** (one writer; readers never wait).
- **C-15c — nothing is derived from an incomplete run (INV-10).** An intent is journalled before the accept; a
  revision is recorded only from a complete run, in one transaction; a killed, timed-out or ceiling-hit accept leaves
  the repository `needs-recovery` and an open intent, and the same artifact sent again resumes it. Recovery
  clears a flag only on **agreeing witnesses** (the flag's cause is ours, the lease table has only dead holders, no
  foreign prikk process by command line, working directory or open file, `doctor` and `unlock` read strictly), takes
  the write lease, writes each step before taking it, ignores prikk's PID advisory (wrong inside our PID namespace),
  and demands a fresh `verify`; repairs run only for what `doctor` names, from an idempotent allow-list, and only in an
  administrator's run.
- **C-15d — accumulation is accounted.** Per-principal quotas (open proposals, cumulative accepted bytes, revisions per
  proposal) and a repository capacity ceiling that count **every retained artifact and every open intent without a
  revision** (a refused declaration is still disk used); retention with a stated grace and a sweep that never removes an
  artifact an open proposal or intent needs; the accepted artifact is served back only to principals holding `review` or
  `merge-seal`, with the fetch route's rate limits.
- **C-4f — `extract` writes outside every repository.** The destination is a fresh path the driver allocates under a
  per-call working directory outside all repositories (a destination inside one would be taken as content by the next
  `commit --from-worktree`; prikk 0.54.x does not refuse it), mounted alone; the extracted tree is untrusted data that
  the driver never reads.

### T-16 (Tampering / Repudiation / Information disclosure) — review abuse and dishonest status (RFC 005; v0.5)
Comments, decisions and states are shown to people who act on them; an attacker (or a mistake) can make a state look
better than it is, or use the discussion as an abuse channel.

- **C-16a — content and conduct.** Markdown goes through the one sanitizer (T-6); comments are **immutable in the
  database** (triggers refuse any edit but the moderation columns, and every delete), a thread is one level deep and
  inside one proposal; decisions are one current per reviewer per revision with an uneditable history; an
  administrator may **hide** a comment (reason recorded, reversible, logged), and the hidden text leaves the system
  through one function; rate limits per principal per proposal; **no self-approval**.
- **C-16b — a shown state is observed, never asserted (INV-11).** An approval is bound to its revision and a stale one
  counts for nothing; a patch is `Sealed` only when a block that `log` lists for a **published** ref contains it,
  never from `queued`; a proposal is `landed` only by that observation, and **received refs are shown as sightings
  only** (they are last-writer-wins and unverified, PK-67); the pages say what a state does not mean ("Approved here
  … does not merge anything"; "This server does not merge anything itself").

### T-17 (Spoofing / Elevation / DoS) — creating a repository from a hostile archive; trusting a key (RFC 004 D-4; v0.5)
A creator uploads a whole-repository archive. It is arbitrary hostile bytes of up to the bound, and it carries
maintainer public keys the creator may be tricked into trusting: a trusted key makes that signer's history
`prikk-verified` here (T-1).

- **C-17a — two steps, one human decision.** The archive is staged outside every repository and verified in the
  sandbox (nothing kept if it fails); the stage lists the carried keys and refs; the creator **types the whole public key
  of each key they trust, from their own channel — never prefilled, never shown back after a mismatch**; a key not typed
  is not trusted; `no_adopt` lands everything under `remotes/` and says that nothing is verified. The creating principal
  is the one trusting (an administrator of the new repository), and trust is recorded for **exactly the typed keys**.
- **C-17b — all-or-nothing and kill-safe.** A repository is `creating` (invisible, unroutable, holding its name) until
  its last step; any failure, timeout or kill removes it whole, and a start-up sweep removes unfinished repositories and
  unreferenced directories **only inside the repository root, never through a link, never when the store is empty,
  and logging every removal**. Names are lowercase, bounded and **derived-reserved** from the router's own routes;
  repositories per owner and creations per hour are bounded.
- **C-17c — compensating for what prikk does not bound.** prikk ignores every size/object bound for `archive verify`
  and `archive import` (PK-72); the edge size bound (default 100 MiB), a measured memory ceiling (10 MiB + 3.0 ×/6.0 ×
  the archive) and the deadline are the whole protection, and a stage count/byte budget with expiry limits what
  waiting uploads can hold.
- **C-17d — history a repository received under a key it has not adopted is never shown as verified, on any prikk we support (v0.11; ledger PK-96).** prikk 0.58.0 and 0.59.0 failed `verify` for it (`publication-trust`); **0.60.0 reports it as `received_unadopted[]` and exits 0** (design D). planeter reads the array (always present on 0.60.0; absent = empty before): **creation reports a repository with such history *not verified* and refuses an archive no carried key can verify, exactly as before**; the stage and the Verification page list prikk's own sentences apart (at most 20, an exact total, escaped as text), under a heading that says the history is kept apart from the branches and is not verified; the badge stays prikk's verdict. *Tests: the three creation tests unchanged on 0.58.0 and 0.60.0 (real prikk); the saved real 0.58.0 and 0.60.0 documents; the page byte-identical when nothing is received; a damaged trust-policy container is an honest outage, never "verified".*

- **C-17e — the floor is the control for a forged signature under a retired key's id (v0.14.0; ledger PK-114, PK-115).** prikk 0.61.0 to 0.69.0 stored a maintainer signature that names a retired key's id but does not verify, from an altered archive or bundle, and `verify` failed afterwards (GHSA-mpvf-89j5-w9rv); 0.70.0 refuses it before anything is written. planeter takes archives from people on five paths (a creation's dry run and real import, a delivery's fresh stage, the client's `clone` and `fetch`), so **the floor is 0.70.0 in the server (`MIN_PRIKK_VERSION`), the client (`PRIKK_FLOOR`) and the image, and an older prikk is refused at the start naming the version**. **Shown:** the floor tests and the real start with prikk 0.69.0 first on `PATH` (refused). **Not shown:** the forged case itself: it cannot be built from public commands (a changed signature byte fails the container checksum under 0.69.0 and 0.70.0 alike), so the refusal rests on prikk's advisory and its own tests (RR-28 (1)).
- **C-17f — what prikk set aside is shown, with prikk's own words, and changes no verdict (v0.14.0; IS-115 (a)).** History signed by a key that was removed and reached only through branches a trusted key closed is kept by prikk apart (readable, not built on) and the verification passes. The Verification page and the API's `verify` list it (the first 20 items, the total and the branch count; prikk's sentence, a removed key's id, a closed branch's name, object ids), **under the page's own gate (`read`, the same as the history and refs pages)**, and **change neither the badge nor `ok`**; a page with none is the old markup byte for byte. *Shown:* `verify_closed_branch_set_aside.rs` (prikk, core, web); the browser pass of the candidate. *Reading:* a removed key's id is the one item a reader might not otherwise have; it is a public key's short id, not a secret.
- **C-17g — a tag is a tag, and lands under its own name (v0.14.0).** A `tags/…` ref of an archive is shown as a tag on the creation pages, lands as a local tag when its key is trusted and as a received copy when not; the API's fields keep their meaning. No new path adopts anything: `--adopt` is given exactly where it was (creation: only when at least one key was typed whole; delivery: only with the live repository's keys; `clone`: only with a key the person trusted; `fetch`: never).

### T-18 (Spoofing / Information disclosure / DoS) — the client helper against a hostile server or network (RFC 004 D-10; v0.6)
`planeter-client` runs on users' machines and talks to whatever server a user names. A hostile server, a hostile network
or a malicious archive can try to read the user's token, make the program follow it somewhere else, exhaust the user's
memory or disk, or trick the user into trusting a key (A-USER-KEYS, A-TOKEN).

- **C-18a — transport is verified and never downgraded.** https only (a plain address is refused before any connection);
  no `--insecure`; certificate failures are one plain sentence with the next step; `--cacert` *replaces* the trust
  anchors (so a user's private authority cannot be mixed with public ones by accident); redirects are reported and
  never followed (a server cannot bounce the bearer token elsewhere); no cookies exist.
- **C-18b — the token is in no text.** It comes from the environment or a private file (refused if other users can read
  it, on Unix), is sent only as a header, and is absent from every message, log and `--verbose` output (tests grep
  every output of an end-to-end run).
- **C-18c — bounded reads.** Downloads stream through a 64 KiB buffer to a partial file; JSON answers, error bodies and
  uploads have fixed bounds; a body longer or shorter than its length, a slow drip and a huge error body are handled
  with bounded memory and time.
- **C-18d — trust is typed.** The carried maintainer keys are shown whole; the user types each one they trust; there
  is no default "yes", a non-terminal needs `--trust-key`, and `--no-adopt` says that nothing is verified. The
  client holds no key and signs nothing (ENF-2 scans its binary too); it drives the user's own prikk, which verifies.
- **C-18e — a freshness check.** The client records the tips it was shown and refuses a served state that does not
  continue them (a rollback or split view by the server), and says so; it can say *lower number* only once the
  advertisement carries `update_seq` (planned, part 10); a server that withholds the newest state from this client alone
  remains undetectable without a second source (RFC 004 D-8).

### T-19 (Tampering / Spoofing / Information disclosure / DoS) — the file-by-file review view (RFC 005 part 6; v0.7, 0.7.0)
A reviewer asks to see what a revision changes. The forge rebuilds two trees with prikk in the sandbox, compares them and
shows the result. Everything in those trees is chosen by the proposer, who may be a stranger (A-CONTENT, A-REVIEWER-TRUST).
What an attacker wants: markup or script in a page (T-6); a file name or line that **hides or reorders** what the reviewer
reads (bidirectional controls, zero-width characters, control codes, a very long line that pushes a change off screen);
a link in a file that leads somewhere (`javascript:`); a symbolic link that makes the forge read its own files; a pipe or
device that hangs it; a tree or a diff that exhausts memory, disk or time; a view that implies the work is signed or
verified when it is not.

- **C-19a — nothing in a tree is followed or trusted.** The walk uses `lstat` for the type of every entry; a link is read
  as bytes and never opened; only an entry that is a regular file is opened, and re-checked just before; pipes, devices and
  sockets are listed and never opened; depth 64, 10,000 entries per tree, a file read only up to 256 KiB (a larger one is
  compared by a streamed hash). *Tests with a mutation each* (a link followed, a FIFO opened, no depth cap, no entry cap).
- **C-19b — what is shown is made safe twice.** The engine turns every name and line into display-safe text (invalid
  bytes, controls, separators, bidirectional controls and zero-width characters become visible escapes; very long names
  and lines are cut and say so), and the page escapes it again and runs its own second look; the diff text is **text, not
  HTML**, and the sanitizer is not involved. No link on a page comes from file content, and a link target is shown as
  text. *Tests*: markup, `<img onerror>`, a bidirectional override, zero-width and ESC characters, a 2,500-character line,
  a `javascript:` target; mutations remove each of the two escapings and a made-up link.
- **C-19c — bounded cost.** The same admission as any `extract` (the heavy pool at 9.5 × the byte bound + 8 MiB, RFC 011),
  one view at a time per revision (single flight, at most eight waiters, the ninth is refused as busy), a 30 s wall,
  bounded outputs (10,000 files, 5,000 diff lines per file, 2,000 characters per line, 1,024 bytes per name), a
  deterministic bounded diff (no wall-clock-dependent answer), and a cache keyed by content (64 MiB, least recently used
  out); transient failures are never cached. No file name or content reaches a log or a counter (*test*: a canary in the
  built binary's whole log).
- **C-19d — the view says what it is.** Every page says the files are rebuilt from the patches and that nothing is signed;
  a tree rebuilt without a verified checkpoint says the history itself has not been checked; a revision whose declared
  base differs is compared with its real parent and says so. The view shows no signature outcome and changes no state
  (it is read-only: nothing signed, selected, landed or merged — INV-2 stands).
- **C-19e — the same rules as reading the proposal.** The routes are in the authorization table; a hidden repository, an
  unknown proposal, revision or file give one 404, byte for byte. A cached answer needs no memory and is served the same.
- **Residual (RR-19).** A reviewer reads rebuilt files, not signed content: an approval is still an opinion (RR-15); a
  proposer can craft a diff that is hard to read (very long lines are cut and said so; whitespace-only changes are shown as
  changes, not hidden); text in an encoding other than UTF-8 is not shown (the reviewer is told to download it), which
  reads as a limit for some languages, not as a safeguard; the view of a landed proposal after a merge (0.8) will need the
  sealed block, not the claims, and is designed with RFC 008.

### T-20 (Tampering / Elevation / DoS / Repudiation) — delivering history: a repository archive becomes the project's branch (RFC 008; v0.8, 0.8.0)
A maintainer delivers their own sealed history; the forge checks it, replaces the repository by its staged successor and re-creates the open proposals' pending state. It is the only place where **anything a person sends can change what the forge calls the project's history**, so it is the sharpest surface the forge has. What an attacker wants: to make a branch the maintainers never signed the project's branch; to **roll back** or rewrite history; to delete a branch; to exhaust memory, disk, time or the write lease; to leave the forge half-changed; to make the forge sign (INV-2).

- **C-20a — the archive is parsed by prikk, never by the forge, and is checked in a stage first.** The archive is imported (`archive import --adopt`, sandboxed, memory ceiling of the creation cost model) into a **scratch repository that trusts exactly the keys the live repository already trusts** (read from the live repository, never from the archive: a key an archive merely carries changes nothing). prikk itself lands only adopted-key-signed refs as local branches. *(Correction, 2026-12-10, PK-110: prikk 0.51.0 to 0.65.0 also landed a branch whose own states an adopted key signed over history holding a record no adopted key signed; 0.66.0 does not. The forge never relied on prikk's landing: C-20b requires every block's sealer to be adopted.)* Nothing touches the live repository until the rule has passed. *Tests (real prikk, every archive of the measurement against two forge states, the live `.prikk` tree hash identical after every refusal, mutations: the stage trusting the archive's keys, the sealer check removed).*
- **C-20b — the written rule (RFC 008 D-3) over the stage's own output.** `heads/main` local and nothing received; every tip and every block sealed by an adopted key and `verify` with no publication-trust issue; every published ref of the live repository continued (its tip is a block of the staged chain: **no rollback, no divergence, no unrelated history**); no branch deleted; at least one ref changed. The rule is one pure function; the chain reader never uses a fixed limit (a history of 6,000 blocks is read whole; a chain it cannot bound is refused). *Tests: the whole measured table in both forge states as data; a 6,000-block case; mutations.*
- **C-20c — a stolen token cannot move the branch to attacker content.** Delivering needs `MergeSeal` (Maintain) **and a token of full scope**, bearer only (a session cookie is not a credential on these routes); even so, the archive must be **signed by an adopted key** and continue the branch. A stolen token can only deliver history a maintainer's key already signed, as a successor. *A compromised maintainer **key** is out of scope here (RR-20): the delivered history is then validly signed, as with any forge.*
- **C-20d — the install is journaled and recoverable; it never rolls back.** Under the write lease: the rule is re-checked against the live tip, the **intent is written before anything moves**, the directories are exchanged (two renames: a window of tens of microseconds, counted; a kill inside it is recovered), the revision counter is bumped, the open proposals' retained artifacts are accepted again (idempotent), `verify` must pass. A failure after the exchange flags the repository and is **finished** by recovery, never reversed. *Tests: a kill at every step of the engine (child process) and of the real server (SIGKILL, restart, the API consistent), mutations: the intent after the exchange, recovery ignoring `exchanged`.*
- **C-20e — a refusal changes nothing, and says why in words.** Every refusal leaves the live tree byte-identical (tested by tree hash), leaves no directory, and answers with one closed reason and what to do; the maintainer sees the report (what will change, which proposals stay, land, cannot be kept) and **confirms**; no default yes in the client.
- **C-20f — bounded cost.** One delivery in flight per repository, two per person, a staged-archive budget, an archive bound (`PLANETER_IMPORT_MAX_MB`, default 100 MiB, refused at the edge before the body is read), the heavy-pool admission of the creation model (verify 3.0 ×, import 6.0 ×), a deadline, the stage expires after a day; the write lease is held for the confirmation (0.3 s small, seconds with large open proposals); reads never wait for the write lease (tested). *A repository larger than the bound cannot deliver until the operator raises it (said in words).*
- **C-20g — the forge signs nothing.** The delivery module contains no `seal`, `merge`, `branch close`, `--allow-non-fast-forward`, `--yes` or `unsafe` (a source-scan test); the release binary contains no debug failpoint (ENF-2 checks its name); ENF-2 scans both binaries. The history the forge serves after a delivery carries the **maintainer's own signatures**.
- **C-20h — the client is the maintainer's own.** `planeter-client deliver` exports with the maintainer's own prikk into a private scratch (0700/0600) removed on every exit path including a kill; the token is read from the environment or a private file and never printed; https only; the server's text is shown with control characters made visible.
- **C-20i — what a reader sees.** The project's branch is `heads/main` (one constant); landing counts only it; a page that shows who delivered says "signed by a key this repository trusts and checked by prikk" (RFC 008 D-4) and lists the trusted keys; a landed revision's changes are shown from the sealed history, a partly landed one says so.
- **C-20j — the rule counts received history twice (v0.11).** The delivery rule already refused any received ref at its first step (`UnadoptedKey`, no new id); it now **also** refuses when `verify`'s `received_unadopted[]` is non-empty, **even if the received check were bypassed** (a test with `received` empty and the array not: refused, in both forge states). The stage is still made fresh (a copy cannot become the branch: measured on 0.60.0, ledger PK-96), trusts only the live repository's keys, and the archive carries no chain (prikk, 2026-11-28).
- **C-20k — the repository as it was is removed only by a completed delivery (v0.12.2; IS-116).** Until 0.12.2 a second confirmation sent while a first one ran, the delivery's expiry, a failed put-back of the two renames, or a database error at start could remove `previous`, and in the last two cases the only copy. Now one function removes a delivery directory and **refuses one that holds `previous`, or of which it cannot tell**; the completed install is the one exception; a directory is removed only by the caller whose own change of state succeeded; the row is read again under the write lease; a failed put-back changes no state, flags the repository and is finished by the next start; **an error reading a store is never read as "there is nothing there"**. *Tests: `delivery_stale.rs`.*
- **C-20l — the delivery's stage is unchanged and the floor covers it (v0.14.0).** A delivery's fresh stage trusts exactly what the live repository trusts, never a key the archive carries (C-20a, C-20b); under prikk 0.70.0 the archive is also refused before the first write if it holds a forged signature under a retired key's id (C-17e). `archive import --adopt` now lands a tag already held as itself and writes no `remotes/…` pointer for what is held (`already_here`). A fresh stage holds one more empty file (`.prikk/import/journal`); nothing compares it.
- **Residual (RR-20).** A compromised or malicious **maintainer key** can deliver anything it signs that continues the branch, and the forge can neither detect nor revoke it (**key rotation and revocation are not built**; the repository's trusted keys are the creator's). A delivery re-sends the **whole history** (no delta form, PK-36) and is bounded by the archive limit. The window of two renames returns a 503 for a repository request for tens of microseconds. A clone made before a delivery receives the new tip as a received copy and its own branches are never touched (documented, RFC 008 D-10). A stacked proposal loses its changes view when the proposal it was built on lands (a limit of what prikk can show, IS-63).

### T-21 (Tampering / Elevation / Repudiation / Spoofing) — changing who a repository trusts: adding a maintainer key after creation (RFC 013; v0.9, 0.9.0)
Keys are the root of every delivery (RFC 008 D-2: the stage trusts exactly the live repository's adopted keys), so changing them is the most sensitive act on a repository. What an attacker wants: to **add a key** they hold so that they can deliver; to make the page **claim a false origin** for a key (so that a reader believes a key was there from the start, or was added by someone it was not); to **remove** a key and so break the repository's own checks; to exhaust cost with very many keys; to make the forge hold or use a key. The 0.9.0 surface is deliberately one door, and it is not on the network.

- **C-21a — there is no network path that adds a key.** The only way after creation is `planeter operator key add`, a command that **needs the server's data and the server stopped**: it takes the server's own process lock (`{db}.lock`), so beside a live server it exits 3 and changes nothing; it opens no route, no socket and no new API. A stolen token, a session, a proposal or a delivery cannot add a key (a delivery cannot carry one: the stage trusts only the live keys, and a key an archive merely carries changes nothing, RFC 008 D-2). *Tests: the real server holding the lock (exit 3, nothing changed); the delivery signed by an untrusted key refused before the add and accepted after (real server, real prikk).*
- **C-21b — planeter never removes a key.** No code path calls `prikk trust maintainer remove`; no page or message says retired, revoked, expired or rotated (the one fixed phrase "Keys cannot be removed yet" states the limit). *Tests: a source scan over every crate and tool (the operator module included) and a test over the driver's exact trust methods, each with a shown mutation; a word test over both catalogs and the rendered pages.* Why (ledger PK-90, PK-91, measured on prikk 0.58.0): removing any key that signed anything makes `verify` fail for everything it signed.
- **C-21c — the key id is derived, not trusted.** prikk 0.58.0 accepts any well-formed id for any key and lists a wrong one as a second entry for the same key (PK-93). The operator command and creation require `ed25519-` + the first 16 characters of the public key and refuse a mismatch (creation: as an archive "not internally consistent", nothing staged). *Tests: both, with the mutation of the creation check.*
- **C-21d — the page never claims more than was recorded.** The list of trusted keys is prikk's (the truth); planeter's `repo_key_events` table (first record wins, no delete, no "retired") says only how each came. A key prikk lists and the table lacks reads "Source not recorded". A repository with no record at all never has a key "completed" as the operator's: the command's completion of an interrupted add happens only where rows already exist (found by the architect's review, fixed with a failing test first). The existing repositories are recorded by a background pass that **never changes a repository**, skips a flagged one, and says "recorded on {date}" for what it found. *Tests: the table and the reader (four sources, a row without a key ignored, 64 keys); the three states of the operator command; the real-server pass killed in the middle and restarted; the upgrade from a real 0.8.0 data directory (T7).*
- **C-21e — the operator's act is never silent, and its text is text.** The reason (1–200 characters, one line) is shown to everyone who can see the repository and in the JSON, **as text, never markup**; disguising characters (a bidirectional override, a zero-width character) are shown as visible escapes. *Tests: a hostile reason (`<script>` and U+202E) on both pages in both languages; the structural rules over every state.*
- **C-21f — a kill is finished, not guessed.** The command holds the repository's write lease whose record is the intent, writes the older keys' record before the add (so a kill between the add and the record cannot let the start-up pass label the new key "creation"), verifies after the add (a failure flags the repository and says the add cannot be undone), and a re-run completes or says the key is already trusted. *Tests: a SIGKILL at each of five failpoints with the real server's recovery and the re-run; a release-binary kill at a chosen time (T7); mutations (lock, lease, verify, record, bound, older-keys record).* The failpoints are in debug builds only: the ENF-2 script fails if the release `planeter` contains `PLANETER_FAILPOINT` or `operator_after_`.
- **C-21g — bounded cost.** At most **64** trusted keys by every path (creation, the command), measured (PK-92: `verify` 10 ms at 65 keys, 553 ms at 1,025; the repository's archive grows with the square of the adds, 70 KB at 65 keys and 13.8 MB at 1,025 until `prikk compact --trust-policy`). The pass runs one repository at a time through the prikk gate, after the server listens; 1,000 tiny repositories took 8.5 s and no reader saw a non-200 (T7; larger repositories not measured).
- **C-21h — the forge signs nothing and holds no key.** Unchanged (INV-2, ENF-2); the operator's command adds a *public* key to prikk's trust list and signs nothing.
- **Residual (RR-21).** The operator can add any key to any repository, with a reason of their choosing (they already control the host: ASSUME-1); the defences are visibility (the page shows who added each key, when, and why), not prevention. A maintainer who asks the operator to add a key must give them the right one: a wrong fingerprint is a wrong key, and the page shows it but cannot say it is wrong. Because keys cannot be removed, **a key added by mistake or by an operator who should not have is trusted for the repository's whole life**, and each addition uses one of 64 slots for good. A key recorded "by the operator" for one that was in fact added earlier with prikk is the operator's assertion in the reason (documented in `docs/keys.md`). A reader whose browser or terminal renders a hostile reason can still be misled by what the escapes leave visible (text, not markup).

### T-22 (Spoofing / Elevation / Repudiation / Information disclosure) — accounts, tokens and the sign-in provider (RFC 014 step 1; v0.10, 0.10.0)
Accounts are who may do what; tokens are the machine's way in; the provider is whoever vouches for a person. What an attacker wants: to **create or take over an account** (a weak or guessed password, a handle that looks like another, a provider identity linked to the wrong account); to **keep access after an account is stopped** (a token, a session or a sign-in that survives); to **learn which accounts exist or are disabled** (a different answer to a right password); to **read or steal a token** (shown twice, kept in clear, put on a command line); to make the provider path **reach inside** (an issuer on a private address, a redirect, an endpoint on another host); to **forge the account's own log** or put a secret in it; to **half-do** an act (a kill between the account and its event). The 0.10.0 surface is deliberately **one door, and it is not on the network**: the operator's commands. There is no page where a person makes an account, a token or a password (step 2).

- **C-22a — no network path creates, changes or stops an account or a token.** `planeter operator account …` and `token …` are for **whoever has a shell on the server** (ASSUME-1); they open no route and no socket. They run **beside the live server** (an account is a row, not a repository) and the server looks at accounts, sign-ins and tokens **at every request**, so an act is felt at the next one. Exit codes: 0 done, 1 refused with nothing changed, 2 the command line, 5 files or the database (a database busy for more than 5 s says so). *Tests and evidence: the operator suites in `planeter`'s tests; T7 of the candidate (accounts beside the running server and with it stopped; a token made while it was stopped accepted at its first request).*
- **C-22b — passwords are never typed where they can be read.** Never an argument, never an environment variable: typed without echo, twice, or one line from a file descriptor. 12 to 128 characters after NFKC normalisation, not the handle, not one of 1,197 common passwords; no rules about capitals. Argon2id only; **there is no reset by email and no email is used to find, link or merge anyone**. A password is not echoed back in any message. *Tests: `password_rule.rs`, `password_input.rs`, the operator's refusals in both languages; the mutation of the common-password list.*
- **C-22c — a handle is one thing.** New handles: lower-case ASCII, 1–39, no `..`, not a word the server uses for its own pages, **unique without regard to case among accounts, organizations and repository owners, never changed, never reused**. Existing accounts that differ only by case **keep working and are not renamed**; the server says so once at start and `account list --check` names them. *Tests: the rule's table; the real upgrade from a 0.9.0 data directory (T7: three accounts, two colliding).*
- **C-22d — a token is shown once and is only a hash.** Printed once, on **one line of standard output and nothing else there**, or written to a **new file made exclusively with mode 0600** (never overwritten); only its hash is kept; its public id **cannot be presented as a token**. **There is no token without an end** (1–365 days, default 90), a **scope** (`read-only`, `write`, `full`) and optionally a **list of repositories**, **all enforced** on every request (a `write` token cannot deliver; a repository-limited token reaches nothing else); at most a fixed number of live tokens per account. Tokens made before 0.10.0 keep working, are named "(created before 0.10.0)", and **are not given an end by this release** (RR-22). *Tests: `account_tokens.rs`, `tokens.rs`, `operator_token.rs`; T7 (the 0600 file, the second `--out` refused, the 0.9.0 token accepted).*
- **C-22e — disabled means refused on every path, at the next request, and says nothing extra.** `account disable` ends the account's sign-ins and refuses its tokens, password, provider sign-in, session, SSH key and deploy key **at the next request**; nothing is deleted (its repositories, proposals and comments stay); `enable` brings the tokens back and **not the sign-ins that ended**, and it **ends any session the account still holds** (v0.12.2). A disable made while a sign-in is in progress leaves no session (C-23k). The correct password of a disabled account answers **`401` with the same page, byte for byte, as a wrong password and as an unknown account** (no existence or state oracle on the password path), and sets no session; only a person who **signed in through the provider and was verified there** is told plainly that the account is disabled (they proved who they are). *Tests: `disabled.rs::every_path_works_before_and_is_refused_after_disable_and_works_again_after_enable` (all six paths, in process); T7 (four of the six through the real server; the running server has no SSH or deploy-key entry, so those two are shown in process only: said, not hidden).*
- **C-22f — the account's own log says only what happened, in the reader's language, and holds no secret.** Events are **typed facts**, not prose; **one function renders them**, in each language, with a plain fallback sentence when a stored fact cannot be read; **no token, hash, address or password** is ever stored in one; the operator-supplied text (a reason, a token's name, a display name) is **text, never markup** and bounded; a name that holds a character that cannot be shown (a line break) is refused. The **event is written in the same transaction as the act**. *Tests: `account_events.rs`, the document test `accounts_doc.rs`; **300 random SIGKILLs** of the account and token commands left every database consistent (no event without its act; no act without its event; `PRAGMA integrity_check` ok; T7). The account commands have no failpoints because each is one transaction.*
- **C-22g — the provider path cannot be made to reach inside.** `PLANETER_OIDC_ALLOW_PRIVATE_ISSUER=on` allows **the issuer's host and its port (that one authority) and nothing else on that machine**; https only; every endpoint the provider names must be on that authority; **the address checked is the address connected to** (pinned); **no redirects**; every other address is judged as before (C-8). The confined `curl` is unchanged. The setting without a provider refuses the start. *Tests: `oidc_private_provider.rs` (a TLS stand-in with a private authority, the real `curl` and EdDSA verification), `provider_env.rs`; T7 through the running server.*
- **C-22h — what the provider says is only as much as is used.** The ID token is verified (signature by `kid`, issuer, audience, expiry, nonce); **`email` is returned by the provider layer only when `email_verified` is exactly `true`** (the text "true", a number, absent: dropped there, not left to the caller), and **nothing stores or uses an email**; no `name`, no `preferred_username`, **no userinfo**; planeter sends **no `prompt` and no `max_age`**; a provider identity is linked to an account only by the operator (`link-oidc`), **never automatically, never by email**. *Tests: the five `email_verified` cases with a mutation (3 of 5 fail); `provider_held.rs` (a hostile provider's volunteered email leaves the account row byte-identical).*
- **C-22i — a session has a stated life.** `PLANETER_SESSION_HOURS` (1–720, **default 168 = the seven days it always was**; a wrong value refuses the start with a sentence); a sign-in made before a change keeps the length it was made with. **`PLANETER_LOCAL_PASSWORDS=off`** (needs a provider, or refuses the start): every account is treated as having no password, **three byte-identical answers**, a dummy verification, **hashes kept untouched**, sessions and tokens unaffected; back to `on` restores. *Tests: `session_lifetime.rs`, `local_passwords.rs`; T7 (the hash byte-identical after a run with `off`).*
- **C-22j — the upgrade is idempotent and touches nothing it does not name.** One new table (`account_events`), new columns on `accounts` and `tokens`, two unique indexes; **old columns byte-identical** (T7 on a real 0.9.0 database); a second start changes nothing.
- **C-22k — the forge signs nothing and holds no key.** Unchanged (INV-2, ENF-2); no account or token command touches a repository, a key or prikk.
- **Residual (RR-22, RR-23).** See below.

### T-23 (Spoofing / Elevation / Repudiation / Information disclosure / Tampering) — a person's own access pages, the sessions behind them, and what 0.12.0 changes underneath (RFC 014 step 2; v0.12, 0.12.0)
A person can now, in a browser, make and revoke their own tokens, change their password, see and end their own sign-ins, and read their own log. What an attacker wants: to **use a stolen session or token to make a durable way in** (a new token, a new password) or to **lock the person out**; to **learn a session's value from the database file** (a copy of it, a backup); to **drive the pages with a token** (a leaked token turned into account control); to **end or read another person's sign-in** by guessing a handle; to **read a token from a cache, a referrer or a log**; to **make the pages a password-guessing oracle**; to **hold on to access after the person has left** (a sign-in that outlives a password change).

- **C-23a — only a browser sign-in opens the pages; no token does, and there is no API for them.** Every account route answers a token's request with the page "Not for a token" and no state change; the five answers for every route and every caller are one test (`account_pages.rs::the_five_answers_for_every_account_route_and_every_caller`). A stolen token reaches what its scope allows on repositories and **never the account**: it cannot make another token, change the password, or end a sign-in.
- **C-23b — making a token needs a recent sign-in.** The sign-in must be within the last **15 minutes** (`RECENT_SIGN_IN_SECS`), else the page offers "Sign in again" and makes nothing. A stolen *old* session cannot make a durable token. **Limit (IS-96):** with a sign-in provider, "sign in again" can be answered silently by the provider's live session, so it shows a recent *planeter* sign-in, not a fresh proof of the person; planeter sends no `max_age` and reads no `auth_time` (sui-id 0.96.0 offers both). A person at an unlocked, signed-in browser can still make a token.
- **C-23c — a token is shown once, in the answer that made it, and nowhere else.** It appears in the post that made it (a box to select), is stored as a hash, is never put on a list, a log, a redirect or a page that can be reloaded, and sending the form again is refused (the name is used). `tokens_page.rs::a_token_is_shown_in_the_post_that_made_it_and_nowhere_else`. A token has a name (unique among the account's live tokens), a scope and an end of 1 to 365 days; at most a stated number are alive; **ten uses of the form an hour**, a refused use counted.
- **C-23d — a password change ends the other sign-ins and keeps this one; tokens stay.** The form needs the **current** password; ten uses an hour; **a wrong current password does not count toward the sign-in throttle** (the page is not a second place to guess a password at a lower price: it needs a signed-in browser first, and has its own hourly limit). The new password is refused if it is the handle or one of the most common passwords (as at creation). **Tokens stay on purpose**: a token is a machine's way in; the person ends one by hand, and the notes say so. A person who changes their password because a *token* leaked must also revoke it.
- **C-23e — a person sees and ends only their own sign-ins, by a handle that means nothing alone.** The sign-ins page lists the account's live sessions (at most 50: the 51st ends the oldest); each is named by a handle that is **not** the cookie's value and is looked up **within the account**: a handle of another account answers as an unknown one. Nothing about a browser, an address or a place is kept (the page says so).
- **C-23f — sessions are kept as hashes.** The database holds a hash of each session, not the cookie's value: a copy of the file or a backup does not hold a usable sign-in, and the first start of 0.12.0 **drops the old table** (everybody signs in once more; the start says how many ended) and rewrites the file so that no id of the old table is left in any page of it (`schema_migration.rs::no_id_of_the_old_table_is_left_in_any_file_after_the_first_start`). *Residual:* the rewrite (`VACUUM`) needs room to work on a copy: **advice to operators is free disk of at least the size of the database, twice to be safe** (SQLite's rule; the first start prints no line about the rewrite and its peak was not measured: IS-111); **if it cannot finish, my reading is that the old table is already dropped (no old cookie works) but its bytes may stay in the file's free pages until a later rewrite**, so a copy of the file taken in between could still hold old, dead cookie values (*a reading of the design in 0.12.0; **closed and measured in 0.12.1: C-23i***). **The upgrade from 0.11.0 was run on a copy on 2026-12-07: every table kept its rows, the old cookie was refused, nothing but the sessions table changed.** The operator stops the old server before any command of the new version (RFC 014 Amendment 2). **Going back:** an older planeter started on the upgraded file finds its own table empty (nobody is signed in) and the newer one drops what the older made; no account, token or event is touched (RELEASING).
- **C-23g — the pages say nothing that is not the person's own, and are never cached or passed on.** Every response under `/account`, whatever produced it, is `Cache-Control: no-store` and `Referrer-Policy: no-referrer`, decided by the path alone (`headers.rs`, outermost layer), so a route added later is covered; the log page lists only the person's own newest 50 events (`log_page.rs`), words only, no secret and no address (C-22f).
- **C-23h — a link from another site arrives signed out, and a state cookie crosses sites only where it must (IS-95, IS-97, IS-99).** The session and CSRF cookies stay `SameSite=Strict`, so another site cannot make the browser act as the person. `planeter_oidc_state` alone is `Lax`, so the provider's redirect back is matched to the request that began it; a successful callback answers a `200`, `no-store` page of planeter's own with a `<meta http-equiv="refresh">` to the page the person wanted, so the first request that carries the session cookie is one planeter started (*seen in a real headless Chrome by `tools/browser-gate`; CI red before the fix, run 47276166765*). **Stated limits:** a link from another site arrives signed out and **reload does not help** (IS-97); a request without the CSRF cookie is given a new one, so a form open in another tab is then refused and a reload mends it (IS-99). Both fail closed. **0.12.1 (RFC 014 Amendment 4):** a cross-site *navigation* (`GET`/`HEAD`, `Sec-Fetch-Site: cross-site`, `-Mode: navigate`, `-Dest: document`, the application host, a page and not `/api`, the callback, `/static/` or `/raw/`) is answered **before any route runs** with one content-free page (`200`, `no-store`, `no-referrer`, no script) that goes on to the *same path and query* by `<meta refresh>` and a link; the next request is planeter's own, so it carries the `Strict` cookies and the person arrives signed in, and **no CSRF or session cookie is set or cleared on the hop** (IS-99 ends for browsers that send the headers). The page says nothing about the target (the same for a private repository, a public one and none), reads no session or store, and repeats **only a path on this host**: a target that does not begin with one `/`, whose second character is `/` or `\` (raw or percent-encoded), that holds a control character (raw or encoded) or a non-ASCII byte, or is over 2,048 bytes is **not hopped** (*test*: `hop.rs`; *mutation*: with the path rule removed the real Chromium left planeter for `x.test`). One cookie, `planeter_hop` (`Lax`, `HttpOnly`, `Secure`, ten seconds, a fixed value, no data), keeps a browser that misjudges the refresh from looping. **Limits, stated in the notes:** a second link from another site within ten seconds is not hopped (a private page answers as signed out, and the arrival sets a new CSRF cookie: IS-97 and IS-99 for those ten seconds); **measured in Chromium 158 only** (Firefox and Safari not measured); a browser that sends no `Sec-Fetch-*` headers (Safari before 16.4) is never hopped and arrives signed out as in 0.12.0. All fail closed.
- **C-23i — the first start's rewrite is finished, not forgotten, and does not start without room (IS-111).** In the transaction that drops the old `sessions` table a marker table (`pending_rewrite`) is written; it is dropped only after `VACUUM` **and** a truncating checkpoint that was not busy have both succeeded; **every server start that finds it rewrites again** (only the server's constructor rewrites: the others leave the marker). Before the drop, and before a retry, the room is checked: **2 × (the file and its `-wal`) and a sixteenth more** on the database's filesystem (SQLite: `VACUUM` may need twice the file; measured here 2.02×), and the file's size on the SQLite temporary directory's filesystem when that is another; if short, one sentence with the numbers, **exit 1, nothing dropped or changed**. One line at the begin and one at the end (sizes, seconds), in English and Japanese. *Test and look:* `first_start_rewrite.rs`; `tools/rewrite-look` on the real debug server in a small tmpfs in CI (refused, roomy, killed, failed, short; each searches the file, the `-wal` and the log for the old cookie value). **Residual:** between the drop and a finished rewrite the file's free pages still hold the old, dead values, so a copy of the file taken in that window (a killed or failed rewrite, a start refused for room) could hold them; a filesystem that cannot be asked is taken to have room, and the rewrite then fails as it always could, safely (SQLite rolls it back, the marker stays); **a database of gigabytes was not tried** (the shape was measured on 200 MiB).
- **C-23j — the workspace has one `unsafe` call, to ask a filesystem for its free room.** `planeter-store/src/space.rs`, `libc::statvfs`, one block with its `SAFETY:` reasoning, the `allow` on that function, the crate root `deny(unsafe_code)`; `tests/unsafe_scan.rs` fails the build if `unsafe` opens anywhere else under `crates/*/src` or if any other crate root loses `#![forbid(unsafe_code)]`. The call reads a plain-data structure the kernel fills in, takes a path the program already holds, and runs only at the first start of a database that needs the rewrite. `libc` is a direct dependency of `planeter-store` on Unix and was already in the tree (the lock gained one edge, no crate).
- **C-23k — a check and the act that relies on it are one act (v0.12.2; IS-117).** A password was verified and the session opened in a second, unconditional step, so someone who knew an old password and signed in repeatedly was usually inside the gap when it was changed. Now verification yields a **proof** that only `planeter-auth` can make (the account and the stored hash verified against); the session is inserted **in the transaction that checks** the account is active and the hash is still that one; a provider sign-in checks the account is active there too; a person's own password change and the rehash write only over the verified hash. The server has no way to open a session without a proof (a source test holds it). **The same shape is the rule for new writes:** verify, then act conditionally on what was verified. *Tests: `stale_sign_in.rs`, `oidc.rs`, `account_own_changes.rs`.*
- **C-23l — every check and the act that relies on it are one operation, in the engine (v0.13.0; IS-118, IS-119; RFC 016 Amendment 1 R-1, R-2, R-4).** C-23k made it so for the sign-in; 0.13.0 makes it the rule for **every write the server makes**. All persistence is a trait of whole operations (`planeter-store`, `planeter-auth`'s `AccountOps`) implemented once, by `planeter-store-sqlite`; a limit (the owner's places, a stage's and a delivery's limits, a proposal's quotas, the hourly token count, "an administrator is never the last one removed"), a state (a revision is not recorded on a closed or landed proposal; a decision is not recorded after the close; a token is not made from a sign-in that has ended) and a uniqueness (names, handles) is decided **in the transaction that writes**, by a conditional statement whose row count is the answer, not by a read before it. A racing loser is told (`Conflict(Rule)`, a closed answer), never a server error; an integer that does not fit is `Invalid`, never a wrapped number; a handle is compared by one key made in Rust and equal to SQL's `lower()` (shown for every Unicode scalar). *Tests: the conformance suites (`planeter_store::conformance`, `planeter_auth::conformance`; 83 tests; 8 racers, 50 rounds, on one handle and on two handles of one file), each with a **planted race** that turns the suite red (logs kept in the packages); `handle_fold.rs`; the layering test (21).*
- **C-23m — a person's authority is read again once the repository's lease is held (v0.13.0; IS-130).** A push, an export, a delivery's confirmation and the administrator's recovery wait for the repository's lease; a grant revoked in the wait is read again when the lease is held and the person is refused as at the door (`Rechecked(Denied)`, the same sentence as the door's). An act with no person (start-up, `auto`) passes none. *Tests: `a_push_whose_grant_is_revoked_while_it_waits_for_the_lease_…`, `an_export_whose_grant_…`, `a_confirmation_whose_grant_…`, `a_run_whose_administrator_is_revoked_…` (each red on a shim that accepts the argument and ignores it). **Residue (IS-130):** a person who held write at the door and lost it before the lease can still push to someone else's open proposal (the door's `can_write` is not asked again, only the grant); narrow, and the push joins a proposal held for review and merges nothing.*
- **C-23n — the database refuses what it does not know, before it writes (v0.15.0; RFC 016 Amendment 2 M-1 to M-4, M-8).** Every program that opens the file (the server, `operator key add`, `operator account …`, `operator token …`) reads the schema version of the file **without the write lock**; a record **above** the program's version, or one that is **damaged** (another shape, a gap, a name the program does not know, a value of another form), is refused **before the first write**, never repaired and never opened read-only. **The only text of the file that is printed is `applied_by`, and it is validated to letters, digits, `.`, `-`, `+` (40 at most) first**: a hostile or damaged file cannot put a control character or a long line on an operator's terminal. A migration that is pending runs **in one transaction that takes the write lock first, reads the version again inside it and records itself**: two programs make one migration, and a loser is told in a sentence (`Busy`), never the engine's error. **No route, request, header, form field, token or person's input reaches an open or a migration**: the callers are `Stores::open_server` at start and the three operator command openers, each behind `Path::is_file()` (a command refuses a missing database and makes none). *Held by:* `migrations.rs` (`a_damaged_record_is_refused_never_repaired_and_never_printed`, `a_too_new_file_with_a_hostile_applied_by_is_damaged_not_too_new`, `a_file_at_a_version_this_program_does_not_know_is_refused_before_a_byte_is_written`, `an_open_that_cannot_get_the_write_lock_is_busy_and_writes_nothing`, `two_opens_of_one_old_file_make_one_migration`, `a_failure_inside_the_baseline_leaves_the_file_as_it_was_and_the_next_open_completes_it`); the release-build look (six attempts on a newer file, the file's hash, size and log equal after each).
- **C-23o — an open of a current file writes nothing, and the handle rule is made once (v0.15.0; IS-139).** The baseline migration is the schema and the data steps of 0.14.0 **moved, in one order, once**; the one statement that changed, the flag that marks accounts whose handle differs only by case, is **one grouped pass that writes only the rows whose flag is wrong and runs before the unique index** (`accounts_handle_key`, which decides who can claim a handle). The creation path cannot make a collision (`handle_taken` compares the stored key; `handle_key()` is the ASCII lower case, as SQLite's `lower()`). **A file with keyless account rows beside that index is refused whole and left unchanged.** An open of a current file writes **0 bytes** to the file and to the write-ahead log (0.10.0 to 0.14.0 wrote 16,512 B at a server start and 4,152 B at an `account` command, and spent time that grew with the square of the number of accounts: 974.8 s at 100,000). *Held by:* the Rust corpus (eighteen real dumps from 0.1.0 to 0.14.0 and two labelled variants land on the fresh fingerprint plus one table; a second open of any kind writes 0 bytes), `keyless_rows_beside_the_index_are_refused_whole_and_the_file_is_unchanged`, `a_flagged_pair_is_left_alone_and_counted`, the release-build corpus run, the start-time run (0.1 s).
- **C-23p — the server removes the five lock files of an export that failed, and nothing else (v0.16.0; IS-144, D-258, D-262, D-264).** prikk holds five lock files while `archive export` reads the repository, and a kill inside that window leaves them for good (0.70.0 and 0.71.0 alike; a later download is refused, the next proposal fails and flags the repository, the recovery's plan refuses four of the five kinds). **The server clears them itself, by prikk's own `unlock --lock <path> --force`, in two places and under all of these conditions or not at all:** (1) **its own `archive export` call just ended without success, or a dead holder record of an `archive export` is found at its start** (never for a success, a bundle export, a `sync have`, or any other record: no `unlock` is called for them); (2) **the repository's exclusive lease is held**, so no other prikk call of this server is running on it; (3) **the recovery's own witness about the host agrees**: no `prikk` or `bwrap` that this server did not start names or holds the repository (a bounded second look, two seconds: the child of a prikk we killed is gone by then), so a command an operator runs by hand is not cleared away; (4) **every lock `unlock` lists is of the five kinds an export takes and inside the repository's own `.prikk`**: one other (an `active` lock, a kind not on the list, a path outside) **declines the whole clean-up** and the log names it; (5) a second listing must show none of the five. The recovery's own allow-list (`active`, `container:object-store`) is **not widened**: it meets a killed *write*, where a lock may stand for half-made state. **A person's request reaches none of this**: the lock path is prikk's own listing, the directory the server's own record. *Shown:* the kill matrix on real prikk 0.71.0 and 0.72.0 (no lock, download 200, proposal 201, no flag, every non-lock file byte-equal), the negatives and the foreign-process case, eight mutations and one for the witness, all caught. prikk confirmed the plan (PK-122): "under your own exclusive lease, and once you know that the process has ended", and asked that both conditions be kept. `docs/security-review-0.16.0.md`.
- **C-23q — what the recovery reads as no problem, and what it refuses as a whole (v0.16.0; IS-149, IS-150, D-260, D-264, D-265).** A stop in the middle of a write can leave the last record of a container incomplete. **In an object container** prikk says the record was never named by anything, readers step over it and the next write appends behind it: the recovery reads exactly **two** of prikk's codes for it (`PRIKK-DOCTOR-OBJECT-CONTAINER-TRAILING-PARTIAL`, and `PRIKK-DOCTOR-OBJECT-INTERRUPTED-APPEND` after a later write) as a note, **each only as a warning that names no repair, matched by its code and never by its sentence, a closed list**; an error of either, or one that names a repair, reads as before, and the ref log, the received index, the pointer index and the WAL keep their own codes. **A fresh `verify` must still pass before the flag is cleared.** **A report in which any diagnostic names another prikk command** (`prikk ref complete`, `prikk unlock`, …; the first backtick span that begins `prikk` and is not `prikk doctor`) **is refused as a whole**, even beside `--repair-tails`: nothing runs, the flag stays, a person decides. Reason (prikk's correction, PK-123): on 0.71.0 and 0.72.0 an import, `ref complete` or `seal` can write behind a torn end of the **ref log** and report success, and then `verify` fails for good; **no code of ours runs `ref complete`, `seal` or `unlock --pid`, the server never runs `sync seal`, and no operator step of prikk's is copied into a document of ours** (they were wrong once; 0.73.0 replaces them). *Shown:* the real doctor texts of 0.72.0 as fixtures; five look-alike codes are not remnants; the widening mutation fails two tests; a second stop on a repository that carries the first one's remnant recovers unattended; the refusal on the real V1 text, no file changed (hash), the flag stays. `docs/security-review-0.16.0.md`.

**What else changed underneath in 0.12.0, and what it means here**
- **The sandbox is proved before the server listens (IS-87).** On Debian- and Ubuntu-based x86_64 hosts, the sandbox could not start `prikk` or `curl` in every release up to 0.11.0; it failed closed, so nothing ran unconfined. 0.12.0 finds the system's real layout (`system_layout`) and **runs a self-check before listening**, refusing to start with one line naming the program and where to look. A fault of the sandbox's setup is now a refusal at start, not a failure per repository.
- **The container options loosen the container's own confinement (IS-91, IS-18).** The commands that work (`docs/container.md`) remove `seccomp`, `apparmor` or `systempaths` protection of the *container* so that bubblewrap can make its own; the table there says what each removes and **no option adds a capability**. planeter's own boundary for `prikk` and `curl` (bubblewrap, no network for `prikk`, the confined `curl`) is unchanged and is proved at start. *A filter and a profile written for planeter would shrink this; not done.*
- **The repository format is 10 for new repositories; formats 8, 9 and 10 are hosted (RFC 013 Addendum 3).** Format 10 carries a trust anchor (`.prikk/anchor/trust.container`); a repository at 10 with the anchor or its witness missing fails `verify` as `PRIKK-TRUST-CHAIN-BROKEN`. A delivery keeps the live format and refuses an unknown one; planeter never runs `prikk format upgrade`; there is no way back from 10 to an earlier format, and 0.62.0 or earlier cannot open it. **Restore a repository's `.prikk` whole**: part of it taken from another time is refused. **The rollback of the whole forge is a backup restored with the server stopped** (database, repositories, artifacts together); going back was **tried once** (2026-12-07, small data): 0.11.0 starts on the touched data and reads what stayed at format 8, and **a repository made by 0.12.0 (format 10) is unreadable to it (503)**: the notes say do not go back on data a 0.12.0 server has written.
- **The prikk floor is 0.63.0, and the archive is checked against a checksum in our tree (IS-102).** The image, CI and the release check the four archives against `prikk.sha256` (compared by me with GitHub's digest for each asset), not only against the `.sha256` beside the download: a *replaced* download is found, not only a damaged one. The release is not immutable and carries no build attestation; the first line of trust for that value is our own review of it.
- **Views that say nothing about a failed check (IS-101, stated).** On a repository that fails its check (shown by removing the anchor of a format-10 copy), the repository, history and verification pages and the API's `verify` say so; the file, folder and branch views, the API's content, raw files, a branch's bundle and a revision's artifact give content **without a verification statement**. Nothing writes to such a repository (measured), and a bundle is verified by its receiver against its own keys. **Review actions** (comment, approve, close) work on such a repository, but nothing can land: an approval was never a verification.
- **The client shows a server's text safely (IS-83).** Control characters in what a server, prikk or a file says are shown as `\u{1b}` and the like, and cannot drive the person's terminal. **Residual:** direction-override characters (U+202E and the like) are not control characters and are not covered: a hostile server can reorder how a line reads, not run anything.

**Residual (RR-24).** See below.

## 4. Security invariants (INV-…) — the non-negotiables

A change that breaks one of these is a security bug, not a preference. Several must be enforced by test.

- **INV-1 — No manufactured prikk-verified history.** Forge authority never produces or substitutes for
  a prikk signature; "approved" ≠ "verified" is enforced and visible; verification is always
  client-re-runnable. (T-1/T-10)
- **INV-2 — planeter holds no history-signing key by default.** The merge/seal signature is produced
  client-side (OQ-1 (a)). If server-side signing (b) is ever enabled it is **per-repo opt-in,
  key-isolated, forge-attributed, and audited** — never a hidden default. (T-1/T-12)
- **INV-3 — All network input is untrusted; planeter executes no content-provided code; the prikk parser
  runs confined; every user-supplied URL is SSRF-filtered.** (T-4/T-6/T-8)
- **INV-4 — Authorization is default-deny, least-privilege, enforced on every access path** (web, API,
  transport); admin and any signing capability are the most restricted. (T-2/T-3)
- **INV-5 — CI runs untrusted code isolated off the forge host; secrets are withheld from untrusted
  changes; a job token is never a signing key.** (T-5)
- **INV-6 — prikk is the source of truth; the forge store is never authoritative for history.** (T-10)
- **INV-7 — The dependency and CI-action supply chain is pinned, minimized, and audited;** planeter's
  crates `forbid(unsafe_code)` outside any isolated FFI. (T-11)
- **INV-8 — Private content is access-controlled on every path; planeter does not worsen secrets-in-
  history exposure and states the risk.** (T-7/T-14)
- **INV-10 — No record, state or revision is derived from an incomplete write.** (v0.5.) A write that did not
  finish leaves the repository flagged and its intent open; only a complete run, in one transaction, produces a
  revision; recovery clears a flag only on agreeing witnesses and a fresh `verify`. (T-15)
- **INV-11 — A state a person sees is observed from prikk's facts, never asserted by the forge.** (v0.5.) `Sealed`,
  `landed`, "verified" and an approval's standing come from `log`, `sync pending` and recorded decisions bound to their
  revision — never from `queued`, never from a received ref, never from the forge's own say-so. (T-16, with INV-1)
- **INV-9 — AI stays outside the trust boundary.** No AI holds autonomous authority (cannot push, merge,
  seal, or change permissions); repository content and context files are data, never instructions; no
  private content egresses to an external AI without explicit opt-in. (T-13)

- **INV-12 — A stopped account is refused on every path at the next request, and nothing is deleted.** (v0.10.) Disabling ends sign-ins and refuses tokens, passwords, provider sign-ins and keys; no path keeps working from a cached decision; the refused password answer is indistinguishable from a wrong one; the account, its roles and its work remain. (T-22)

## 5. Residual risks & assumptions (RR-…, ASSUME-…)

- **RR-1 — Secrets/PII committed in repository history are carried faithfully by prikk.** planeter's
  access control protects them in place but cannot un-commit them; redaction would corrupt history.
  planeter *states* the risk (C-7b); rotation/scrubbing is the operator's act in the repository.
- **RR-2 — If server-side signing (OQ-1 b) is enabled, a forge compromise can forge prikk-verified
  history for that repository until detected and the key revoked.** This is the accepted, **opt-in**
  cost of that convenience, bounded by key isolation, forge-attribution, and audit (C-1d) — and the
  reason (a) is the default (C-1b). The owner's OQ-1 ruling sets how widely this risk is ever taken on.
- **RR-3 — The prikk subprocess parses untrusted pushed bytes.** A prikk parser vulnerability is a real
  threat, confined by the sandboxed subprocess boundary (C-4c) but not eliminated; mitigated further by
  prikk's own `forbid(unsafe)` posture and by running prikk with least privilege.
- **RR-4 — prikk's on-disk format is unstable pre-1.0 (UD-3).** Hosting durability across format changes
  is a managed risk: planeter pins supported prikk format versions and refuses the unsupported (OP-04)
  until the durability policy (OQ-6) is ruled.
- **RR-5 — Multi-writer safety rests on prikk's local locking beneath planeter's per-repo serialization
  (UD-4)** — to be confirmed, not assumed, in the internal design.
- **RR-10 — No second factor on accounts yet (C-2a).** Sign-in is a local password or (0.2.0) an OpenID
  Connect identity, each behind the throttles; TOTP/WebAuthn (required for privileged accounts by SEC-3)
  are not implemented. Until they are, privileged accounts should use long random passwords and scoped
  tokens, or sign in through an OIDC provider that enforces MFA itself. Tracked for the next auth
  increment.
- **RR-11 — The login throttles are in memory, per process.** *(Reduced 2026-09-23.)* Sign-in is now
  throttled **per account (5 failures) and per client IP (20 failures across any accounts)**, the client
  IP derived from `X-Forwarded-For` only behind an operator-declared trusted proxy (`TB-8`;
  `PLANETER_TRUSTED_PROXIES`) and never from the header alone; a non-loopback bind is refused without
  that configuration. What remains: both throttles reset on restart and are not shared across
  replicas, so a multi-replica deployment should also rate-limit `/login` at the proxy.
- **RR-6 — A compromised CI runner can poison the build outputs it produces.** Mitigated by isolation
  (C-5) and by storing/verifying provenance (SEC-4), but a determined runner compromise is an
  industry-wide residual.
- **RR-7 — Third-party CI actions and planeter's own dependencies may carry vulnerabilities** (T-11);
  mitigated by pinning/audit, not eliminated.
- **RR-8 — AI lowers the cost of the classic attacks** (credential stuffing, phishing and
  account-recovery social engineering, exploit generation, mass low-quality contributions). This is
  *acceleration*, not a new vector: it raises the value of the existing controls (WebAuthn/MFA, rate
  limits, review and CI gates) rather than adding new ones. Named so the model is not lulled by treating
  "AI" as only the novel vectors of T-13.
- **RR-9 — Secret scanning (C-14b) is detection, not prevention.** A committed secret is already exposed
  to everyone who could read the repository; scanning shortens time-to-rotate but cannot un-leak, and has
  false negatives. Rotation in the repository remains the operator's act (RR-1).
- **RR-12 — An accepted patch cannot be removed (v0.5).** Quotas, the capacity ceiling and retention bound how much
  a principal can add and how long artifacts are kept; they cannot give disk back from the prikk store (PK-41). A
  determined member can use their quota; closing a proposal does not shrink the repository. The pending set grows
  with every accepted proposal (about 1.1 MiB of accept memory per 1,000 pending patches, PK-69) until a key-holding
  action seals it somewhere.
- **RR-13 — Accept time is a disk flush per object (PK-68; 2.6–3.8× faster on prikk 0.55.0, PK-75).** The deadline and the object bound are safe on the
  measured hosts (70–260 s for 5,000 objects on 0.54.1; 32–81 s on 0.55.0); an operator on slow storage must lower the bound. The limits that
  count requests (rate limits) are in memory, per process, and reset on restart (as RR-11).
- **RR-14 — The creator's trust decision (v0.5).** Typing a maintainer's whole public key makes the creator compare it
  with what the maintainer told them through another channel; a creator who is deceived, or who types what the
  archive's sender dictated, trusts the wrong key. The product makes comparing easy and skipping impossible; it cannot
  make the creator careful.
- **RR-15 — Reviewing is opinion, not a gate (v0.5).** Approvals, requested changes and comments inform a
  maintainer; nothing in planeter merges, seals or publishes, and no ref protection can be enforced by it (INV-2).
  Spam by many accounts is bounded by per-principal rate limits, moderation (hiding) and the account-creation policy of
  the deployment.
- **RR-16 — The driver's buffer of a prikk call's output (v0.5; closed 2026-10-29, IS-55).** The memory ceiling bounds
  the child, not planeter's buffer; now every prikk call's stdout and stderr are collected under a finite per-verb cap
  (≥ 2× the largest legitimate output, measured: ledger PK-74), the child is killed on overflow, and overflow is a
  named, counted refusal handled by every caller (never a truncated parse, never "none"). Residual: four of the
  table's `largest` values are extrapolated.
- **RR-17 — A C library (AWS-LC) is in the server's sign-in path (v0.6).** It verifies tokens against public keys of
  the identity provider and nothing else (the pin test), is maintained by AWS, and replaces many small pure-Rust
  crates; the unsafe surface moves from those crates to one C library behind generated bindings. Accepted for removing
  a vulnerable crate by construction; revisit if a memory-safety advisory appears in `aws-lc-sys`.
- **RR-18 — The container image has to be able to run the binary (v0.6; IS-56 until closed).** The release binaries
  are built on glibc 2.39 runners; a base image with an older glibc cannot start them. Closed by a base on a new enough
  glibc and a gate that runs each image and checks the binary's needs against it before anything is pushed.
- **RR-19 — A reviewer reads rebuilt files, and a hostile diff can still be hard to read (v0.7; T-19).** The view shows what prikk rebuilds
  from the patches, not signed content; it cuts very long lines and names and says so, never hides a whitespace-only change, and
  does not show text that is not UTF-8 (the reviewer is told to download it). An approval remains an opinion (RR-15).
- **RR-20 — A maintainer key that is compromised can deliver (v0.8; T-20).** History signed by an adopted key that continues the branch is accepted: the forge cannot tell a genuine maintainer from a thief of the key, and **there is still no revocation**: since 0.9.0 a key can be added (by the operator, RR-21), so a lost key is no longer fatal, but a stolen key can still not be withdrawn without making the repository fail its own `verify` (PK-90, PK-91). The defence is the maintainers' own key hygiene and, later, RFCs for adding, rotating and revoking keys. A stolen *token* is not enough (C-20c).
- **RR-21 — Adding a key is permanent and the operator's word is on the page (v0.9; T-21).** See T-21's residual: the operator can add any key with any reason; a mistaken or hostile addition cannot be undone by planeter; the 64 slots are used for good; the defence is that the page says who added each key, when and why, and that the command needs the server stopped and the host.
- **RR-22 — What 0.10.0 does not do about people (v0.10; T-22).** (1) **Disabling a person at the provider does not end their planeter sign-in:** a planeter sign-in is independent once made (measured against sui-id 0.92.0); the operator disables in both places and keeps `PLANETER_SESSION_HOURS` short (24 or fewer recommended with a provider); whether planeter should ask the provider again is the owner's open question 7 (recommendation: not now). (2) **Tokens made before 0.10.0 are not given an end by this release.** (3) **The account's own log can be read only by the operator** (`account show`): the person it is about has no page for it until step 2, so the log is not yet visible to the person it protects. (4) **There is still no second factor** (RR-10) and the rate limits are in memory (RR-11, RR-13). (5) A `write` token cannot deliver, a `full` token can do everything the account can: a stolen `full` token is a stolen account until it is revoked or ends. (6) The operator can create any account or token (ASSUME-1); the defence is the log and that the commands need the host.
- **RR-23 — What was measured about the provider, and what was not (v0.10; T-22, ledger ID-11, ID-13).** planeter's provider code was tested with **sui-id 0.92.0 on 2026-11-27, in process, behind a throw-away certificate authority, and not through a running planeter server**; a sign-in **through the running server** (pages, cookies, the confined `curl`) was shown against **a stand-in provider of ours, not sui-id**, public client only, one key, no rotation. A **private certificate authority is not supported** except by putting it in the system's store. sui-id's own plan (`0.95.0`) changes facts we measured (`prompt`, key publication order, userinfo); they are not claimed before they are measured. **The Japanese of the account, token, log and provider messages was read in full by the project's architect, an AI assistant, who is not a native speaker, on the owner's delegation (the seventh record); the owner's six earlier readings stand.**
- **RR-24 — What the account pages and 0.12.0 do not do (v0.12; T-23).** (0) **The image's bubblewrap is the fixed one, measured:** `0.12.0-1~deb13u1` in the rehearsal's image of `a58d55c`. (1) **"Sign in again" with a provider is not a new proof of the person (IS-96):** a live provider session answers silently; a hand left at an unlocked signed-in browser can make a token; designed after 0.12.0 (`max_age`, `auth_time`). (2) **A token reaches everything its person can reach**, narrowed by scope; tokens for chosen repositories are not built (D-160), so a leaked `full` token of a maintainer is as strong as the maintainer on repositories; the person revokes it on the tokens page; changing the password does not end tokens. (3) **There are no second factor and no per-sign-in device information**, by design (the page says nothing is kept about a browser); a person cannot tell two sign-ins of the same browser apart except by start time. (4) **A link from another site (0.12.1: after the hop, in browsers that send the headers):** a second link within ten seconds, a browser that does not send them and Firefox and Safari (not measured) still arrive signed out, and a form can be refused after the second arrival (IS-97, IS-99): fail closed, stated in the notes. (5) **Content views of a repository that fails its check say nothing about it (IS-101),** and review actions work on it; the pages that do say it are named. (6) **The container options remove broad protections of the container (IS-91).** (7) **Rate limits are in memory** (RR-11, RR-13), so a restart resets the token form's and the password form's hourly counters. (8) **Direction-override characters are not neutralised in the client's terminal output (IS-83).** (9) **The prikk archive checksum is ours; its release is not immutable and has no build attestation:** a later replacement of the *published* asset is found by the checksum; a replacement together with a changed `prikk.sha256` is found only by review. (10) **bubblewrap in the image (GHSA-pxhw-h44j-8pfx, CVE-2026-87766):** the image installs Debian trixie's `bubblewrap` at build time, **measured as `0.12.0-1~deb13u1` in the rehearsal's image** (DSA-6472-1 fixes it); planeter's invocations use no `--dir` or `--file` (a reading of `sandbox.rs` and `fetch.rs`, not a test). An operator who runs the binary on a bookworm host keeps that host's older `bwrap`: **upgrade it or run the image**.
- **RR-25 — What 0.12.1 does not do (v0.12.1; T-23, T-11).** (1) **`serde_json` 1.0.151, shipped in 0.12.0, carries RUSTSEC-2026-0649 and -0650** (published 2026-12-07, after the release); **fixed by 1.0.157 in 0.12.1** (lock-only; deny and audit 0 on a fresh database). **Reach, read from source:** no request body of the server is read into a `Value`, a `Map` or a `RawValue` (typed structures only; both `#[serde(flatten)]` are on `Serialize`); the residue was a stack overflow caused by a hostile sign-in provider (its `email_verified` claim is read as a `Value`) or, in `planeter-client`, by a hostile server the user named. A 0.12.0 operator is not asked to do anything but upgrade. (2) **The rewrite's room check is a reading of SQLite's rule plus one measurement,** not a promise: a start that runs out of room inside the rewrite is safe (rolled back, marker stays, next start refuses with the numbers) but is a failed start; gigabytes not tried. (3) **The hop's guard has a price and a limit** (RR-24 (4)); the cookie is ten seconds and was not tuned. (4) **The tokens and sessions tables are cramped at 320 px and at 200 % (IS-112)**; nothing scrolls sideways; not a security property. (5) **sui-id 0.97.1 was not run against planeter (IS-109)**; the rule that keys a person on `(issuer, subject)` and keeps an email only when `email_verified` is exactly `true` was re-read in the code (`oidc.rs:418`), not measured. (6) **The local checks that have no CI equivalent were not run for this patch:** three clean runs and loaded repeats of the timing-sensitive tests (CI ran the same tests green on five commits), the review tier's tests without prikk, and the delivery part of the upgrade look (the TLS terminator is an example of the client crate).
- **RR-26 — What 0.12.2 does not do (v0.12.2; T-15, T-16, T-20, T-23, T-11).** (1) **A session made in the gap before the upgrade stays live** until it expires or is ended; the notes say to end the other sign-ins once more. (2) **Proposal records can still race** (IS-118): a revision on a proposal just closed or landed, a decision on a closed one, two pushes to one proposal at once flagging the repository. No content is accepted that the keyless accept would refuse; the fix is 0.13.0's whole operations. (3) **Limits can be passed by one per simultaneous request** (IS-119). (4) IS-120 (b) to (d), at the database's edge. (5) **BuildKit v0.34.2** in the release chain has nine advisories of 2026-12-10, none with a path in our use (reading); IS-121. (6) The release tier was not run on the development machine; CI ran the candidate (`docs/security-review-0.12.2.md`). (7) **On the floor (prikk 0.63.0, the image's prikk) a proposer can have a signature with a time in it stored in a hosted repository** (prikk 0.67.0 refuses it at accept; PK-111). planeter writes none and a repository that holds one still verifies on 0.63.0; the cost comes when the floor moves (IS-122: a delivery's re-accept would be refused). Reading, nothing run.
- **RR-27 — What 0.13.0 does not do (v0.13.0; T-15, T-20, T-22, T-23, T-11).** (1) **One connection, one file.** The server still has one SQLite connection behind a mutex; the conformance suite's two-handle runs show the engine's operations are correct on two handles of one file (and IS-129: a second handle can meet `database is locked` after the busy timeout, which is an error, not a wrong answer), but **several server instances are not supported** and nothing stops two being started on one directory (RFC 016 §8). (2) **IS-130**, above. (3) **IS-128:** a push refused because its proposal closed mid-accept cannot be re-sent unchanged (`no_new_content`); the pusher builds the artifact again; the notes say so. (4) **Account invariants that are readings, not tests, until the schema release (IS-131):** the handle key is computed in Rust and not stored, the `account_events` log is append-only by code and not by a trigger, ties in the log are ordered by time and rowid. (5) **The page's `SessionEnded` answer has no test of its own** (the engine's refusal has). (6) **Not shown here:** the release tier did not finish its window on the development machine (the first run of the workspace tests, 2,021 passed, did; CI ran the same commit, D-189); no rehearsal was needed or made; the image was not built before the tag. (7) IS-120 (b) to (d), IS-121 (BuildKit v0.34.2; v0.35.2 exists with the same nine advisories, none with a path here: reading) and IS-122 (the floor stays 0.63.0) are as in RR-26. (8) **No other database exists.** The words "PostgreSQL" and "MariaDB" in the repository are plans (RFC 016), not features.
- **RR-28 — What 0.14.0 does not do (v0.14.0; T-17, T-18, T-20, T-7, T-11).** (1) **The forged-signature case is not shown by us**: it cannot be built from public commands; the floor is the control and prikk's advisory is the evidence. (2) **An archive carries every stored object, including the content of a commit taken back (`prikk uncommit`) and of history dropped (`prikk received remove`)**: a repository created here from such an archive holds that content and **the archive this server gives for it carries it again**, to whoever may read the repository (T-7); documented (`docs/creation.md`, `docs/deliveries.md`); prikk 0.71.0 will leave out what nothing reaches and count it, **until the floor is 0.71.0 or later it stays (PK-115)**; the stage and the pages do not say it. (3) **A hosted repository an operator moves to format 11 is read and takes proposals, and every delivery to it is refused (`unknown_format`)**; planeter never runs `format upgrade`; documented (IS-134). (4) **prikk's GHSA-px5q-233r-6hq5** (a refused bundle import leaves objects): planeter runs no `bundle import`, `bundle preview` or `trust apply`. (5) **The way back**: a repository whose history prikk set aside reads *Verification failed* under 0.13.0 with prikk 0.63.0 (prikk before 0.66.0 reports it as a trust issue) and *Verified* under prikk 0.70.0; the notes say to keep prikk 0.70.0. (6) **The set-aside page is in English only** (prikk's own sentences). (7) Not changed: BuildKit v0.34.2 and its advisories without a path in our use (IS-121, the owner's decision), one SQLite connection (RR-27). (8) `ammonia` 4.2.7: RUSTSEC-2026-0716 was a configuration this server does not use (default allowlist, no MathML), and a test holds the claim.
- **RR-29 — What 0.15.0 does not do (v0.15.0; T-23, T-11).** (1) **The way back is kept for one release only**: 0.14.0 opens a 0.15.0 file (shown), and **the release that first changes the file for real (planned 0.17.0) cannot be undone that way**; from then on a backup is the way back, and 0.15.0 is the program that **refuses** that file instead of misreading it. (2) **The three other tables' handle keys are still computed by `lower()` at the moment of use** (IS-131): one namespace, a stored key and the append-only log of an account's events are 0.17.0's. (3) **An operator command now migrates at its open**: it may be the first program to touch an old file and write the baseline (nothing beyond what the server would write); on a current file it writes nothing. (4) **The room asked for a migration is an upper estimate** (`2 MiB + min(3 pages per row it can write, 2 × (file + log))`): a hand-made file of 100,000 keyless accounts asked 17.5 MB for 10.3 MB written; **no release can make such a file**. (5) **One connection, one file** (RR-27) and **the second connection, PostgreSQL, MariaDB and several instances** are unchanged and not built. (6) **A start on a database in which an older planeter has written** after 0.15.0's migration finds nothing to do: the older program's own steps (the account step) ran and wrote, as they always did.
- **RR-30 — What 0.16.0 does not do (v0.16.0; T-23, C-23p, C-23q).** (1) **A ref log torn by something other than the server** (a maintainer's `sync seal` killed on the host) **is not flagged** by the server, which has no witness for it but its own flag (IS-153); prikk's correction in 0.73.0 is the fix. (2) **A kill inside the index write or the claims write of an accept has no kill test** (a size limit cannot reach a single write; IS-148); the recovery does not look at which write was cut, and its steps were identical at every point reached. (3) **A format-12 hosted repository** (an operator ran `prikk format upgrade --to 12` on the host) **is healthy everywhere but a delivery**, and any prikk older than 0.72.0 refuses it for good: **the owner's decision, with IS-141** (IS-151); planeter creates repositories at 10 and never runs `format upgrade`. (4) **The newest prikk is tested by a person, not by CI** (a step of `docs/RELEASING.md`): a change of prikk's text between releases of ours is found when that step is run. (5) **A host with prikk 0.72.0 whose store is damaged** gets `503 not_verified` on an archive download where 0.71.0 served an archive its client could not land. (6) **A lock left by an older planeter, with no record, is a manual step** (the steps are in `docs/creation.md`).
- **ASSUME-1 — The operator and host are trusted; planeter defends against network actors and malicious
  users, not a hostile operator** (TB-8).
- **ASSUME-2 — prikk's offline `verify` is correct and is the ultimate arbiter of history integrity.**
  planeter's central integrity property (C-1/C-10) rests on prikk verification being sound and
  client-re-runnable.
- **ASSUME-3 — Users protect their own signing keys.** Under (a), a maintainer's key is client-side; a
  compromised maintainer key forges that maintainer's own seals — outside planeter's control, and
  correctly so.

## 6. Controls × threats

| Control ↓ / Threat → | T-1 | T-2 | T-3 | T-4 | T-5 | T-6 | T-7 | T-8 | T-9 | T-10 | T-11 | T-12 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| C-1 authority≠verification / no forge key | ● | | | | | | | | | ○ | | ○ |
| C-2 standard auth / MFA / sessions | | ● | ○ | | | | | | | | | |
| C-3 default-deny authz / scope / protected refs | | ○ | ● | | | | ○ | | | | | |
| C-4 untrusted-input / confined prikk / bounds | | | | ● | | | | | ○ | | | |
| C-5 CI isolation / no-secrets-to-forks | | | | | ● | | | | ○ | | ○ | |
| C-6 CSP / sanitize / isolated content origin | | ○ | | | | ● | ○ | | | | | |
| C-7 confidentiality / secrets-stated | | | ○ | | | | ● | | | | | |
| C-8 SSRF egress controls | | | | | | | | ● | | | | |
| C-9 rate limits / bounds / metering | | | | ○ | ○ | | | | ● | | | |
| C-10 prikk is source of truth | ○ | | | | | | | | | ● | | |
| C-11 supply-chain pin/audit | | | | | ○ | | | | | | ● | |
| C-12 audit log / prikk attribution | | | | | | | | | | | | ● |

(● primary control, ○ contributing.)

**Modern additions (kept out of the grid above for width):** **C-13**a…e is the primary control for
**T-13** (AI-era), with C-3 (review gates), C-5 (CI/supply-chain isolation) and C-11 (pinning)
contributing; **C-14**a/b is the primary control for **T-14** (secrets at scale), with C-7 contributing.

## 7. Traceability

| Threat-model element | Requirements / design basis |
|---|---|
| T-1 / C-1* / INV-1/2 | SEC-1/SEC-2, NG-3, WEB-06, OQ-1, GATED-1; the ecosystem's key-locality (stikk) |
| T-2 / C-2* / INV-4 | STD-2, SEC-3/5, STD-6 |
| T-3 / C-3* / INV-4 | AUTH-03, STD-3, SEC-5 |
| T-4 / C-4* / INV-3 | TX-02, PK-01, INT-2, and the prikk-subprocess boundary (BD-03) |
| T-5 / C-5* / INV-5 | CAP-6, CI-01…04, OPS-4 |
| T-6 / C-6* / INV-3 | STD-6, WEB-05 |
| T-7 / C-7* / INV-8 | SEC-3, CT-03, and the secrets-in-history reality |
| T-8 / C-8 / INV-3 | STD-4/STD-6, HOOK-01 |
| T-9 / C-9* | STD-3, OP-03, OPS-5 |
| T-10 / C-10 / INV-6 | INT-4, NG-6, CT-03 |
| T-11 / C-11 / INV-7 | OPS-1, project dependency discipline |
| T-12 / C-12* | SEC-5, OPS-5, and OQ-1's attribution consequence |
| T-13 / C-13* / INV-9 | forge-commons *AI-Assisted Development* verdict (DEF); the instruction-source discipline |
| T-14 / C-14* / INV-8 | C-7b, and modern secret-scanning practice |
| T-15 / C-15* / C-4f / INV-10 | RFC 004 D-3, D-5, D-6; RFC 005 D-1, D-8, D-9; RFC 011; ledger PK-41, PK-59, PK-68, PK-69 |
| T-16 / C-16* / INV-11 | RFC 005 D-5, D-6, D-7, D-10, D-11; RFC 003 sanitizer |
| T-23 / C-23* | RFC 014 step 2 (and Amendments 2 and 4); `hop.rs`; `first_start_rewrite.rs`, `tools/rewrite-look`; `unsafe_scan.rs`; `docs/security-review-0.12.1.md`; `proof.rs`, `stale_sign_in.rs`; `docs/security-review-0.12.2.md`; `docs/security-review-0.13.0.md`; RFC 016 and its Amendment 1; `planeter_store::conformance`, `planeter_auth::conformance`; `docs/accounts.md` ("For a person with an account"); `tokens_page.rs`, `password_page.rs`, `sessions_page.rs`, `log_page.rs`, `account_pages.rs`, `session.rs`, `schema_migration.rs`; RFC 013 Addendum 3; RFC 010 Amendment 3; `docs/container.md`; ledger PK-100…PK-105; SCHEDULE D-159…D-179; `docs/security-review-0.12.0.md` |
| T-23 / C-23n, C-23o (0.15.0) | `docs/security-review-0.15.0.md`; RFC 016 Amendment 2; `migrate.rs`, `baseline.rs`, `tests/migrations.rs`, `tests/corpus.rs`, the corpus (`tests/fixtures/corpus/`, `tools/schema-corpus/`); ledger PK-117; STATUS IS-139 |
| T-23 / C-23p, C-23q (0.16.0) | `docs/security-review-0.16.0.md`; `recovery.rs` (`clear_export_locks`, `export_witness_about_the_host`, `clear_dead_exporters_at_start`), `export.rs`, `maintenance.rs` (the remnant codes, `names_other_prikk_command`, `is_one_holder_hint`), `creation.rs` (`IMPORT_TENTHS`); tests `export_locks.rs`, `export_kill.rs`, `torn_containers.rs`, `recovery_torn_ends.rs`, `propose_kill.rs`; ledger PK-119 to PK-123 |
| T-22 / C-22* / INV-12 | RFC 014 (and Amendment 1); `docs/accounts.md`; `accounts-foundation-`, `accounts-operator-`, `accounts-tokens-operator-`, `accounts-event-details-fix-`, `accounts-provider-`, `accounts-docs-`, `sui-id-interop-`, `interop-docs-and-email-review-request.md`; the T7 run of `release-0-10-0-candidate-review-request.md`; ledger ID-1…ID-13; the Japanese reading `.git-exclude/reviewed/japanese-0-10-0-reading-v1.md` |
| T-21 / C-21* | RFC 013; `docs/keys.md`; `keys-foundation-`, `keys-operator-`, `keys-display-review-request.md`; the T7 run of `release-0-9-0-candidate-review-request.md` |
| T-17 / C-17e–g (0.14.0) | `docs/security-review-0.14.0.md`; `prikk-0-68-0-…`, `prikk-0-69-0-…`, `prikk-0-70-0-floor-review-request.md`; ledger PK-112, PK-113, PK-114, PK-115 |
| T-20 / C-20* | RFC 008; `docs/proposals.md`; `delivery-engine-review-request.md`, `delivery-api-review-request.md`, `client-deliver-review-request.md`, `landed-view-review-request.md`; ledger PK-83, PK-84, PK-85, PK-86; `delivery_stale.rs` |
| T-19 / C-19* | RFC 005 part 6 (D-4); docs/proposals.md; `review-view-engine-review-request.md`, `review-view-pages-review-request.md`; ledger PK-77–PK-79 |
| T-18 / C-18* | RFC 004 D-10, D-8; docs/client.md; ledger PK-33, PK-72 |
| T-17 / C-17* | RFC 004 D-4; ledger PK-32, PK-33, PK-67, PK-72 |

*End of Threat Model v0.1. Per project rules, this document is revisited every release: changes that
touch authentication/authorization, the transport or push path, the prikk-subprocess boundary, CI
execution, rendered content, or the signing model **update** this model; other releases **re-verify**
its controls. The controls most in need of a test from day one: INV-1/INV-2 (no manufactured
verification; no forge-held signing key by default), INV-3 (untrusted-input handling, confined prikk,
SSRF filtering), INV-4 (default-deny authorization on every path), and INV-5 (CI isolation; no secrets
to untrusted changes). **This model's headline finding, offered as the answer to OQ-1: hold no
history-signing key in the forge (option a) as the default, dissolve the usability cost with
server-prepared / client-sealed merges, and permit server-side signing (option b) only as an explicit,
isolated, forge-attributed, per-repository opt-in.** **OQ-1 was ruled by the owner (2026-09-15) as
option (a)** — so INV-1/INV-2 are settled policy, not a recommendation; the AI-era threats (T-13, T-14)
were added on the owner's 2026-09-15 review and are revisited whenever an AI-adjacent or
content-ingesting feature is proposed.
