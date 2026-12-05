# RFC 010 — Release 0.12.0: the release-candidate commit — Implementation Handoff (v1)

| | |
|---|---|
| Document | Everything planned for 0.12.0 is built and reviewed: **a person looks after their own access** (the account pages, sign-ins kept as hashes), the floor **prikk 0.63.0** with format 10, and **two faults of long standing fixed** (the sandbox on Debian and Ubuntu; a provider sign-in across sites). The list of what is in it is SCHEDULE D-159 onwards (read them; not my summary here). |
| Status | Written 2026-12-05. |
| Basis | `docs/RELEASING.md` (the whole procedure); `release-0-10-0-candidate-handoff-v1.md` (the shape); `CHANGELOG.md` `[Unreleased]`; `rfcs/accepted/010-…` (Amendments 1 to 3); `.git-exclude/reviewed/before-the-candidate-review-v1.md`. |
| Audience | Dev team. Return a review-request package. |

**Heat, first:** wait for a quiet machine before **every** build and run, re-runs included; if the wait gives up, say so and do not run. Capped runner at its
defaults; one heavy job at a time; no tier twice on one commit; CI does what CI can. Remove your own images by name; never `prune`.

## Change scope (in order)

**T0 — four small things, each its own commit.**
- (a) The layering, client-stack and language-crate gates see a dependency written in every TOML form (own table, quoted key, dotted key), each planted in a test (IS-105).
- (b) A test that a `refused` document whose stderr says `lock conflict` is a lock conflict (what `archive import` answers up to prikk 0.63.0), and the doc comment of
  `is_lock_conflict` made true to the code: id **or** words (IS-104).
- (c) `fetch.no_sequence` claims no cause: "The server did not say how many updates a branch has had, so an older state cannot be told from a newer one by number;
  this program compares what each branch continues from instead." Japanese to match, flagged (IS-106).
- (d) `docs/keys.md`, in your new section: the fetch route still gives a **bundle** of such a repository (the archive is refused), and a revision's artifact is still downloadable.

**T1 — version and CHANGELOG.** `0.12.0` in the root `Cargo.toml` (both places). `[Unreleased]` becomes the 0.12.0 section, as release notes a reader who knows
nothing of our work can act on, in this order: **before you upgrade** (prikk 0.63.0 for the server and the client; new repositories are format 10; everybody signs
in once more; the database rewrite and the disk it needs; stop the old server first; no way back without a backup); **fixed** (the two faults, since which version,
who met them); **new**; **what is not done or not shown** (a live provider session satisfies "sign in again"; a link from another site arrives signed out; some views
say nothing about a failed check; no tokens for chosen repositories; Japanese unread). Cut what a reader cannot act on. Give me each fact's source in the report.

**T2 — Japanese.** Generate the reading sheet from the candidate's catalogs (server and client); give its path, fingerprint and the unread counts the tool gives.
**I read it** (the owner delegated that). No sign-off record, no baseline edit and no catalog change by you beyond T0 (c); corrections will come to you.

**T3 — the crates.** The published crates in RELEASING's order: `cargo package --list` each with the grep for private material, and the workspace publish **dry run**.

**T4 — documents.** README (status paragraph, capability lines, "Not yet"), ROADMAP (the row stays "candidate" until tagged), RELEASING's log row. STATUS and
SCHEDULE are mine: list any line you think stale.

**T5 — the pins review** (RELEASING step 5, the whole table), with a row for `prikk.sha256`. If a prikk newer than 0.63.0 exists, say so and **do not move**.

**T6 — gates.** The **release tier**, once, on the final candidate commit, clean worktree, fresh advisory database, with prikk 0.63.0; `deny` and `audit` 0 with no ignore.

**T7 — two looks at the candidate.**
- (a) **The upgrade from 0.11.0**, which nobody has run. With the **released** 0.11.0 binary and prikk 0.60.0 (both downloaded and checked, into scratch), make:
  two accounts, a token, a signed-in browser session, a repository with history and one with an open proposal. Stop it. Start the candidate with prikk 0.63.0 on a
  **copy**. Show: what the start says; the old cookie refused; password and token work; both repositories still format 8, read and pass `verify`; a delivery keeps 8;
  the proposal is still there; a new repository is 10. **Anything that does not carry over: stop and tell me.**
- (b) **The theme in a real browser, on the candidate's release image** (RFC 010 Amendment 3): sign in with a password; make a token and use it; revoke it and see
  it refused; change the password; end another sign-in; read the log. Once in English and once in Japanese, and one of the flows by keyboard only. Run
  `tools/browser-gate` with `--image` on the same image. No sui-id run.

**T8 — the rehearsal** (the `Dockerfile`'s shape changed): one, on the candidate commit, after T6. Record the run id, verify what RELEASING says to verify, and
list what it left in public (package version, attestations) so the owner can delete what can be deleted.

## Non-change scope
No tag, no GitHub release, no crates.io upload; no feature or fix beyond T0; no dependency or pin move without my approval; no edit of STATUS, SCHEDULE, ledgers,
RFCs, the threat model or security reviews (mine: I write threat model v0.12 and `docs/security-review-0.12.0.md` against your candidate).

## Required evidence
Commits by task; T1's sources; T2's numbers; T3's summaries; T5's table; T6's table with versions and the advisory database's commit; T7's saved pages, outputs and
logs; T8's run id and list; CI on the candidate commit, all jobs; heat lines; deviations and open questions, and plainly what you could not show. Final reply: the
review-request path only.
