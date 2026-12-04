# The floor moves to prikk 0.63.0, and a new repository is format 10 (PK-100, PK-101; IS-100) — Implementation Handoff (v1)

| | |
|---|---|
| Document | prikk 0.63.0 is released (2026-12-04) and installed on this machine. It adds **repository format 10** (a second witness of the trust chain, `.prikk/anchor/`, outside `.prikk/trust/`). **What is wrong on `main` today:** `prikk format upgrade`, which our documents give the operator, now moves a repository to **10**, and `main` refuses every delivery to such a repository (`unknown_format`; from the code, not measured). |
| Status | Written 2026-12-04. **Do first; the workspace dependencies follow.** Part of 0.12.0. |
| Basis | RFC 013 **addendum 3** (read it first); ledger PK-100, PK-101; prikk's `CHANGELOG.md` 0.63.0 (**read all of it**); `prikk-0-62-0-floor-handoff-v1.md` (the same shape of work); `planeter-prikk/src/{cli,format,maintenance,model,error}.rs`; `planeter-transport/src/{creation,delivery,recovery}`; `docs/RELEASING.md`, `docs/deliveries.md`. |
| Audience | Dev team. **Heat: CI is the whole-suite run; locally one heavy job at a time through the runner, waiting for a quiet machine in the same command; no whole-suite run.** Remove your own images and volumes by name; **never `prune`**. |

## The decisions

1. **The floor is 0.63.0**, in every place `floor-check` and the 0.62.0 handoff name (code, client, CI, release, container and checksums, README, ROADMAP, RELEASING, build info). A breaking prerequisite; the CHANGELOG says so first.
2. **A new repository is format 10** (`NEW_REPOSITORY_FORMAT`), still always named to `init`. Why: every supported prikk reads it; it closes a loss or partial restore of the trust chain that a server restoring directories is exposed to; and 0.12.0 already asks the operator to leave 0.11.0's prikk behind, so one move is better than two.
3. **Formats 8, 9 and 10 are hosted. A delivery keeps the live format**, whichever it is. 11 and above is unknown and refused, as today.
4. **planeter never runs `prikk format upgrade`.** Existing repositories stay as they are.
5. Nothing else of 0.63.0 is adopted. A reader that would break is fixed; a reader that is only strict stays.

## Order (each its own commit)

### 1. Measure first, on the installed 0.63.0 (scratch directory, deleted after)
I measured only `init`, `format show`, `format upgrade` and `doctor` on empty repositories (PK-101). Report a table for:
- a **creation** and a **creation from an archive** at format 10; a **delivery** to live repositories at 8, 9 and 10, including from a client clone that is itself format 10;
- a format-10 repository **with `.prikk/anchor/` removed** (a copy): what the pages, the API, `verify`, a delivery and recovery say. It must be an honest refusal, never a clean page;
- `lock-conflict` with a live holder: the id is unchanged and the words `lock conflict` are still on stderr (our fallback);
- whether the three new `doctor` codes (`…-ANCHOR-NOT-READ`, `…-TRUST-IMPORT-JOURNAL`, `…-WORKTREE-RECORD-BEHIND`) change what recovery does, and whether they can occur in a hosted repository;
- readers of `verify-report-v1` (new `warning_counts` key and container name) and of `trust-list-v1` (it now exits 0 where it refused);
- **anything of ours that copies or digests part of `.prikk`** keeps `anchor/` (export, creation, the delivery's exchange and previous generation, store size);
- can a creation killed during `init` by an **older** prikk have left a registered repository with an empty `.prikk/current-branch` (prikk's first "Fixed" entry)? If so, what does the person see? Report; change nothing.
*If a delivery or a creation fails at format 10, stop and tell me: decision 2 would be wrong as it stands.*

### 2. The floor (decision 1)
With the version-only chain-change rule: one dry run of `release.yml` from `main`.

### 3. Format 10 (decisions 2, 3)
`RepositoryFormat::V10`; the constant; the refusal's tests move to 11; the stand-in that shows "never prikk's default" must default to a number that is not the constant; check `delivery_format.rs`, whose seam for "another format" uses `format upgrade`. Real-prikk tests: new is 10; deliveries keep 8, 9, 10. **Mutations:** the constant at 9; `init` without the flag; V10 not recognised; the format check before install removed.

### 4. The client
`clone` and `fetch` run plain `init`, so their repositories become format 10. That is the person's own prikk and its default: **leave it**, show that clone, fetch, propose and deliver work against server repositories at 8, 9 and 10.

### 5. Documents
- CHANGELOG: the floor first; new repositories are 10; **0.62.0 and earlier cannot open them**; hosted ones keep their format; `format upgrade` now goes to 10 and has no way back; one line pointing client users to prikk 0.63.0's note about a commit queued after a killed branch switch.
- `docs/RELEASING.md` "A hosted repository's format": rewritten for 10, and: **restore a repository's `.prikk` whole**; a restore that takes `trust/` or `anchor/` from another time is refused by prikk (`PRIKK-TRUST-CHAIN-BROKEN`).
- `docs/deliveries.md`, README, ROADMAP: the same facts.
- **From the sign-in review, two sentences in `docs/accounts.md`:** (a) sui-id has confirmed the stop on its page and says it will change it in a later release (ledger ID-15; **name no release**, your page's check forbids it and should); (b) a link to planeter from another site arrives signed out, so your own private repository says it is not there; a reload does not help, but typing the address or following any link on planeter does; a form you had open in another tab may then be refused, and reloading that page fixes it (IS-97, IS-99). If you cannot show the last clause with a test, say so and leave it out.

## Non-change scope
No key by statement, no `trust export`/`import`, no upgrade by planeter, no cookie or session change, no new dependency; no edit of STATUS, SCHEDULE, ledgers, RFCs; no tag, no publish; nothing sent upstream.

## Required evidence
Commits (hash → what); the table of §1; mutations; the CI run id and the prikk it installed; the dry run id; the review tier once, last commit, with 0.63.0 first on `PATH`; one real look (a server on the new floor: create, deliver, `format show` before and after, at 10 and at 8); heat lines; deviations and open questions. Final reply: the review-request path only.
