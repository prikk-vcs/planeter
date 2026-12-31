# planeter

**The forge for the [prikk](https://github.com/prikk-vcs/prikk) version-control system** — the web
service that hosts prikk repositories and the collaboration around them: repositories, review, issues,
CI, and packages.

<!-- At each release, in this order, the date last: edit the version and date in the status line below, and add one row (the newest first) to "Releases" under "What works today". Nothing else of the release goes in this block: the changelog is the record. -->
> **Status: v0 — 0.17.0 (a release candidate until it is tagged).** planeter hosts and serves prikk repositories (many repositories, a browse UI and a read API, sign-in with
> local passwords or SSO, scoped tokens, per-repository authorization), lets a signed-in person **propose** a change (held for review; no branch moves),
> **review** it and **create** a repository, and lets a maintainer **land** work by delivery with their own key. **The forge holds no key.** `planeter-client` is the
> separate program for a person's own computer. It **requires prikk 0.71.0 or later**. Before you upgrade, read the [changelog](CHANGELOG.md)'s
> "Before you upgrade" for the release you are going to. **1.0 is an explicit owner gate.**
> Releases: [what each one was](#releases) · [`CHANGELOG.md`](CHANGELOG.md) · plan: [`ROADMAP.md`](ROADMAP.md).

## Overview

planeter is to prikk what a forge like Forgejo is to Git: prikk is the local, offline version-control
system; **planeter is the hosting layer above it.** It exists so that prikk can stay a lean, offline
CLI — planeter **carries the hosting weight prikk deliberately refuses** (network, many repositories,
accounts, authorization), and builds it all on prikk's stable command surface, not its internals.

## What makes it different

- **The forge holds no history-signing key.** A push ingests *author-signed* patches keyless; a merge is
  a maintainer's *own* seal. A compromised planeter can **deny** history but can never **forge** it —
  the property a *prikk* forge exists to offer over a Git one. (Enforced construction-level: the
  forge-signing path is an off-by-default build feature, checked absent in CI.)
- **A canonical branch many maintainers advance, keyless.** The forge holds `main` by *adopting*
  trusted-maintainer-signed fast-forward advances (prikk RFC 154) — multi-maintainer, always-on, no
  forge key.
- **Built on prikk's CLI, never its unstable crate.** planeter drives prikk as a sandboxed subprocess
  over its machine-readable read surface and artifact exchange, and re-derives every repository fact
  from prikk (prikk stays the source of truth).
- **Familiar, but lean.** Repositories, clone/push, change review and merge, issues, CI, and a package
  registry — the recognizable loop — while leaning on established standards and deferring the genuine
  frontier (federation, portable identity, built-in AI).
- **Vendor-neutral groundwork.** The standards, proposals, and guidelines planeter is built on are
  documented separately in [forge-commons](https://github.com/kos-commons/forge-commons).

## Getting started

**Runtime prerequisites** (Linux only — the sandbox is bubblewrap): a `prikk` binary **≥ 0.71.0** and
`bwrap` and `prlimit` (util-linux) on `PATH`, plus `curl` if you enable SSO. planeter refuses to start
without `prlimit`. The container image bundles all of them. **Which prikk it has been tried with:** 0.71.0 (the floor, and the prikk of the image) and 0.72.0; planeter 0.11.0 was tried with 0.60.0 only. **A hosted repository keeps its format:** planeter makes new repositories at format 10 and a delivery leaves a repository in the format it has (8, 9 and 10 are hosted); it never runs `prikk format upgrade` (that is the operator's act, on a stopped server; it goes to 10 and has no way back). prikk 0.62.0 and earlier cannot open a format-10 repository. **Restore a repository's `.prikk` whole:** a part taken from another time makes prikk's `verify` and `doctor` fail (`PRIKK-TRUST-CHAIN-BROKEN`), and the repository's pages say it failed.

Reads are admitted by estimated memory: set `PLANETER_PRIKK_MEMORY_BUDGET_MB` for the host (default a
quarter of its memory, between 256 MiB and 8 GiB; 7/8 of it — the heavy pool, beside a small light pool for
cheap reads — should be at least 4.1 × the largest repository you will `verify`). A read that cannot fit
its pool is answered `422 too_large`; see
[`docs/RELEASING.md`](docs/RELEASING.md).

Install one of:

- **Container:** `ghcr.io/prikk-vcs/planeter:<version>` (`linux/amd64` + `linux/arm64`; persist
  `/var/lib/planeter`). It needs security options a plain `run` does not give: the commands are in
  [`docs/container.md`](docs/container.md).
- **Release tarball:** Linux x86_64 / aarch64 builds on the
  [releases page](https://github.com/prikk-vcs/planeter/releases), each with a `.sha256` and a
  build-provenance attestation (`gh attestation verify … --repo prikk-vcs/planeter`).
- **crates.io:** `cargo install planeter --locked` — an install path, not the release artifact (it
  cannot carry the prerequisites above).

**On your own computer** (a person with their own prikk and keys): `cargo install planeter-client --locked`, or build it from source
(`cargo build -p planeter-client --release --locked`). 0.5.0, 0.6.0, 0.7.0, 0.8.0, 0.9.0 and 0.10.0 ship the client through crates.io and as source; release-asset binaries of it
are not part of this release. See [`docs/client.md`](docs/client.md).

Run it:

```sh
PLANETER_ADDR=127.0.0.1:8080 PLANETER_REPOS_ROOT=./planeter-repos PLANETER_DB=./planeter.db planeter
```

planeter speaks plain HTTP and is built to sit behind a TLS-terminating reverse proxy: declare the
proxy in `PLANETER_TRUSTED_PROXIES` (a non-loopback bind is refused without it), serve raw file
downloads from a different host (`PLANETER_CONTENT_ORIGIN`; a non-loopback planeter refuses to start
without one), and set the `PLANETER_OIDC_*` variables for SSO. `planeter --help` lists every variable;
deployment notes are in [`docs/RELEASING.md`](docs/RELEASING.md).

**Storage.** planeter keeps its records (accounts, sign-ins, proposals, reviews, deliveries) in **SQLite**: one file, named by `PLANETER_DB`, no database
server to run, one server process. That is the right start for a team and **the only engine today**; it is not meant to stay the only one. All persistence is
being put behind one interface of whole operations ([RFC 016](rfcs/accepted/016-storage.md), accepted), so that **PostgreSQL** can be chosen by configuration for a
service many people use at once (SQLite stays the default), then **MariaDB**, and later, at lower priority, **several server instances** (a shared database is a part of that, not all of it:
for one, the login throttles are kept in each process). None of PostgreSQL, MariaDB or several instances exists yet; the order and the reasons are in the
[roadmap](ROADMAP.md#storage-and-scale-the-owners-direction-2026-12-04-schedule-d-168).

## What works today

- **Hosting** (RFC 001): repositories created and served over a bubblewrap-sandboxed prikk. The forge
  holds no signing key, and CI proves the default build has no forge-seal path.
- **Browse** (RFC 003): a web UI and a JSON read API — history, changes, directory trees, files, raw
  downloads, refs and verify status — always re-derived from prikk, rendered through a strict sanitizer
  and CSP, and honest about what prikk verified versus what the forge merely approved.
- **Auth** (RFC 002): local passwords (Argon2id), OpenID Connect SSO (accounts linked administratively),
  scoped tokens, ed25519 SSH keys, sessions (kept as hashes) with CSRF protection, per-account and per-IP login
  throttles; one pure, default-deny `authorize()` consulted on every path.
- **Propose, review, create** (RFC 004, RFC 005): a signed-in person who may propose sends work built by their own prikk
  (`prikk sync build`); the server checks and accepts it as a **proposal** — held for review, **nothing sealed, merged or published**.
  Reviewers comment and record a decision per revision (approve or request changes); nothing here merges or blocks anything. A person can
  create a repository through the pages or the API, empty or from a maintainer's archive. A repository left unfinished by a write is
  recovered by the server when every witness agrees, or by an administrator by a written, recorded procedure.
- **Clone, fetch, propose from your computer** (RFC 004): `planeter-client` ([`docs/client.md`](docs/client.md)) — separate from the
  server, holds no key and signs nothing, https only; **only the maintainer keys you type are trusted**.
- **The file-by-file view** (RFC 005 part 6): each revision of a proposal links to a page of the files it changes and a page of each file's diff (and the same as JSON under `…/revisions/{seq}/changes`), compared with the revision's own base and rebuilt by prikk from the patches; names and text are shown display-safe, a view is bounded in time, memory and size, and nothing in it is signed ([`docs/proposals.md`](docs/proposals.md)).
- **Landing by delivery** (RFC 008, [`docs/deliveries.md`](docs/deliveries.md)): `planeter-client deliver` sends a maintainer's own sealed repository to be checked; if it
  continues the project's branch and is signed only by keys the repository already trusts, the report says what would change (the open proposals that stay, those that
  land, those that cannot be kept), and **after the maintainer confirms** it becomes `heads/main`, with the open proposals made again from the artifacts the server kept. A refusal changes nothing and
  says what to do. The repository's pages say who delivered; a landed proposal's changes are shown from the sealed history. A fresh clone has the delivered branch exactly.
- **Maintainer keys** (RFC 013, [`docs/keys.md`](docs/keys.md)): the repository and history pages (and `trusted_keys` in the `refs` JSON) list the keys the repository trusts and how each came (creation, the server's operator, a delivery, or not recorded); with the server stopped, the operator adds one with `planeter operator key add`, with a reason everyone who can see the repository reads. A key is never removed (prikk cannot do it without breaking `verify`); at most 64 keys, and the creation page says how many slots are left.
- **Accounts and tokens** (RFC 014 step 1, [`docs/accounts.md`](docs/accounts.md)): the person who runs the server makes accounts and their access tokens with `planeter operator account …` and `planeter operator token …` (beside the running server; a password is never an argument, a token is shown once and always ends, disabling an account refuses its sign-ins and tokens at once and nothing is deleted); a sign-in provider (OpenID Connect) is linked by `(issuer, subject)` only, never by email; `PLANETER_SESSION_HOURS` sets how long a sign-in lasts; `PLANETER_LOCAL_PASSWORDS=off` leaves the provider as the only way in. The page says what the provider told us and what was measured (sui-id 0.92.0, with its limits), what it risks to allow a provider on a private address, and that a person disabled at the provider must be disabled here too.
- **Your account** (RFC 014 step 2, [`docs/accounts.md`](docs/accounts.md)): signed in with a browser, a person makes, lists and revokes their own access tokens (a name, a scope, a required expiry; shown once; a sign-in of the last 15 minutes is needed to make one), changes their password, sees and ends their other sign-ins, and reads their own log. No token reaches these pages, and there is no API for them.
- **Languages** (RFC 012): English and Japanese (signed off by the owner on 2026-10-31, and read again on 2026-11-14, on 2026-11-17, on 2026-11-21 and on 2026-11-25, the last time with the 37 messages of the maintainer keys; **the 160 messages of 0.10.0's accounts and sign-in were read on 2026-11-28 by the project's architect, an AI assistant that is not a native speaker of Japanese, on the owner's delegation: 35 corrected, 3 signed ones corrected for one word, none flagged; the 3 messages of 0.11.0's Verification and stage pages were read by the same reader on 2026-12-02, none flagged; the 131 messages of 0.12.0 (a person's own access pages and the client's changes) were read by the same reader on 2026-12-06, 5 corrected, none flagged**) — the pages, the API's error messages and `planeter-client`; a caller who does not ask is English.
- **Not yet:** PostgreSQL or MariaDB instead of SQLite, several server instances (see *Storage* above), removing, retiring or revoking a maintainer key, adding one by a delivery, tokens limited to chosen repositories, provisioning and a collaborators page (RFC 014 step 3), a statement of verification on the file, folder and branch views, the content API and raw files ([`docs/keys.md`](docs/keys.md)), a provider asked for the password again when planeter asks for a recent sign-in, a second factor (the provider's job) or email recovery (never in planeter), a private certificate authority setting of planeter's own (one added to the system's store is honoured), a periodic check that a person still exists at the provider, required approvals, several followed branches, a delta delivery (the whole history is sent each time, up to
  `PLANETER_IMPORT_MAX_MB`), a web form for delivering (a browser cannot sign), issues, checks and CI, packages. SSH is not planned: transport is https behind your
  reverse proxy. The [roadmap](ROADMAP.md) has the order and the reasons.

### Releases

One line each; the [changelog](CHANGELOG.md) is the record, and its "Before you upgrade" is what to read first. *prikk* is the floor the release needs.

| Release | Date | What it is | prikk |
|---|---|---|---|
| 0.17.0 |  | **The first release whose database change an older program cannot undo (schema version 2): a handle is one name in one namespace.** The engine now holds the rule that an organization, a team or a repository owner cannot take a name that an account holds, whatever its case (nothing a person can do today breaks it); the lower-case form is stored, and the account log is append-only in the engine. **A start on an old file does not run it:** stop the server, take a copy of the database, run `planeter operator database upgrade --yes` (the way back is the copy; 0.15.0 and 0.16.0 refuse the new file, 0.14.0 is not supported on it). Nothing else changes for a person. | 0.71.0 (unchanged) |
| 0.16.0 | 2026-12-30 | A compatibility release: the prikk floor moves to 0.71.0 (an archive leaves out what was taken back; the import waits for the disk once per chunk); one cost constant moves (a 100 MiB archive now needs 710 MiB of the heavy pool); the server clears the five locks a failed archive export leaves; the recovery no longer waits for a person at a harmless incomplete end of an object container; prikk 0.72.0 is admitted. No database change. | 0.71.0 |
| 0.15.0 | 2026-12-28 | Groundwork for the storage plan, no feature: the database file knows its own version (one new table, `schema_migrations`; every program that opens it brings it up to date or refuses a newer one, and says so); a start on a current file no longer rewrites a flag per account (16 minutes at 100,000 accounts before). Nothing a person sees changes; 0.14.0 still opens the database. | 0.70.0 |
| 0.14.0 | 2026-12-26 | A compatibility release: the prikk floor moves to 0.70.0 (archives could carry a maintainer signature forged under a retired key's id); a tag in an archive is shown as a tag; the Verification page lists the history prikk set aside. **Do not move a hosted repository to format 11.** | 0.70.0 |
| 0.13.0 | 2026-12-16 | Groundwork, no feature: storage behind one interface in a new crate, `planeter-store-sqlite`. Every `planeter-*` library crate has breaking changes. | 0.63.0 |
| 0.12.2 | 2026-12-12 | A patch **everyone should take**: a fault that could destroy the kept or only copy of a repository after a delivery, and a sign-in that survived a password change or a disable. | 0.63.0 |
| 0.12.1 | 2026-12-08 | A link from another site arrives signed in; the first start of an upgrade checks the disk before it rewrites the database; two advisories on `serde_json`. | 0.63.0 |
| 0.12.0 | 2026-12-07 | A person looks after their own access (tokens, password, sign-ins, log under **Your account**); **everybody signs in once more**; works on Debian- and Ubuntu-based x86_64 (0.1.0 to 0.11.0 did not). | 0.63.0 |
| 0.11.0 | 2026-12-02 | A compatibility release: prikk 0.60.0; history received under a key the repository has not adopted is listed apart on the Verification page. | 0.60.0 |
| 0.10.0 | 2026-11-28 | Accounts the operator can make and read (`planeter operator account`, `token`); a sign-in provider can be the only way in; two availability faults fixed. | 0.58.0 |
| 0.9.0 | 2026-11-25 | Maintainer keys you can see and, as the operator, add. | 0.58.0 |
| 0.8.0 | 2026-11-21 | Landing by delivery: a maintainer seals work with their own key and `planeter-client deliver`s it. | 0.58.0 |
| 0.7.0 | 2026-11-18 | The file-by-file view of a proposal. | 0.57.0 |
| 0.6.0 | 2026-11-14 | prikk 0.57.0; Japanese signed off; two advisories closed. | 0.57.0 |
| 0.5.0 | 2026-10-31 | The first release in which a person can propose work, have it reviewed, and create a repository. | 0.54.0 |

## Following the design

The design set is the contract the code is built against ([`CONTRIBUTING.md`](CONTRIBUTING.md) says how
work moves through it; [`SECURITY.md`](SECURITY.md) how to report a vulnerability):

- **[`docs/STATUS.md`](docs/STATUS.md)** — where the project is right now: the hold, what is pending on
  whom, the issue register. Read first.
- **[`ROADMAP.md`](ROADMAP.md)** — the wide perspective: milestones M0→1.0, release cycles, the v0→v1
  owner gate, and the prikk dependencies.
- **[`rfcs/README.md`](rfcs/README.md)** — the RFC pipeline (001–009, all accepted with handoffs;
  001–003 shipped), in priority order.
- **[`docs/SCHEDULE.md`](docs/SCHEDULE.md)** — the plan beneath the roadmap, without dates: themes, plans in
  order, and the issues, risks and concerns with their relations.
- **The design set** in [`docs/src/`](docs/src/):
  - `planeter-00-project-charter` — background, goals, what "done" means, constraints, who decides what.
  - `planeter-01-requirements-spec` — what the forge must do / never do / decide (v0.2).
  - `planeter-02-external-design` — the black-box surfaces (v0.2).
  - `planeter-03-threat-model` — security (a forge holds authority and takes untrusted network input) (v0.3).
  - `planeter-04-internal-design` — the white-box architecture (v0.2).
  - `planeter-prikk-dependency-ledger` — every prikk behaviour planeter relies on, and how sure we are.

## Design notes

- **prikk dependencies are tracked, not assumed.** The keyless canonical-branch, merge, relay, and
  migration paths depend on prikk's RFC 154 (accepted by the prikk owner, not yet scheduled; RFC 155 has
  shipped as `prikk archive` in 0.51.0); their implementation is **gated on the prikk binary**, while the
  read/host/auth spine (M1, shipped) needed no prikk change. See the dependency ledger.
- **Layering is a gate, not a diagram.** Dependencies point downward only; authorization is one core
  service consulted on every path; only the prikk-integration layer touches prikk — each enforced in CI.

## License

Apache-2.0 (see [`LICENSE`](LICENSE)). Author: nabbisen.
