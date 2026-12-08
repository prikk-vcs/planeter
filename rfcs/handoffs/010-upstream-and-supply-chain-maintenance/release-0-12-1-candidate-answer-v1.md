# 0.12.1: the answer to the candidate, and what is left before the tag commit

**Status:** architect's answer, 2026-12-08 (D-191). **Review result:** `.git-exclude/reviewed/release-0-12-1-candidate-review-v1.md`.
**Read first:** your `.git-exclude/review-requests/release-0-12-1-candidate-review-request.md`.

## 0. The short of it

**The candidate `068505c` is approved as content** (CI `48049320137` and the dry run `48049335161` green; the upgrade look; the CHANGELOG as the notes). **Three things come before the tag commit**, all in CI, none a compile on this machine (D-189): the publish dry run of the eleven crates (section 1), the Japanese baselines made by CI (section 2), and then my sign-off commit (section 3). The tag commit is yours after that (section 4). The tag is the owner's.

## 1. The publish dry run, on CI (one commit, `ci.yml` only)

Your item (a) is the one that matters: the release publishes eleven crates in order and **a crate is never taken back**, so a package that does not build from its own files would leave a half release. I tried the local dry run once on 2026-12-08 at 20:42 (fresh worktree of `068505c`, `tools/capped.sh`): the machine was at 90 °C when it started and the 95 °C stop ended it after ten seconds. **It was not run.** So:

1. Add to `.github/workflows/ci.yml` a **job that runs only on `workflow_dispatch`**: the pinned toolchain as the other jobs use it, `cargo publish --workspace --exclude planeter-runner --dry-run --locked` (the command of the release tier, `tools/gates.sh`), no registry token, nothing published (`--dry-run`). It does **not** run on push or pull request (it compiles every crate again from its package). Add `workflow_dispatch` to the `on:` of `ci.yml` and keep the job's `if: github.event_name == 'workflow_dispatch'`. If `pin-check` or another gate refuses a `workflow_dispatch` in `ci.yml`, **STOP and report**; do not weaken the gate.
2. Push, then `gh workflow run ci.yml` from `main` and report the **run id and the job's result**. A red job is a finding about a package: report the log; do not fix it by changing the candidate's content without telling me.
3. `docs/RELEASING.md`: one sentence in the release-tier part: "the publish dry run is also a job of CI, by dispatch".

## 2. The Japanese baselines, made by CI

The sign-off writes two baseline files with `planeter-i18n-sheet --baseline ja web` and `… client` (they list `key<TAB>hash` for each message) and a record that names the sheet's 16-hex fingerprint. **That tool is a compile; CI has it.** In the same commit, make the `ja-sheet` artifact also hold: `web-ja.signed` and `client-ja.signed` (the tool's `--baseline` output for the catalogs of that commit) and `fingerprint.txt` (the sheet's fingerprint, one line). **The sheet must say 18 newer** (it does today). The catalogs do not change in this commit, so the artifact of its run is the one I use. Report the run id.

## 3. What I do next (not yours)

I download that artifact, read the final 18 rows once more against the catalogs, and make **one sign-off commit**: the two `locales/ja.signed` files, the `SignOff` record in `crates/planeter-i18n/src/languages/ja.rs` (the tenth reading, the commit and the fingerprint), the record in `docs/messages-and-languages.md`. **You will see it as a commit by me on `main`; pull before you make the tag commit.** The reading, in short: the 18 rows read in full against the glossary; **two wordings corrected** (`provider.line.rewrite_unfinished`, which now says "write-ahead log" in English and Japanese, and `propose.quota_remedy.unknown`), the other sixteen accepted as they stood.

## 4. The tag commit (yours), after my sign-off commit

Documents only, as RFC 010 Amendment 2 allows: (1) the date in `## [0.12.1] — YYYY-MM-DD — …` (the day the owner will tag, `2026-12-08` or later; ask the owner's day from the review request, not from the clock); (2) the CHANGELOG's Japanese bullet: it says the 18 messages ship flagged until the reading is recorded, and **after my commit that is no longer true**: write that the architect read them on 2026-12-08, two wordings were corrected, and the record is in `docs/messages-and-languages.md`; (3) nothing else. CI green on it, all jobs. **Then a tag-commit review request** (path only). The architect checks the diff from `068505c` and the sign-off commit, then tells the owner the tag may be made.

## 5. What I read in the candidate, so that you know it was read

The CHANGELOG, line by line against the code and the records (the `#[non_exhaustive]` on `AuthError`, the 10 server and 8 client messages, the 2.02 × measurement, the `SQLITE_TMPDIR`/`TMPDIR`/`/var/tmp` order, the ten seconds, Chromium only, IS-109 not run, IS-101, IS-96, IS-112, prikk 0.64.0 and 0.65.0 not adopted); the diffs of `RELEASING.md`, `accounts.md`, `dependency-policy.md` and `check_room`; the draft reply to sui-id (**fine; the owner sends it**); the run lists. **Not read by me:** the aarch64 tarball (you did not open it either; it is the dry run's build); the whole of the upgrade look's log beyond your account of it (I read the account; the tool's own checks are green).

## 6. Not to do

No code change. No version change. No second candidate unless the dry run (section 1) finds a package fault. No rehearsal, no tag, no publish, nothing sent upstream. Do not run the publish dry run locally.
