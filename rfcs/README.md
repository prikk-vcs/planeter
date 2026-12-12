# planeter RFCs

Design records for planeter, one per subsystem. This directory follows the ecosystem's **RFC lifecycle
policy** ([`done/000-rfc-lifecycle-policy.md`](done/000-rfc-lifecycle-policy.md), imported 2026-09-24), **5-folder variant** — because the architect
(design) and the dev team (implementation) are distinct roles, so "the design is settled" (`accepted/`)
is a real event separate from "the work shipped" (`done/`).

The **schedule, phases, release cycles, and the RFC priority/order** live in [`../ROADMAP.md`](../ROADMAP.md).
This file is the **index**: it lists every RFC by state. The folder is the source of truth for state; a
file's Status field is kept consistent with its folder.

## Folders

```
rfcs/
  README.md      ← this index
  proposed/      ← open for review (implementer should not yet start)
  accepted/      ← design settled; implementer may start; not yet shipped
  done/          ← shipped
  archive/       ← withdrawn or superseded
  handoffs/      ← companion execution docs, under handoffs/NNN-slug/ (conventions + status: handoffs/README.md)
```

## Pipeline (planned, from the roadmap)

**The RFC pipeline (001–009) is fully accepted**, each with a handoff (2026-09-15) — the design phase is
complete. Track A: **001** foundations (A0) · **002** authorization + **003** read path (A1 → M1) ·
**004** transport (M2) · **005** change/review (M3) · **006** CI (M4) · **007** registry (M5). Track B
(gated): **008** one-click merge / UD-6 · **009** hosted-format durability. See
[`../ROADMAP.md`](../ROADMAP.md) §The RFC plan.

**Where it stands (2026-09-24).** **001–003 are done**: shipped as M1 (planeter 0.1.0, 2026-09-23) and
extended by the 0.1.1 / 0.2.0 read-side increments (browse UI, sessions, trusted proxies, OpenID Connect).
**004 is held** — measured on prikk 0.46.0, a keyless forge cannot build incremental fetch artifacts and
has no servable canonical branch until prikk's RFC 154 adoption exists (RFC 155 shipped in 0.51.0 as `archive`; RFC 154 is unscheduled and a keyless delta form is not planned, as of 2026-10-15); see
`handoffs/004-transport/`. 005–007 wait on 004. The two prikk-side asks (008 §D-4, 009 §D-4) were
conveyed and answered: prikk RFC 154 (trusted fast-forward adoption) and RFC 155 (the repository-complete
artifact) are accepted by the prikk owner, so 008 is gated on RFC 154 shipping; 009's carry-forward mechanism (RFC 155) has shipped, and its remaining gate is the owner's format-policy work.

| # | RFC | Serves (phase) | State |
|---|---|---|---|
| 001 | [Foundations: prikk-integration layer, the layering gate, multi-repo hosting & identity](done/001-foundations.md) | A0→A1 | **done** (0.1.0) |
| 002 | [Authorization model (`authorize()`, roles, per-ref permissions)](done/002-authorization.md) | A1 | **done** (0.1.0; SSO in 0.2.0) |
| 003 | [Read path & web browse (re-derivation, caching, safe rendering)](done/003-read-path.md) | A1 | **done** (0.1.0; UI in 0.1.1) |
| 004 | [Transport, third edition: whole-artifact fetch, leased keyless push with an intent journal, resumable recovery, client helper](accepted/004-transport.md) | A2 | **accepted** (2026-10-21) |
| 005 | [Change proposal and review, third edition (issues split out; merge is RFC 008 / D-8)](accepted/005-change-review.md) | A3 | **accepted** (2026-10-21, with the contribution model D-9) |
| 006 | [Continuous integration and the runner protocol](proposed/006-ci-runners.md) | A4 | **proposed** (re-opened 2026-10-15; v2 pending) |
| 007 | [Package and artifact registry](proposed/007-registry.md) | A5 | **proposed** (re-opened 2026-10-15; v2 pending) |
| 008 | [Landing by delivery: reviewed work becomes the project's branch without a forge key](accepted/008-seal-one-click-merge.md) | B1 / 0.8.0 | **accepted** (revised and accepted 2026-11-18; the 2026-09 text is [archived](archive/008-seal-one-click-merge-2026-09-superseded.md)) |
| 009 | [Hosted-format durability: hosting prikk repos across an unstable format](proposed/009-hosted-format-durability.md) | B2 | **proposed** (re-opened 2026-10-15; v2 pending) |
| 010 | [Upstream tracking and supply-chain maintenance](accepted/010-upstream-and-supply-chain-maintenance.md) | all (maintenance) | **accepted** (2026-10-15) |
| 011 | [The read-path resource model](accepted/011-read-path-resource-model.md) | before RFC 004's first write path | **accepted** (2026-10-18) |
| 012 | [Web UI foundations: language, plain words, accessibility and inclusion](accepted/012-web-ui-foundations.md) | T14, before RFC 005's UI | **accepted** (2026-10-20) |
| 013 | [Maintainer keys after creation: adding, rotating by addition](accepted/013-maintainer-keys.md) | B1 (trust) | **accepted** (2026-11-22; D-3 has a decision gate on prikk's 0.59.0 design and is not to be built) |
| 014 | [Accounts and sign-in: who a person is, how they prove it, what they can manage themselves](accepted/014-accounts-and-sign-in.md) | B1 (identity) | **accepted** (2026-11-25; three steps, 0.10.0–0.12.0; step 1 first) |
| 016 | [Storage: one interface of whole operations, and more than one database behind it](accepted/016-storage.md) | B1 (operations) | **accepted** (2026-12-04; **Amendment 1 proposed 2026-12-13**: [`proposed/016-storage-amendment-1.md`](proposed/016-storage-amendment-1.md), for the owner's acceptance; stage 1 then stage 2, PostgreSQL, before RFC 014 step 3; 015 is kept for organizations) |

## Current state

| State | RFCs |
|---|---|
| Proposed | [006](proposed/006-ci-runners.md), [007](proposed/007-registry.md), [009](proposed/009-hosted-format-durability.md) — re-opened 2026-10-15 for revision |
| Accepted | [004 — Transport](accepted/004-transport.md), [005 — Change proposal and review](accepted/005-change-review.md), [010 — Upstream tracking and supply-chain maintenance](accepted/010-upstream-and-supply-chain-maintenance.md), [011 — The read-path resource model](accepted/011-read-path-resource-model.md), [012 — Web UI foundations](accepted/012-web-ui-foundations.md), [013 — Maintainer keys after creation](accepted/013-maintainer-keys.md) (2026-11-22; D-3 gated), [014 — Accounts and sign-in](accepted/014-accounts-and-sign-in.md) (2026-11-25); [016 — Storage](accepted/016-storage.md) |
| Done | [001 — Foundations](done/001-foundations.md), [002 — Authorization](done/002-authorization.md), [003 — Read path](done/003-read-path.md) — shipped in 0.1.0 (2026-09-23) |
| Archived | *(none yet)* |

Governing design set: [`../docs/src/`](../docs/src/) — `planeter-01` requirements, `-02` external
design, `-03` threat model, `-04` internal design. Commons frame:
[forge-commons](https://github.com/kos-commons/forge-commons). Upstream:
[prikk](https://github.com/prikk-vcs/prikk).
