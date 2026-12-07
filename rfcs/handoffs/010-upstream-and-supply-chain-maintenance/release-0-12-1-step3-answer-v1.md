# 0.12.1: the answer to the step 3 report, and what comes before step 4

**Status:** architect's answer, 2026-12-08 (D-188). It adds to `release-0-12-1-handoff-v1.md`; where the two differ, this one rules.
**Read first:** your report `.git-exclude/review-requests/release-0-12-1-step3-report-review-request.md`; RFC 014 Amendment 4, now with **section F** (as built and measured).
**Review result:** `.git-exclude/reviewed/release-0-12-1-step3-report-review-v1.md`.

## 0. The short of it

The hop is **approved**. Steps 2 and 5 are **approved** with one addition to step 5. **CI is red, and not for the hop:** three causes, all to fix before step 4 (A, B below). Step 4 then goes ahead (E), changed in two places. Heat rule unchanged (my D-182): CI compiles on GitHub; **you compile nothing locally for A, B, C** (a lock edit, `cargo fmt`, text edits); if a local compile is needed, the quiet-window rule applies.

## A. Make the commit green again (no new feature)

1. **`cargo fmt --all`** (`build` fails at `Format` on `2fc708d`). It compiles nothing. Commit the result alone.
2. **`crates/planeter-client/tests/flows.rs:936`** still expects the old remedy ("close one of yours"); step 5 changed the sentence to "Close one of your open proposals, then send this one again." Make the test expect the new sentences, **one assertion per known quota and one for an unknown quota** (that test is the look I asked for at step 5: it runs the real client against the stand-in server; **no separate look**). Search the repository for the old English and Japanese remedy sentence (`docs/`, `tools/`, other tests) and change what you find.
3. **Step 5, one more thing (IS-86's own sentence).** The refusal's first sentence reads: "You have reached a limit on this server: 5 count for open_proposals, and 5 are used." It shows **a wire word (`open_proposals`) and a unit word (`count`)** to a person. Replace it, **for the four known quotas**, by one sentence each that names what is counted in words, read from what the server counts (`planeter-core/src/change.rs`, `Quota`), for example:
   - open proposals: "You have {used} open proposals, and this server allows {limit}." / 「開いている提案が {used} 件あり、このサーバーで開けるのは {limit} 件までです。」
   - revisions: "This proposal has {used} revisions, and one proposal can hold {limit}." / 「この提案にはリビジョンが {used} 件あり、一つの提案に置けるのは {limit} 件までです。」
   - the two stored-bytes quotas: one sentence each, worded from what each counts (use the byte formatter the client already has, if it has one; do not show a bare number of bytes beyond a few digits). **If you cannot say in one plain sentence what a quota counts, say so in the report: do not guess.**
   - **unknown quota:** the existing general sentence stays (it is all that is known), with the remedy "this is a limit set by the server…".
   The two sentences (what is counted, what to do) stay two. Both languages; the catalog test must hold the placeholders of each.

## B. `serde_json`: a lock-only bump (IS-113)

`cargo-deny` has been red on every commit since `de72ac0`: **RUSTSEC-2026-0649 and -0650 on `serde_json` 1.0.151**, fixed in **1.0.157** (released 2026-12-07; 1.0.152 to 1.0.155 are between). My reading of the source (so that you do not redo it, and so that you check it): no request body of the server is read into a `Value`, a `Map` or a `RawValue` (typed structs only; both `#[serde(flatten)]` are on `Serialize`); the residual is the sign-in provider's signed `email_verified` claim and the client reading the answers of the server its user named. **Take the fix anyway: it is a patch release inside `"1"`, and the gate is red.**

1. `cargo update -p serde_json --precise 1.0.157` (it fetches; it compiles nothing). **Report every line the lock changed**: expected `serde_json`'s version and checksum and nothing else (if a dependency of it moved, say which and why).
2. `cargo deny check` and `cargo audit` **on a freshly fetched advisory database** (neither compiles the workspace): both green; report the output tails.
3. A row in `docs/dependency-policy.md`'s change table, in the form of the 2026-12-03 `pin-project-lite` row (advisory fix, **lock-only**; count 214 → 214; deny and audit on a fresh database).
4. Its own commit. CI does the compile. **Do not wait for it to start step 4**, but the report after step 4 names the run id and its result for the head commit; **I will not approve a package with a red run**.

## C. The words of the hop page (RFC 014 Amendment 4 F.4), and the notes

1. `hop.sentence` (ja): 「お探しのページへ移動しています。」 → **「開こうとしているページへ移動しています。」** ("the page you are trying to open": 「お探しの」 is the word of a search).
2. `hop.continue`: en "Continue" → **"Continue to the page"**; ja 「続ける」 → **「ページへ進む」**. A link must say where it goes when it is read alone.
3. The other two (title and heading, 「少々お待ちください」) stay. Update `contexts.tsv` and any test that holds a word.
4. **The notes of 0.12.1** (step 6) say, in one sentence each: (a) a second link followed from another site within ten seconds is not hopped, so a private page answers as signed out for that arrival, and a form open elsewhere is refused afterwards (RFC 014 Amendment 4 F.2); (b) the hop is measured in Chromium only (E of the amendment); (c) `serde_json` is updated for two advisories published after 0.12.0, and what they could reach (IS-113).

## D. Decisions on your questions

| your §5 | answer |
|---|---|
| 1. the four messages and the two changed | English stands; the Japanese `hop.sentence` and both `continue` change (C). 「{time} からの 1 時間以内」 and "in the hour from {time}" stand |
| 2. the second arrival within ten seconds | **accepted** and said in the notes (C.4a). A guard tied to one target needs data or one cookie per target; neither is worth it |
| 3. the extra refusals of the path rule | **stay** (size, non-ASCII, encoded control characters, an encoded `/` or `\` as the second character, `/static/` and `/raw/` not pages); written into the amendment as F.1 |
| 4. step 4 as proposed; step 5's look first? | step 4: yes, **with the two changes in E**; step 5: **no separate look** (A.2) |
| step 2: the cramped tables at 320 px | **not fixed in 0.12.1**: nothing overflows, which was the defect; the stacked layout is IS-112. State it in the notes' known limits; do not start it |
| step 2: "every control has a name" shown by sight only | stands as said; the accessibility tree is part of IS-112's look |

## E. Step 4 (IS-111): go ahead, with these changes to your proposal

Your proposal holds: a **marker row written in the same transaction as the drop**, cleared only after the rewrite and the truncating checkpoint have both succeeded; **every start with the marker present runs the rewrite again** (so a failed `VACUUM` is not forgotten); one line at the begin and one at the end of the rewrite; a fault seam for the look. Changes:

1. **The free-disk number is twice the database, not once.** SQLite's own documentation of `VACUUM`: the content is copied to a temporary database and then written back through the journal or the log, so "as much as twice the size of the original database file is required in free disk space". **Require free space ≥ 2 × the database file + the `-wal` file.** Say the numbers in the sentence (needed and found), in whole megabytes or gigabytes.
2. **Where the temporary file goes.** Read where `VACUUM`'s temporary database lands in our build (`temp_store`, `TMPDIR`; in the image `/tmp` may be another filesystem or memory). **If it is another filesystem, the check covers that one too** (its number is the database's size); if it is memory, say so in the report and the check is the database's filesystem only. Do not set `temp_store_directory` (deprecated).
3. The check runs **before the drop** (short on space: one sentence, exit 1, **nothing dropped and nothing changed**, free the space and start again) **and before a retry** (marker present).
4. The fault seam is **the existing debug-only `PLANETER_FAILPOINT`** (ENF-2 fails the release binary if the name is in it), not a new mechanism. The looks at the real server: (a) a kill during the `VACUUM` (marker stays, next start rewrites and clears it), (b) a failed `VACUUM` (the start fails, the next start retries), (c) a short disk (nothing dropped), (d) the lines at the begin and the end; each with the old cookie values searched for in the file, the `-wal` and the log afterwards.
5. `libc` stays the **only** allowed new dependency, in one small function in `planeter-store` (as in the 0.12.1 handoff, step 4). The operator's lines follow the convention of the other start lines (if those are catalogued, these are; if they are plain English, say so).
6. **STOP and report after step 4** (as before), with: the diff size, the looks' output, the CI run ids and results of the head commit, the Japanese messages new since the first request (a sheet from `tools/i18n-sheet`, for me to read).

## F. Order, and what not to do

**A → B → C (separate commits, pushed) → E (step 4) → stop and report.** Steps 6 to 8 of the handoff stay after my answer to that report. **Do not** start the stacked tables (IS-112), do not change the guard's ten seconds, do not add a setting, do not run the whole suite locally, do not commit `tools/quiet.sh`. Delete your scratch (`.git-exclude/tmp/look/`) at the end.
