# planeter — Roadmap

How planeter gets from a design set to a real, familiar forge for prikk. This is a **direction with
milestones**, not a dated schedule: work ships when it is correct, tested, secure, and honest. The
plan beneath it — themes, plans in order, and the issues, risks and concerns with their relations, without
dates — is [`docs/SCHEDULE.md`](docs/SCHEDULE.md); the background and goals are
[`docs/src/planeter-00-project-charter.md`](docs/src/planeter-00-project-charter.md).
Requirement and design ids (e.g. `CAP-2`, `WR-5`, `INV-2`, `LAY-2`) refer to the design set in
[`docs/src/`](docs/src/) — `planeter-01` requirements, `-02` external design, `-03` threat model,
`-04` internal design. The commons frame is [forge-commons](https://github.com/kos-commons/forge-commons);
the upstream is [prikk](https://github.com/prikk-vcs/prikk).

## The wide perspective (read this first)

**planeter is a familiar forge — and that is a large build.** Host repositories people clone and push,
propose and review changes, track issues, run CI, publish packages, manage teams and permissions, over
a web UI and an API. The ambition is Forgejo-shaped, even if leaner; the roadmap is honest that reaching
1.0 is a multi-milestone journey, not a single release.

**One structural fact shapes the whole plan:** planeter builds on **prikk's stable CLI surface**, not
its internals (RFC 145 Shape D; the stikk precedent). So **almost all of planeter can be built now,
without changing prikk** — prikk is already a working single-repo VCS with a machine-readable read
surface and artifact-based exchange. Only a small, well-named set of things need *joint* prikk work, and
they are decoupled so they never block the bulk.

**Two tracks, deliberately decoupled** (the brygge pattern):

- **Track A — the forge over prikk-as-is.** The bulk of planeter. Depends only on prikk's existing CLI
  (`log`/`show`/`verify`/… JSON) and artifact exchange (`bundle`/`sync`). Buildable today, milestone by
  milestone, to a usable increment at each step.
- **Track B — the joint prikk work.** A short list of prikk-side capabilities planeter needs
  (one-click client-side merge, hosted-format durability). Each is a joint planeter+prikk RFC, owner-
  gated, advancing in parallel; Track A ships with a keyless fallback until each lands.

**The arc, at a glance** — each milestone is usable; 1.0 is *familiar-complete*:

```
 A0 foundations → A1 host+browse+auth → A2 clone+push (keyless) → A3 review+issues+merge
      → A4 CI → A5 packages ─────────────────────────────────────────────► 1.0 familiar forge
                                                                              │
 Track B (parallel, gated on prikk RFC 154/155): B1 canonical branch + merge · B2 format durability ─┘
 Later (deferred, per forge-commons verdicts): federation · AI (passive) · portable identity
```

## Guiding rules (constant across the roadmap)

- **Design before implementation** (project rules). Requirements → external → threat model → internal
  design → **RFC + handoff** → implementation → tests. Never inverted.
- **Carry the hosting weight; keep prikk lean** (PU-2/BN-4). Nothing planeter needs pushes weight back
  into prikk's five-dependency, offline core. If a capability cannot be built without changing prikk's
  posture, it is a Track-B joint RFC or it is deferred.
- **The forge signs nothing, by construction** (INV-2/ENF-2). The default build contains no
  forge-held-key seal path; a push `accept`s author-signed patches with no key, and the merge seal is
  the maintainer's own (OQ-1 a). No milestone ships a default build that can forge prikk-verified
  history.
- **Lean on the standards; defer the frontier** (STD-*/DEF). Federation, portable identity, and
  built-in AI are post-1.0, per forge-commons' *pilot/defer* verdicts. A familiar forge does not need
  them.
- **Authorization is a single core service** (LAY-2/INV-4), consulted by every surface, from the first
  milestone that has a surface.
- **Security is release-gating** (threat model). A release touching auth, transport, the prikk boundary,
  CI, rendered content, or the signing model **updates** `planeter-03`; others **re-verify** it.

---

## Track A — the forge over prikk-as-is

### Phase A0 — Foundations
The substrate every surface sits on; no network yet. **CR-prikk** (drive the prikk CLI as a sandboxed
subprocess, typed JSON — INT-1/PKI-*), **CR-store** (forge-metadata persistence, DB-abstracted),
**CR-core** with the `authorize()` service (LAY-2), **CR-auth** primitives, and the **layering gate**
(LAY-1, `boundary-check`-style). Delivers nothing user-facing; makes everything above it safe.

### Phase A1 — Host + browse + auth (the read/host spine)
Multi-repo hosting and forge-level identity (owner/name/URL above anonymous prikk repos — DM-1);
the **read path** (browse history/changes/contents/verify, re-derived from prikk — RD-*, safe rendering
STD-6); **authentication** (OAuth/OIDC, tokens, SSH keys) and **per-repo/per-ref authorization** (AZ).
**Outcome: a real, hosted, browsable, access-controlled forge.** Buildable with no prikk change.

### Phase A2 — Clone + push (keyless)
The **transport ferry** (TX): fetch/clone (server builds, client accepts — WR-1) and **push** (client
builds, server `accept`s author-signed patches — WR-2/WR-3), plus the **client helper** (TX-05).
**No maintainer key touches the forge.** Outcome: a live host you clone from and push to.
**Measured 2026-09-23 on 0.46.0 (ledger PK-27/28/29), which reshaped this phase:** push is fully
keyless (`sync accept` idempotent, tamper-refusing, verify-clean); `bundle export` / `sync have` /
`sync summary` need no key; but **`sync build` refuses without a maintainer key**, so a keyless forge
cannot build incremental-fetch artifacts, and a planeter-created repository has **no sealed branch to
serve** until RFC 154 adoption exists. **Owner ruling (2026-09-23): A2 is held until prikk ships RFC 155 then 154 — after 0.49.0 on prikk's
schedule** *(premise overtaken 2026-10-15: RFC 155 shipped in 0.51.0, RFC 154 is unscheduled and a keyless
delta form is not planned — ledger v1.5 §D, `docs/STATUS.md`; the owner's ruling on what A2 becomes is
pending)* (the `sync build` ask was answered: it stays keyed; keyless fetch is RFC 155's verbatim path,
whole-artifact until a delta form lands), so clone and push land together rather than a push-only 0.2.0.
**Transport layering (owner-ruled 2026-09-23, supersedes RFC 004 D-6's in-process reading):** planeter
serves plain HTTP on loopback behind a **TLS-terminating reverse proxy** (TLS stays mandatory as a
deployment rule the binary enforces — no non-loopback bind without a trusted-proxy configuration), and
SSH is the **host's OpenSSH with `ForceCommand` → `planeter ssh-shell`** (fingerprint → user is RFC 002's).
Measured alternative rejected: in-process rustls + russh = +165 crates, cargo-deny advisories and
licenses both failing, russh's own advisory (RUSTSEC-2026-0154) and the unfixable `rsa` one.

### Phase A3 — Review + issues + merge
The **change/review model** (WR-4): an open change *is* prikk's accepted-but-unsealed claim set, with
review metadata, inline discussion, approvals; **issues** and cross-references (CAP-4); and **merge via
the keyless fallback** (WR-5b: maintainer's own prikk seals, forge stores). Outcome: the full
collaboration loop.

### Phase A4 — CI
Pipelines and **isolated, ephemeral, separate-host runners** (CIO-*, INV-5): triggers on push/change/
schedule, secrets withheld from untrusted changes, least-privilege job tokens.

### Phase A5 — Packages
The **registry** (RG): OCI Distribution first, language formats by demand; scoped publish, immutable
versions, object-storage-backed.

## Track B — joint prikk work (gated, parallel, never blocks Track A)

> **Trust-model resolved 2026-09-16.** The keyless multi-maintainer question is answered by two prikk
> RFCs: **RFC 154 — trusted fast-forward ref adoption (accepted by the prikk owner)** lets a keyless
> forge hold a canonical, multi-maintainer branch by *adopting* trusted-maintainer-signed advances; and
> **RFC 155 — the repository-complete artifact (accepted by the prikk owner, 2026-09-16)** is the
> clone/serve/migrate substrate. Track B
> is now **gated on prikk shipping these**. prikk's schedule (2026-09-23, by theme, no dates): 0.45.0
> key-id + signature union (done) → 0.46.0 `diff`/read verbs (done) → **0.47.0** RFC 158 Stage A (import size
> bound) → **0.48.0** RFC 158 B/C (streaming, chunk manifests, **format 8**) → **0.49.0** RFC 158 D →
> **after 0.49.0: RFC 155, then RFC 154**. **Overtaken 2026-10-15 (ledger v1.5 §D):** 0.48.0–0.50.0
> shipped recovery, cost and corrections instead; **RFC 155 shipped in 0.51.0** (`prikk archive`,
> whole-repository; closure fix in 0.52.0); **RFC 158 B–D (including format 8) and RFC 154 are unscheduled**;
> a keyless delta form is **not planned**; new repositories are still format 7. `sync build` stays keyed
> (ruled). planeter designs to the
> direction now; implementation waits on the binary. **This gates Track B and, since the 0.46.0
> measurement (PK-27), M2 as well: keyless clone + push is held until RFC 155 then 154 ship (owner-ruled
> 2026-09-23).**

### Phase B1 — Canonical branch + one-click merge (prikk RFC 154 + 155)
A merge is a maintainer sealing (their own key, client-side) and the **forge adopting** the resulting
trusted-maintainer-signed fast-forward (RFC 154) — keyless, multi-maintainer, "first fast-forward wins".
Clone/serve of that canonical branch, and open-change claims, ride the RFC 155 artifact (`import
--adopt`). This supersedes the earlier "client-sealable claim" framing (withdrawn — prikk declined
blind-signing). Gated on the prikk binary.

### Phase B2 — Hosted-format durability (OQ-6 / UD-3)
Carry-forward = `init` → adopt maintainer keys → `import --adopt` of the RFC 155 artifact (read-only
export, all-or-nothing import). **De-risked:** prikk RFC 114 §5.2 already requires a tested migration
*before* any format change ships (CI-enforced), object identity/signatures are frozen forever, and
format 6 has held since 0.20.0 with none planned. planeter's adoption gate aligns with prikk's. Gated on
the prikk binary; required before 1.0.

## Storage and scale (the owner's direction, 2026-12-04; SCHEDULE D-168)

In order of intent. **No version numbers are promised beyond the first.**

1. **The first release after 0.12.0, before RFC 014 step 3:** all persistence behind one interface of whole operations, versioned schema migrations, still SQLite, no change of behaviour; then more than one database connection, measured (RFC 016 stage 1).
2. **PostgreSQL** beside SQLite, with a verified way to move an installation across (RFC 016 stage 2), **also before RFC 014 step 3** (owner, D-169). SQLite stays the default.
3. **Planned, high:** **MariaDB**.
4. **Planned, lower:** **several server instances.** One strong server is the first aim. A shared database is only a part of it (RFC 016 D-9).

---

## Later — deferred frontier (post-1.0)
Per forge-commons verdicts, and only when their triggers are met: **federation** (pilot ForgeFed
read/announce; defer cross-instance writes), **AI** (passive conventions only — no autonomous authority,
content-as-data, no default egress), **portable identity** (defer until a standard interoperates).

---

## Milestones & versions

| Milestone | Version | Contents | Track | Status |
|---|---|---|---|---|
| **M0** | 0.1.0-dev | Foundations: CR-prikk driver, store, core + `authorize`, auth, layering gate | A0 | **done** (2026-09-16) |
| **M1** | **0.1.0** | **Host + browse + auth**: multi-repo hosting/identity, read path, sign-in, per-ref authz. The first usable hosted forge | A1 | **released 2026-09-23** — signed tag `0.1.0` at `01bbb1c`; [GitHub release](https://github.com/prikk-vcs/planeter/releases/tag/0.1.0) (attested Linux x86_64 + aarch64 tarballs), container image `ghcr.io/prikk-vcs/planeter:0.1.0`, and all nine crates on crates.io (`cargo install planeter`) |
| **0.2.0** | **0.2.0** | **The auth increment, shipped during the M2 hold**: trusted reverse proxies (client IP, bind rule), per-client-IP login throttle, **SSO via OpenID Connect** | A1 | **released 2026-09-24** — signed tag, attested tarballs + container image, nine crates on crates.io |
| **0.3.0** | 0.3.0 | **Authorized candidate minor (owner, 2026-10-15; SCHEDULE D-11):** hardening and prerequisite — prikk floor 0.52.0 (a breaking prerequisite change, hence a minor), the unauthenticated denial-of-service fixes (IS-4, IS-24), supply-chain fixes, `--version`, raw-origin gating, and (D-12, D-14) the API contract: one JSON error shape, a real OpenAPI document, stable ETags, cache headers, a `kind`-tagged file `content`; no new capability or schema change | A1 | **released 2026-10-18** (tag `0.3.0` on `1ffb337`; GitHub release; nine crates); the ghcr package is still private until the owner makes it public (D-15); content and steps in `docs/SCHEDULE.md` §5 |
| **0.4.0** | 0.4.0 | **The read-path resource model (owner, 2026-10-19; SCHEDULE D-18; RFC 011):** reads admitted by estimated memory against a budget split in a light and a heavy pool (`PLANETER_PRIKK_MEMORY_BUDGET_MB`), a per-call memory ceiling (`prlimit`, a new required program), `422 too_large` and a 4 MiB bound on `file` (raw keeps 25 MiB), children that die with a killed server, a server-kept SIGKILL wall-time bound; no schema or data change | A1 | **released 2026-10-20** (tag `0.4.0` on `e13102b`; GitHub release; nine crates); content and steps in `docs/SCHEDULE.md` §5 |
| **0.5.0** | 0.5.0 | **Released 2026-10-31 — propose, review, create (owner-authorized; SCHEDULE D-54, D-57):** the first release in which a person can propose work (an artifact built by their own prikk, held for review; nothing sealed or merged), review it (comments and decisions), and create a repository (empty, or from a maintainer's archive); the transport's read side and the have-list; `planeter-client` (clone, fetch, propose; through crates.io and as source); recovery of a repository a write left unfinished; the prikk floor 0.54.0 and the image on Debian 13, run before it is shipped; breaking: the verify API's removed fields, the change API's `assurance`, the proposal bounds' defaults | A2 (part), A3 (part) | **released 2026-10-31** (tag `0.5.0` on `1213f71`; GitHub release; ten crates); content in `CHANGELOG.md` |
| **0.6.0** | 0.6.0 | **Released 2026-11-14 (owner-authorized; SCHEDULE D-70…D-77):** the prikk floor **0.57.0** (breaking prerequisite: new repositories are format 8) and the re-baseline on 0.56/0.57 (a failed accept is judged by evidence; the readers for `sync pending`, the unreached-content finding and an import's refusal); **Japanese** signed off by the owner and offered by default; **languages as data** (`planeter-i18n`, the eleventh crate; BCP 47 negotiation; a menu from four languages; `planeter-i18n-sheet`); the framework's rejections answered in the project's own pages and JSON; `ammonia` 4.2.5 and `rusqlite` 0.41.1 (SQLite 3.54.1), no advisory open and none ignored; the declared minimum compiler 1.89.0; no new feature for proposals, review or creation | A2 (part), A3 (part) | **released 2026-11-14**; content in `CHANGELOG.md` |
| **0.7.0** | 0.7.0 | **Released 2026-11-18 (owner-authorized; SCHEDULE D-78…D-90):** *see what you are asked to approve* — the **file-by-file review view** of a proposal (RFC 005 D-4; the changes page, a page for each file's diff, the JSON under `…/changes`, in English and Japanese, the Japanese read and accepted by the owner), and the two release-gate tools pinned (IS-58); the prikk floor stays **0.57.0** and the minimum compiler 1.89.0; no new setting, no schema change; nothing that changes who may move a branch | A3 (review) | **released 2026-11-18**; content in `CHANGELOG.md` |
| **0.8.0** | 0.8.0 | **Released 2026-11-21 (owner-authorized; SCHEDULE D-91…D-105):** *land reviewed work* — **landing by delivery** (RFC 008): a maintainer's own sealed history is delivered to the forge (`planeter-client deliver`; the whole repository is staged in a scratch repository that trusts only the keys the repository already trusts, checked against a written rule, reported, and — after the maintainer confirms — installed as the project's branch `heads/main`), the open proposals stay open (their pending work is made again from the artifacts the server kept), proposals whose work is in that branch show as **landed** and their changes can be looked at, a fresh clone has the delivered branch exactly, and the page says who delivered. The forge still holds no key. Also: the prikk floor **0.58.0** (breaking prerequisite; new accept cost constants), the client's per-clone freshness record (IS-62), the container build's BuildKit pin to v0.34.2 (IS-60), the JSON-reliance test; the Japanese of the release was read and accepted by the owner on 2026-11-21. **Out (see "After 0.8.0"):** a forge key, added or rotated maintainer keys, required approvals, more than one followed branch, web one-click, any forced or rollback delivery. | A3 / B1 | **released 2026-11-21**; content in `CHANGELOG.md` and `docs/deliveries.md` |
| **0.9.0** | 0.9.0 | **Released 2026-11-25 (owner-authorized; SCHEDULE D-110…D-122):** *the keys a repository trusts, readable and addable* — **maintainer keys after creation** (RFC 013): the repository and history pages and the `refs` JSON list every trusted key with one sentence of how it came (`repo_key_events`, filled for existing repositories by a one-time background pass at the first start), `planeter operator key add` (the server stopped, the process lock, the repository's write lease, exit codes 0–5, a public reason), one bound of 64 keys with the slots shown on the creation page, creation's check of a carried key's id (PK-93); **no key can be removed, retired or revoked, and a delivery cannot add one** (RFC 013 D-3 stays gated on prikk's trust design). Also: the server says "listening" only after it has bound the socket and a taken port is reported as such (IS-70), `url` 2.5.9 (IS-68), the release chain's glibc step without a broken pipe (IS-67; rehearsed), tests that state orderings, not milliseconds (IS-69), the base image on the 2026-11-23 Debian 13.8 index. The prikk floor stays **0.58.0**; the 37 Japanese messages of the release were read and accepted by the owner on 2026-11-25. **Out (see "After 0.10.0"):** removing or revoking a key, adding one by a delivery, accounts and sign-in management. | A3 / B1 | **released 2026-11-25**; content in `CHANGELOG.md` and `docs/keys.md` |
| **0.10.0** | 0.10.0 | **Released 2026-11-28 (owner-authorized; SCHEDULE D-121…D-152):** *accounts you can make and read* — **RFC 014 step 1**: `planeter operator account …` and `token …` beside the running server (accounts, passwords, roles, provider links, tokens that always end, disable-never-delete), the account's own log (typed events, written in the reader's language), the sign-in provider's settings (a provider on a private address for one host and port, `PLANETER_SESSION_HOURS`, `PLANETER_LOCAL_PASSWORDS=off`), `docs/accounts.md`; planeter's sign-in code **tested with sui-id 0.92.0 on 2026-11-27** (in process; not through a running server; limits on the page); the provider layer returns an email only when it is verified. Also: **IS-74 and IS-75** (a read, an export or a changes page is not refused because a file vanished while the store was walked) and the maintainers' gates (RFC 010 Amendment 1: three tiers, derived limits, a snapshot, CI with the pinned prikk). The prikk floor stays **0.58.0**; **the 160 new Japanese messages were read on 2026-11-28 by the project's architect (an AI assistant, not a native speaker) on the owner's delegation, 35 corrected and 3 signed ones corrected for one word, none flagged.** **Out (see "After 0.10.0"):** the pages where a person makes their own tokens and changes their password, provisioning, a private certificate authority for the provider. | A3 / B1 | **released 2026-11-28**; content in `CHANGELOG.md` and `docs/accounts.md` |
| **0.11.0** | 0.11.0 | **Released 2026-12-02 (owner-authorized; SCHEDULE D-158…):** *a compatibility release, kept small on purpose* — the prikk floor moves to **0.60.0** (a breaking prerequisite: the container image carries it; an older prikk makes the server refuse to start, naming the floor); planeter reads prikk 0.60.0's `received_unadopted[]` (the Verification page lists history received under a key the repository has not adopted apart, and a repository created with a key left out is still reported *not verified*; **0.10.0 had that wrong on 0.60.0**), the delivery rule counts it too, `PrikkError::Command` carries the `refusal-v1` id (`lock-conflict` is read beside the words), and the maintainers' heat tooling and IS-77/IS-78 are closed. **No new feature**; RFC 014 step 2 is 0.12.0. | A3 / B1 | **released 2026-12-02**; content in `CHANGELOG.md` |
| **0.12.0** | 0.12.0 | **Released 2026-12-07 (owner-authorized; SCHEDULE D-160, D-184, D-185)** (scoped 2026-12-02, SCHEDULE D-160; RFC 014 Amendment 2): *a person looks after their own access* — **RFC 014 step 2**: the pages `/account`, `/account/tokens` (a name, a scope, a required expiry, shown once, revocable; a sign-in within 15 minutes is needed to make one), `/account/password`, `/account/sessions` and `/account/log`, in English and Japanese, session-only (no token of any scope reaches them), one design with the operator's commands; **sessions are stored as hashes, with a public handle, a last-used time and a bound** (**everybody signs in once more at the first start**). Also: the maintainers' gate prints and checks the versions of its tools (IS-79) and the client's counted messages, refusal reasons and four hints are put right (IS-64, IS-61, IS-65). **Not in it, on purpose:** provisioning and a collaborators page (step 3, the release after), tokens restricted to chosen repositories and the "my repositories" page (IS-7), an account JSON API (no client could call it), RFC 013 D-3 (keys by prikk's statements). **Added 2026-12-02 (D-162) and 2026-12-04 (D-174): the prikk floor moves to 0.63.0** (a breaking prerequisite): new repositories are format 10, which 0.62.0 and earlier cannot open; hosted repositories at 8, 9 and 10 keep their format through a delivery; planeter names every format it makes, never prikk's default, and never upgrades one. **And two faults of long standing are fixed:** the sandbox did not work on Debian- or Ubuntu-based x86_64, the published image included (every release to 0.11.0; RFC 010 Amendment 3: the server proves its sandbox, and the release runs what it publishes), and with a provider on another site the first browser sign-in could be refused (RFC 014 Amendment 3). The prikk binary is checked against a checksum in the tree. | A3 / B1 | **candidate**; content in `CHANGELOG.md` |
| **0.12.1** | 0.12.1 | **Released 2026-12-08 (owner-authorized; SCHEDULE D-186, D-187, D-194; RFC 014 Amendment 4; `release-0-12-1-handoff-v1.md`):** *what 0.12.0 left rough, mended* — a patch: the account pages' four display details and a last-used time that cannot precede its start; **a link from another site no longer arrives signed out** (a content-free same-site hop; every cookie stays `Strict`); the first start checks the disk before it rewrites the database and says so; the client's remedy by quota; documents; sui-id 0.97.1 measured. No schema, floor or setting change | A1 | authorized; in hand |
| **0.12.2** | 0.12.2 | **Released 2026-12-12 (owner-authorized; SCHEDULE D-199, D-201…D-204; `release-0-12-2-handoff-v1.md`):** *nothing is removed or granted on a stale answer* — a patch for three faults in released versions, found by the 0.13.0 audit: only a completed delivery removes a previous generation; a session is opened, and a person's password changed, only for an account still as verified; a failed `COMMIT` rolls back. No feature, no schema change, floor 0.63.0. |
| **0.13.0** | 0.13.0 | **Released 2026-12-16 (owner-authorized; SCHEDULE D-198…D-225; RFC 016 stage 1):** **Scoped again and decided 2026-12-10 (SCHEDULE D-197, D-198; RFC 016 stage 1; `rfcs/handoffs/016-storage/scope-0-13-0-v1.md`):** *the storage under everything, behind one interface, with no change of what anything does* — the architect's audit and RFC 016 Amendment 1 (accepted by the owner) first, then the equality look, the SQLite engine crate, the whole operations and the conformance suite; **the database file is untouched, so 0.12.1 can open it; the schema version is the next release's**; the single lock stays; **more than one connection is a later step of its own**; then PostgreSQL (stage 2) | A1 | scoped |
| **0.14.0** | 0.14.0 | **Released 2026-12-26 (SCHEDULE D-226, D-236; scoped 2026-12-19, `rfcs/handoffs/010-upstream-and-supply-chain-maintenance/prikk-0-68-0-floor-handoff-v1.md`; owner-authorized for tag and publication, D-227; the candidate: `release-0-14-0-candidate-handoff-v1.md`):** *a compatibility release, kept small on purpose* — the prikk floor moves to **0.70.0** (PK-106 to PK-115; the reason is prikk's GHSA-mpvf-89j5-w9rv: 0.61.0 to 0.69.0 can store a maintainer signature forged under a retired key's id from an altered archive); a tag in an archive is shown as a tag; the Verification page shows branches that prikk set aside; `fetch` no longer blames the server for a tag's missing number; `ammonia` 4.2.7; the read-cost table is re-validated on 0.70.0; no schema, no new setting. **Requires prikk 0.70.0 or later; the image carries it.** | A1 | released |
| **0.15.0** | 0.15.0 | **Released 2026-12-28 (SCHEDULE D-239, D-247, D-248, D-250; scoped 2026-12-26, `rfcs/handoffs/016-storage/scope-0-15-0-v1.md`; the split accepted, D-240; the candidate: `rfcs/handoffs/010-upstream-and-supply-chain-maintenance/release-0-15-0-candidate-handoff-v1.md`):** *the database knows its own version* — one table, migration 1 = the schema of 0.14.0, every open brings the file to the version the program knows or refuses a newer one; adoption proved on a corpus of databases made by the real releases; **nothing else in the file changes, so 0.14.0 still opens it**; no setting, page, route or dependency, and at most four start-up messages (English and Japanese). **The split from 0.16.0 was accepted by the owner 2026-12-26 (D-240).** **Built as scoped:** `schema_migrations`, migration 1, one open for every program (the server and each operator command), a newer file refused before any write, the account step run once and linear (IS-139), four messages. **Requires prikk 0.70.0 or later** (unchanged). | A1 | candidate |
| **0.16.0** | 0.16.0 | **Released 2026-12-30 (SCHEDULE D-248, D-252, D-265; the candidate: `rfcs/handoffs/010-upstream-and-supply-chain-maintenance/release-0-16-0-candidate-handoff-v1.md`); scoped 2026-12-28 (D-248, D-252; the package: `rfcs/handoffs/010-upstream-and-supply-chain-maintenance/prikk-0-71-0-floor-handoff-v1.md`):** *the prikk floor moves to 0.71.0* — a compatibility release in the manner of 0.11.0 and 0.14.0, kept small on purpose: an archive no longer carries what was taken back (prikk 0.71.0; archives already held may, and a repository made from one keeps it); the read-cost table is **measured again, `archive export` first, and with it the two models that were last measured on 0.58.0 (the creation's `archive verify` and `archive import`, and the accept's: IS-143)** (it follows the largest stored file: 127 MiB for four 40 MiB files, 7 MiB before; **the ceiling is the operator's `PLANETER_EXPORT_MEMORY_MB`, so the result is a rule and a table for an operator who raises a bound**); the suites run under 0.71.0; the sentence in `docs/creation.md` and `deliveries.md` about the floor is made exact. **No database change** (0.15.0's file is unchanged). It comes **before** IS-131 because it is small and ready, and because the one-way release should stand alone. | floor package pushed (D-256); main red on one test (D-257, T8 first); T6, T7, F read (D-258); K, the torn containers and the unlock line read (D-262 to D-265); **the candidate is handed over (D-265)**; the tag and publication are not authorized; the candidate is built (documents and version; no date); requires prikk 0.71.0 or later (0.72.0 admitted) |
| **0.17.0** | 0.17.0 | **Candidate 2027-01-01 (no release date yet; SCHEDULE D-279; scoped 2026-12-30, D-268; the owner chose A, D-269; the tag and publication authorized when ready, D-277; the candidate: `rfcs/handoffs/016-storage/amendment-3-h-handoff-v1.md`):** *the first real change of the file* (IS-131; **RFC 016 Amendment 3, accepted 2026-12-28, D-254**): stored handle keys for the three tables that folded by SQL `lower()` (`org_roles`, `teams`, `repositories`), a handle one name across the four tables, the `account_events` append-only triggers, ties left as they are (**no sequence column**; D-255); a one-way door run **by an explicit act (`planeter operator database upgrade --yes`)**, a copy taken by the operator as the way back; the act asks for the rewrite's room too on a file of the 0.11.0 shape (A4). Packages F, G1, G2 (+ addendum), A3 and A4 read and pushed; the candidate is built (version and documents; no date). | A1 | candidate built; waits for the tag
| **M2** | next free minor | **Clone + push (keyless)**: transport ferry, fetch, push=accept+verify, client helper | A2 | **Delivered in part by 0.5.0 (read side, propose, client, creation); merging is next, on prikk 0.57.0 (below).** Originally: HELD until prikk ships RFC 155 then RFC 154 — after 0.49.0 per prikk's schedule of 2026-09-23 (owner-ruled hold, 2026-09-23; **premise overtaken 2026-10-15** — RFC 155 shipped in 0.51.0, RFC 154 unscheduled, no delta form planned; the ruling on M2's shape is pending, see `docs/STATUS.md`)** — measured on 0.46.0: push is fully keyless, but `sync build` requires a maintainer key (PK-27) and a planeter-created repo has no servable branch until RFC 154 adoption, so clone/fetch cannot land keylessly yet; M2 ships clone + push together once RFC 155/154 ship; prikk ruled `sync build` stays keyed (keyless fetch is RFC 155's verbatim whole-repository artifact; a delta form is not planned, ledger PK-36) |
| **M3** | minor after M2 | **Review + issues + merge**: change/review model, issues, merge (keyless fallback WR-5b) | A3 | planned |
| **M4** | minor after M3 | **CI**: pipelines + isolated ephemeral runners | A4 | planned |
| **M5** | minor after M4 | **Packages**: OCI + first language registries | A5 | planned |
| **B1** | ships within 0.x once prikk RFC 154 + 155 ship | **Canonical branch + one-click merge** (maintainer seals, forge adopts the fast-forward) | B1 | gated (prikk RFC 154 + 155 accepted, not yet shipped) |
| **B2** | before 1.0 | **Hosted-format durability policy** | B2 | gated (owner OQ-6) |
| **1.0.0** | 1.0 | **The familiar forge, complete**: host + transport + review + one-click merge + CI + packages + web + API, hardened, backup-tested, durability policy settled | A + B | pending A0–A5, B1, B2 **+ owner confirmation** |

> **After 0.10.0.** What is next, in no promised order: **RFC 014 step 2** (the pages where a person makes their own tokens, changes their password, sees and ends their sign-ins and reads their own log) and **step 3** (provisioning, a collaborators page), **a private certificate authority for the provider** (RFC 014 open question 4, the owner's), **a periodic check that a person still exists at the provider** (open question 7, the owner's), and then, from the earlier list: **the prikk 0.59.0 re-baseline and the trust design** (prikk's way to retire a key or to carry keys with a delivery; it is the gate of RFC 013 D-3, which is accepted as a design and not built), **the rest of accounts and sign-in management** (RFC 014: step 1 is in 0.10.0; **sui-id is the owner's preferred external provider; planeter's sign-in code has been tested with 0.92.0, in process only**; planeter stays an OIDC client), **required approvals**, **several followed branches**, a **delta delivery** (the whole history is sent each time), **the client's reasons for a refused proposal** (IS-61), **the stacked-proposal view** (IS-63: a proposal built on another loses its file-by-file view when the one under it lands; it needs prikk), **the client's counted messages without a singular** (IS-64), **the second part of IS-65** (four catalog hints that say "a smaller archive"), then **checks and CI** (Phase A4), then packages. A **third language** ships when a reviewer signs it off (the checklist is in `docs/messages-and-languages.md`); **Phase 3 of the language work** is also listed for later. Whether a **scheduled CI job should run the tests under load** (IS-69's second half) is open: it is revisited if a release run ever fails by timing again. **SSH is not planned**: transport is https behind a TLS-terminating proxy.

> **v0 → v1 is an owner gate.** All development proceeds in **v0.x**. Promoting to **1.0 requires the
> owner's clear, explicit confirmation** — green gates and feature-completeness are necessary but **not
> sufficient**. Until then, the format, APIs, and surfaces are treated as pre-1.0 (unstable, additive
> where possible), and no milestone silently crosses into 1.0.

## Release cycles

**planeter releases an application; crates.io is an install path, not the release.** A release is
**a tagged bare version plus built artifacts to deploy** (the `planeter` server binaries and a container
image), published as a GitHub release with build attestations. **Amended 2026-09-23 (owner-ruled):** the
nine `planeter-*` crates (ten since 0.5.0, which adds `planeter-client`) are *also* published to crates.io at each release so operators can
`cargo install planeter`, matching prikk/stikk/brygge — but the deploy artifacts remain what a release
*is*; crates.io never substitutes for them (it cannot carry the prikk + bubblewrap prerequisites the
container does). `planeter-runner` stays unpublished until M4.

- **A0 is pre-release; the first release is M1 (0.1.0).** The workspace stays `0.0.0` through foundations
  (the "0.1.0-dev" milestone); **nothing is tagged until M1** ships the first usable product
  (host + browse + auth = A0 + RFC 002 + RFC 003). The version is set to `0.1.0` at the M1 tag.
- **0.1.0 means "genuinely usable", not "preview" (owner-confirmed 2026-09-23).** The read/host spine is
  built and runnable, but two increments were deliberately deferred behind seams during A1 and must land
  **before** the tag so the first release matches the M1 promise. The **M1 pre-tag checklist**:
  1. **Auth crypto** behind the RFC 002 seams — **done 2026-09-23** (`d3fa61b`): Argon2id password
     hashing, constant-time SHA-256 token hashing + minting, and OpenSSH ed25519 key parsing, through the
     supply-chain review (+15 crates; `ssh-key` rejected for locking the unfixable RUSTSEC-2023-0071
     `rsa` into the lockfile). **OIDC/SSO is deferred past 0.1.0 (owner-ruled 2026-09-23)**: its
     verifier needs a JWT stack (`ring`, a license exception) *and* an outbound HTTP client behind the
     egress guard — RFC 004's design — so it lands as a configured integration in 0.2.x; the
     `OidcVerifier` seam stays. 0.1.0 auth = local passwords + scoped tokens + ed25519 SSH keys. **Landed
     2026-09-24 (unreleased):** OIDC on `jsonwebtoken`'s RustCrypto backend with a scoped, justified
     ignore of RUSTSEC-2023-0071 (public-key verification only), provider traffic via a confined `curl`
     through the egress guard — the owner-ruled shape. Released in 0.2.0. **Backend changed 2026-10-29
     (D-50, by the owner's delegation): `jsonwebtoken` on `aws_lc_rs`; the `rsa` and `crypto-bigint` crates and the ignore are gone.**
  2. **A persistent store** — **done 2026-09-23** (`94e922d`): SQLite (`rusqlite`, bundled; +16 crates,
     deny/audit clean) behind all four traits — `RepositoryStore` / `MembershipStore` (planeter-store)
     and `AccountStore` / `CredentialStore` (planeter-auth) — over one shared `SqliteDb` (WAL, idempotent
     schema; each crate applies its own tables). Same invariant tests as the in-memory stores plus a
     reopen-persistence test. The `planeter` binary now runs on `PLANETER_DB` (default `./planeter.db`).
  3. **`release.yml`** — **done 2026-09-23**: on a bare-version tag → gates (tag == version, fmt,
     clippy, test, deny, audit, ENF-2, layering) → the `planeter` server for Linux x86_64 + aarch64
     (tarball + sha256 + build-info, **build-provenance attested**) → a `linux/amd64`+`arm64` container
     image on `ghcr.io/prikk-vcs/planeter` built from the prebuilt binaries with checksum-verified
     prikk 0.46.0 + bubblewrap baked in (attested) → the GitHub release with notes from the tag's
     `CHANGELOG.md` section. Linux-only by design (the sandbox is bubblewrap). Procedure:
     `docs/RELEASING.md`. The `planeter-runner` binary ships at M4 (CI), not here.
  4. The `planeter` binary drops its preview label once 1–2 are wired — **done 2026-09-23** (it now
     announces only its address and database).

  **All four done, and 0.1.0 shipped (2026-09-23).** The release run's `publish` job failed on an
  artifact-download defect (fixed for future releases in `fedf904`); the GitHub release was created by
  the documented fallback from the run's own checksum- and attestation-verified assets. The nine crates
  were published to crates.io in dependency order (the new-crate rate limit paced the last four).
  The tag itself remains owner-only.
- **Milestone-driven minors** (M1 was `0.1.0`; later milestones take the next free minor). A minor ships only when its gates are green
  (fmt · clippy `-D warnings` · test · `cargo-deny`/`cargo-audit`), its security invariants hold
  (notably **ENF-2**: the default build links no forge-seal path — CI-checked), and the threat model is
  updated if the release touched a sensitive surface.
- **The read/host spine ships early and often.** M1 is a genuinely usable product; later minors add
  capability without a big-bang.
- **While M2 is held (owner-ruled 2026-09-23), the read side keeps shipping:** the browse
  **web UI** (server-rendered pages over the same `ReadService` and `authorize()` gate as the API, with
  cookie sessions + CSRF — closes RFC 003's "API-not-UI" deviation) and the real **egress guard** landed
  2026-09-23. **Released as 0.1.1 the same day** (signed tag; the release workflow completed
  unaided; nine crates on crates.io), with the login throttle (C-2b) and threat model v0.2.
  **0.2.0 (2026-09-24, owner-authorized)** followed with the auth increment — trusted reverse proxies,
  the per-client-IP throttle and OpenID Connect SSO — after a full documentation audit. **Minors are
  no longer pre-assigned to milestones**: a milestone takes the next free minor when it ships, so M2
  is "the next minor after 0.2.0", not "0.2.0".
- **Track B ships when ready, within 0.x** (gated on prikk shipping RFC 154/155); not a blocker for its
  neighbours.
- **Security releases are out-of-band.** A dependency advisory or a threat-model control failure triggers
  a prompt patch release.
- **Runtime prerequisites are release notes, not code:** **prikk ≥ 0.71.0** (the version pin, raised to 0.71.0 (0.71.0's `archive export` leaves out what was taken back, a first adoption of a history that fails `verify` is refused before the first write, and the refusal ids of `archive import` change; planeter reads only `lock-conflict` of them), raised to 0.70.0 in 0.14.0 (2026-12-26: 0.61.0 to 0.69.0 stored a maintainer signature forged under a retired key's id from an altered archive or bundle (GHSA-mpvf-89j5-w9rv) and 0.70.0 refuses it before anything is written, and planeter accepts archives from people; `landings[]` gains `already_here`), raised to 0.69.0 earlier in 0.14.0 (2026-12-20: 0.69.0 lands a tag of an archive as a local tag again, which 0.66.0 to 0.68.0 refused; from 0.68.0: a received signature's time is stored as 0, which retires IS-122's cause; `archive import --adopt` keeps history holding a record no adopted key signed under `remotes/`; `verify` no longer calls a sound chain damaged beside a trust change; `cat` and `tree` read one file at a time), and before that to 0.63.0 in 0.12.0 (2026-12-04: new repositories are format 10, which has a second witness of the trust chain and which 0.62.0 and earlier cannot open), from 0.60.0 to 0.62.0 earlier in the same line (2026-12-02: `init --repository-format 8|9` and `prikk format show` are in 0.62.0; a floor at 0.61.0 would admit the prikk that makes every stage a format-9 repository), and before that from 0.58.0 for release 0.11.0, 2026-12-01 — 0.60.0 reports history received under an unadopted key as `received_unadopted`, exit 0 —, from 0.57.0 at the 0.58 re-baseline, 2026-11-19, and from 0.54.0 at the 0.56/0.57 one, 2026-11-14 — new repositories are format 8 —, before that from
  0.52.0 at the 0.54 re-baseline, 2026-10-24 — the `show <block-id>` fix and `extract` — and before that from
  0.46.0 at the 0.52.0 re-baseline, 2026-10-15, to the tested version; PK-26 as of 0.46.0 —
  it carries the `tree`/`cat`/`diff` read verbs, the 0.44.0 GHSA-px5q-233r-6hq5 import fix, the format-7
  signature union and the key-id fix), **bubblewrap** on the host (the sandbox, T4) and, for SSO,
  **curl** (the confined outbound HTTPS client behind the egress guard, 0.2.0) are documented
  deployment prerequisites of a release. **Format 7** is a breaking, explicit-only `prikk format
  upgrade` with no downgrade: a deployment keeps its serving binary at or above the format its hosted
  repositories carry, and planeter never upgrades a hosted repository without an intended act.
- **planeter re-baselines against each prikk release (owner-confirmed 2026-09-23).** prikk moves fast
  (0.43.0 → 0.46.0 in six days). For every prikk release: bump the pin when it ships a verb planeter
  needs or a security fix; **re-verify every JSON schema planeter reads** (`schema_version` drift, PK-18)
  against the released binary; record the outcome in the dependency ledger. A pin bump lands only with
  the binary present, so the version-pinned integration tests validate against it rather than refuse
  it. Mirrors stikk's per-release rebaseline practice.
- **The release workflow** (`release.yml`, landed 2026-09-23; procedure in `docs/RELEASING.md`): on a
  bare-version tag → gates green → build binaries + container → attest → GitHub release → crates.io.
  **Tagging, publishing, and the v0→v1 promotion are owner-authorized.**

## Dependencies (on prikk and on the owner) — do not block Track A

Named so no plan silently assumes them:

- **prikk RFC 154 — trusted fast-forward ref adoption. ACCEPTED (prikk owner, 2026-09-16); **not built
  and unscheduled** (absent from prikk's 0.52.0–0.54.0 plan; ledger PK-35).** The keyless multi-maintainer canonical-branch primitive B1 depends on.
  Supersedes the old UD-6 "client-sealable-claim" ask.
- **prikk RFC 155 — the repository-complete artifact. ACCEPTED (prikk owner, 2026-09-16); **DONE —
  shipped in 0.51.0 as `prikk archive`** (whole-repository, verbatim, journaled all-or-nothing import;
  closure fix in 0.52.0; ledger PK-32–PK-34). The clone/serve/migrate substrate for B2 (`init` → adopt keys
  → `import --adopt`); `--adopt` lands only refs *absent* locally — advancing a ref is RFC 154's. R6 was
  answered by format 7's signature union (0.45.0). A delta form was asked of it and is **not planned**.
- **prikk 0.43.0 → 0.46.0 (2026-09-16 → 2026-09-22).** 0.43.0 fixed `bundle export`/`sync build` on
  delete-after-edit histories (PK-22). **0.44.0** fixed **GHSA-px5q-233r-6hq5** — a refused `bundle
  import` corrupted the receiving repository (all 0.23.0–0.43.0; exactly a relaying forge's exposure).
  **0.45.0** shipped **repository format 7** (a verified signature union — up to four counted signatures
  per object; breaking-once, explicit-only, no downgrade) and the **key-id fix** (`ed25519-<16hex>`
  default ids). **0.46.0** shipped the read verbs co-designed with planeter — `prikk tree`
  (`tree-listing-v1`), `prikk cat` (`path-content-v1`), `prikk diff` (`diff-report-v1`, RFC 153) —
  closing the RFC 003 gap catalogue except blame. **⇒ planeter's version pin is prikk ≥ 0.46.0**
  (dependency-ledger PK-26); the ledger v1.2 records PK-23/24/25/26. One caveat honoured: `cat
  --max-bytes` bounds bytes *written*, not memory, so planeter bounds hostile input by what it accepts.
- **UD-3 / OQ-6** — hosted-format durability (B2): **de-risked** — prikk RFC 114 §5.2 requires a tested
  migration before any format change (CI-enforced); mechanism is RFC 155 `import --adopt`.
- **OQ-2** — whether per-ref authorization anchors to a prikk-side notion or is purely planeter's (shapes
  AZ-2/WR-5). Owner-ruled.
- **OQ-4** — the exact v1 feature ceiling beyond the CAP core (wikis, discussions, boards). Owner-ruled.
- **OQ-7 / IQ-1** — reuse stikk's `stikk-prikk` layer for CR-prikk, or build independently. Dev-team
  decision, architect recommendation to evaluate reuse behind a trait.
- **UD-4 / IQ-3** — prikk local-locking sufficiency beneath planeter's per-repo serialization. Confirmed
  in the transport RFC.

*OQ-1 is settled (2026-09-15, option a): the forge holds no history-signing key by default — and, as of
2026-09-16, this is viable for **multi-maintainer** forges too, via prikk RFC 154's trusted
fast-forward adoption (a keyless forge can deny, never forge).*

---

## The RFC plan (priority and order)

Detailed per-subsystem design lives in [`rfcs/`](rfcs/) (5-folder lifecycle, per project RFC 000);
this is their **priority and order**, each mapped to the phase it serves. The architect writes each RFC
+ handoff; the dev team implements against it; the owner authorizes. **RFC 001 first** — nothing else
starts until the foundations and the layering gate exist.

| # | RFC (planned) | Serves | Priority |
|---|---|---|---|
| **001** | Foundations: prikk-integration layer (CR-prikk), the layering gate (LAY-*), multi-repo hosting & identity (DM-1) | A0→A1 | **first** |
| **002** | Authorization model — the `authorize()` contract, roles, per-ref permissions (AZ-2) | A1 | high |
| **003** | Read path & web browse — re-derivation, caching, safe rendering (RD-*) | A1 | high |
| **004** | Transport envelope + client helper — fetch/push over ferried artifacts (WR-1/2, TX-05) | A2 | high |
| **005** | Change/review model — accepted-unsealed-as-PR, review, keyless merge (WR-4/5b) | A3 | medium |
| **006** | CI + runner protocol (CIO-*) | A4 | medium |
| **007** | Package registry (RG-*) | A5 | medium |
| **008** | *(joint prikk)* Seal / UD-6 — now via prikk RFC 154 adoption + RFC 155 artifact | B1 | parallel, gated (prikk 154 accepted) |
| **009** | Hosted-format durability policy (OQ-6/UD-3) | B2 | before 1.0 |
| **010** | Upstream tracking and supply-chain maintenance: the re-baseline procedure, the checked floor, the supply-chain gate at every project event, pinned build chain, build identity (accepted 2026-10-15) | all (maintenance) | with the 0.3.0 candidate |

**Where the pipeline stands (2026-09-24):** RFCs 001–003 are shipped (`rfcs/done/`, M1 0.1.0 and the
0.1.1/0.2.0 read-side increments); **RFC 004 is held** until prikk ships RFC 155 then 154; 005–007 wait
on 004; 008/009 are gated on the same prikk RFCs. Meanwhile planeter re-baselines against each prikk
release (0.47.0 next: PK-30/31 — the handoff is written, `rfcs/handoffs/010-upstream-and-supply-chain-maintenance/`, held until the binary
ships) and keeps the read side and the records current. **Team migration (owner-directed 2026-09-24):**
the architect and dev-team roles below pass to a high-capability and a mid-capability agent; the
architect's hand-over is `docs/STATUS.md` (read first), `rfcs/handoffs/README.md` (handoff status and
the v1 quarantine), `docs/UPSTREAM.md` and `docs/dependency-policy.md`. The first assignment is the
0.47.0 re-baseline (owner ruling). **Update 2026-10-15:** prikk is at 0.52.0, so that handoff is
re-issued as v2 against it (`rfcs/handoffs/010-upstream-and-supply-chain-maintenance/prikk-0-52-0-rebaseline-handoff-v2.md`); the hold's
premise is overtaken (RFC 155 shipped, RFC 154 unscheduled) — see `docs/STATUS.md`.

## Method & roles (project rules §Workflow)

The **architect** (High-Capability Model) writes the schedule, the RFCs and their handoffs, and manages
release cycles. The **dev team** (Mid-Capability Model) implements against the handoffs and returns
review packages. The **owner** authorizes releases, tags, and the owner-only decisions (the OQs above).
Both architect and dev team are authorized to commit and push. Entry points are surfaced to the owner as
file paths, so the owner manages at low cost: this roadmap, and [`rfcs/README.md`](rfcs/README.md).
