# Before the 0.12.0 candidate: what we check, and one pin (IS-101 to IS-103) — Implementation Handoff (v1)

| | |
|---|---|
| Document | The last package before the 0.12.0 candidate. **One pin that is missing, three holes in our gates, two sentences and one measurement. No change of what planeter does when it runs.** |
| Status | Written 2026-12-05. |
| Basis | SCHEDULE D-175, D-176; your two review requests of 2026-12-05 and their reviews; RFC 010 D-5 (pins); `docs/RELEASING.md`; `docs/dependency-policy.md`. |
| Audience | Dev team. **Heat: CI does the heavy work; locally one heavy job at a time through the runner; no whole-suite run.** The architect is writing the threat model and security review meanwhile: do not edit them. |

## 1. The prikk binary is pinned by checksum (IS-102)
Today the image, CI and the release check each downloaded prikk against the `.sha256` **published beside it**. That finds a damaged download, not a replaced one.
- The tree holds, **in one place**, the expected SHA-256 of every prikk archive we download (Linux x86_64 and aarch64, macOS, Windows), for the version in
  `PRIKK_VERSION`. The `Dockerfile`, `ci.yml` and `release.yml` check against it.
- `pin-check` (or `floor-check`) refuses: a download of prikk not checked against the tree's value; a value missing for an architecture; a list made for another
  version than `PRIKK_VERSION`.
- Say how you obtained each value, and record it in `docs/dependency-policy.md` with the date. **If prikk's release assets carry a build attestation, report it**
  (do not adopt it here).
- **Show it red:** a wrong value fails the build. A line in the CHANGELOG. One dry run of `release.yml` from `main`; no rehearsal.

## 2. CI builds the documentation (IS-103)
`cargo doc --workspace --no-deps --locked` with `-D warnings`, in CI's `build` job. Show it red on a broken link.

## 3. Two checks on the manifests (IS-103)
- An internal crate's `version` in `[workspace.dependencies]` equals `[workspace.package] version`.
- The layering gate cannot be passed by renaming an internal crate in the root (see through `package =`, or refuse the rename; your choice).
Each with a test and a mutation.

## 4. Two sentences (IS-101)
In `docs/keys.md`, where a reader looks for what verification means: **only the repository, history and verification pages (and their API) say whether the
repository passed its check; the file and branch views and the content API show content without saying, so a repository that fails its check is still readable
there.** Say it only as far as §5 confirms it.

## 5. Measure; change nothing
On a copy of a format-10 repository with `.prikk/anchor/` removed, hosted: the artifact fetch route (and `planeter-client clone`), accepting a proposal, a
change page, raw content and any download. What each answers. **If anything writes to such a repository, say so first, in the opening lines.**

## Non-change scope
No change of server or client behaviour; no new dependency or action; no edit of STATUS, SCHEDULE, ledgers, RFCs, the threat model or security review; no tag, no
publish; nothing sent upstream.

## Required evidence
Commits (hash → what); each check red and green; mutations; CI run id (all jobs, last commit) and the dry run id; the table of §5; heat lines; deviations and
open questions. Final reply: the review-request path only.
