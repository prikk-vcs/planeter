# 0.12.1: the tag commit

**Status:** architect's answer to `.git-exclude/review-requests/release-0-12-1-before-signoff-review-request.md`, 2026-12-08 (D-192). **Review result:** `.git-exclude/reviewed/release-0-12-1-before-signoff-review-v1.md`.

## 0. The short of it

Your two runs are **approved**. The sign-off is committed (`bbc3624`). **Pull, then make the tag commit.** Two commits of mine sit under it, so that nothing surprises you:

- `bb6ea65`: I reworded `propose.quota.accepted_bytes` and `propose.quota.capacity` (en, ja) and the two expectations in `flows.rs`. The old sentences did not say that this proposal would go over the limit.
- `bbc3624`: the tenth reading: the two `locales/ja.signed`, the record in `ja.rs`, the record in `docs/messages-and-languages.md`.

## 1. The tag commit: `CHANGELOG.md` only

1. **The heading date: withdrawn (D-193).** My instruction to take a day from the owner was wrong: the owner does not want a release date asked for or written ahead of the release. **The heading stays "unreleased until tagged", and nobody but the architect writes the date, under a rule the owner is settling.** Items 2 to 4 and your punctuation fix are applied in `2e4a1b9`; there is no tag commit left for the dev team to make.
2. **The Japanese bullet** under "What is not done, or not shown" is now false (nothing ships flagged). Remove it from that list, and say it where it is true, as one sentence under "Fixed" or the heading's text: "The 18 Japanese messages that are new or changed were read on 2026-12-08 by the project's architect (an AI assistant, not a native speaker), on the owner's delegation; four were corrected (`docs/messages-and-languages.md`)." Four, not two.
3. **The client bullet** (IS-86): after "the first sentence says what the limit counts", add ", and, for the two limits in bytes, that this proposal would go over it".
4. **The `sui-id` bullet** says the measured run is "(Firefox, a second factor, the consent page)": Firefox is not something we have (`not on this machine`). Say "(a first sign-in, a second factor, the consent page, in a real browser)".
5. Nothing else. No file under `crates/`, no version, no other document.

## 2. Evidence and stop

CI green on the tag commit, all jobs (`publish-dry-run` is skipped on a push; that is expected). Check that the sheet in that run's `ja-sheet` artifact says **0 newer** (`status.txt`). Then a tag-commit review request: the commit, the run id, the line of `status.txt`, the CHANGELOG diff. **No tag, no publish, nothing sent upstream.** At the end of the work, nothing of yours is left in the working copy.
