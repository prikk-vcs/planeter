# planeter

**The forge for the [prikk](https://github.com/prikk-vcs/prikk) version-control system** — the web
service that hosts prikk repositories and the collaboration around them: repositories, review, issues,
CI, and packages.

> **Status: v0 — 0.14.0 (a release candidate until it is tagged) builds on 0.5.0, the first release in which a person can propose work, have it reviewed, and create a
> repository; the forge still holds no key.** planeter hosts and serves prikk repositories (multi-repository
> hosting, a browse UI and a read API, sign-in with local passwords or SSO, scoped tokens, per-repository
> authorization), and lets a signed-in person **propose** a change (held for review; no branch moves),
> **review** it (comments and decisions), and **create** a repository (empty, or from a maintainer's archive, trusting
> only the keys the person types). `planeter-client` is the separate program for a person's own computer.
> 0.8.0 adds **landing by delivery** (RFC 008): a maintainer seals work with their own key and runs `planeter-client deliver`; the server checks the repository
> against a written rule, says what would change, and — only when the maintainer confirms — makes it the project's branch (`heads/main`). The forge signs nothing.
> Proposals whose work is in that branch show as **landed**, and their changes can be looked at. It **requires prikk 0.58.0** (a breaking prerequisite; the 0.7.0 file-by-file view
> is unchanged).
> 0.9.0 adds **maintainer keys you can see and, as the person who runs the server, add** (RFC 013): every repository page lists the keys the repository trusts and how each came,
> `planeter operator key add` adds one with the server stopped, and the creation page says how many of the 64 key slots it leaves. **No key can be removed, retired or revoked yet,
> and a delivery cannot add one.** It still **requires prikk 0.58.0**. The 37 Japanese messages of this release were read and accepted by the owner on 2026-11-25, and none is flagged.
> 0.10.0 adds **accounts the person who runs the server can make and read** (RFC 014, step 1): `planeter operator account …` and `planeter operator token …` run **beside the
> running server**, every act is written to the account's own log in sentences its holder is meant to read, disabling an account refuses its sign-ins and tokens at the next request and
> deletes nothing, and the sign-in provider (OpenID Connect) has the settings a deployment needs: a provider on a private address, how long a sign-in lasts, and **turning password
> sign-in off**. It also fixes two availability faults in the running service (IS-74, IS-75). **There are no pages yet where a person makes their own token or changes their own password**
> (step 2). planeter's sign-in code was **tested with sui-id 0.92.0 on 2026-11-27**, in process, not through a running planeter server: the limits are in [`docs/accounts.md`](docs/accounts.md).
> It still **requires prikk 0.58.0**. The 160 new Japanese messages of this release were read by the project's architect (an AI assistant, not a native speaker of Japanese) on the owner's delegation on 2026-11-28, 35 corrected and 3 signed ones corrected for one word, and none is flagged; English is complete.
> 0.11.0 is **a compatibility release, kept small on purpose**: the prikk floor moves to **0.60.0** (the container image carries it; an older prikk makes the server refuse to start, naming the floor), and planeter reads what prikk 0.60.0
> reports for history a repository has received under a key it has not adopted: the Verification page lists it apart, and a repository created with a key left out is again reported *not verified* (**0.10.0 had that wrong on 0.60.0**, and its notes over-promised).
> It **requires prikk 0.60.0 or later**. There is no new feature. The 3 Japanese messages new in this release were read by the project's architect (an AI assistant, not a native speaker of Japanese) on the owner's delegation on 2026-12-02, one of them reworded, and none is flagged; English is complete.
> 0.14.0 is **a compatibility release, kept small on purpose**: **the prikk it needs moves from 0.63.0 to 0.70.0** (an older prikk makes the server and `planeter-client` refuse to start, naming 0.70.0; the container image carries it), because prikk 0.61.0 to 0.69.0 can store a maintainer signature forged under a retired key's id from an altered archive, and planeter takes archives from people. Around it: **a tag in an archive is shown as a tag** on the creation pages, **the Verification page lists the history prikk set aside**, `planeter-client fetch` no longer blames the server for a tag's missing update number, and the read-cost table is measured again on 0.70.0. **The database has no schema change** (0.13.0 opens a database 0.14.0 has used); **do not move a hosted repository to format 11**. It **requires prikk 0.70.0 or later**; read the [changelog](CHANGELOG.md)'s "Before you upgrade".
>
> 0.13.0 is **groundwork, not a feature release**: nothing a person sees changes (the same requests answered byte for byte as by 0.12.2), the database file is untouched, and 0.12.2 opens a database 0.13.0 has used. The server's storage is now one interface of whole operations in a new crate, `planeter-store-sqlite`, with a conformance suite that races callers; a few answers differ only when two requests meet (see the [changelog](CHANGELOG.md)). **Every `planeter-*` library crate has breaking changes.** Upgrade at your convenience.
>
> 0.12.2 is a patch that **everyone should take**: it fixes a fault that could destroy the kept or only copy of a repository after a delivery, and one that let a sign-in survive a password change or a disable. No feature, no change of the database. Read the [changelog](CHANGELOG.md)'s "After you upgrade".
>
> 0.12.1 is a patch on 0.12.0: a link from another site arrives signed in (measured in Chromium), the first start of an upgrade from 0.11.0 or earlier checks the disk before it rewrites the database, and two security advisories on `serde_json` are fixed.
>
> 0.12.0 lets **a person look after their own access**: under **Your account**, their tokens, password, sign-ins and log. Sign-ins are kept as hashes, so **everybody signs in once more** after the upgrade. It **requires prikk 0.63.0 or later**, makes new repositories in format 10,
> and fixes two faults of long standing: **planeter did not work on Debian- or Ubuntu-based x86_64 systems, the published image included (0.1.0 to 0.11.0)**, and with a sign-in provider on another site the first sign-in in a browser could be refused (0.2.0 to 0.11.0). Read the [changelog](CHANGELOG.md)'s "Before you upgrade". The 131 Japanese messages new or changed in this release were read by the project's architect (an AI assistant, not a native speaker of Japanese) on the owner's delegation on 2026-12-06, 5 corrected, and none is flagged; English is complete.
> **1.0 is an explicit owner gate.**
> Releases: [`CHANGELOG.md`](CHANGELOG.md) · plan: [`ROADMAP.md`](ROADMAP.md).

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

**Runtime prerequisites** (Linux only — the sandbox is bubblewrap): a `prikk` binary **≥ 0.70.0** and
`bwrap` and `prlimit` (util-linux) on `PATH`, plus `curl` if you enable SSO. planeter refuses to start
without `prlimit`. The container image bundles all of them. **Which prikk it has been tried with:** 0.70.0 (the floor, and the prikk of the image; planeter 0.11.0 was tried with 0.60.0 only). **A hosted repository keeps its format:** planeter makes new repositories at format 10 and a delivery leaves a repository in the format it has (8, 9 and 10 are hosted); it never runs `prikk format upgrade` (that is the operator's act, on a stopped server; it goes to 10 and has no way back). prikk 0.62.0 and earlier cannot open a format-10 repository. **Restore a repository's `.prikk` whole:** a part taken from another time makes prikk's `verify` and `doctor` fail (`PRIKK-TRUST-CHAIN-BROKEN`), and the repository's pages say it failed.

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
