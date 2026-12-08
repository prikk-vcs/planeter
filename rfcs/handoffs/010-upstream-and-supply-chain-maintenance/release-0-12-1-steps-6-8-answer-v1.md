# 0.12.1: the answer to step 4, and steps 6 to 8

**Status:** architect's answer, 2026-12-08 (D-190). It adds to `release-0-12-1-handoff-v1.md`, `release-0-12-1-step3-answer-v1.md` and `release-0-12-1-step4-answer-v1.md`; where they differ, this one rules.
**Read first:** your `.git-exclude/review-requests/release-0-12-1-step4-review-request.md`. **Review result:** `.git-exclude/reviewed/release-0-12-1-step4-review-v1.md`.

## 0. The short of it

**Step 4 is approved**, on the run you gave (`48023662463`, all eight jobs) and on the look's log, which I read line by line. Four small changes go into the next commit (section 1), all of them text or a number; they are not a reason to wait. Then steps 6, 7 and 8 with the heat rule of D-189 applied to each (section 3). **The candidate is made by CI** (section 4).

## 1. Four changes to step 4 (one commit, with step 6)

1. **The room the check asks for is 2 × (file + log), plus a sixteenth, not 2 × file + log.** Your own look measured it: the file was 200 MiB, the extra room taken was **404 MiB (2.02 × the file)** and the look let it pass only through a "+64 MiB" slack. A slack in the look hides the very number the check is for. Make the check `needed = 2 × (file + log) + (file + log) / 16`, and the look's expectation **the extra room taken ≤ the number the check computed, with no slack**. (A start that runs out inside the rewrite is safe, SQLite rolls it back and the next start says "no room"; the point is that the first sentence should be true.)
2. **"its log" is ambiguous for an operator:** the server has a log of its own. In `provider.line.rewrite_unfinished` say what it is: en "…but its write-ahead log (the `-wal` file) could not be emptied now, because another program is reading it. The next start finishes it."; ja 「データベースのファイルは書き直しましたが、別のプログラムが読んでいるため、先行書き込みログ（-wal ファイル）を今は空にできませんでした。次の起動で仕上げます。」
3. **`propose.quota_remedy.unknown` (ja):** 「何をすれば解けるのか」 reads as "solved". The English is "does not know what would lift it": 「これはサーバー側で決まっている上限で、何をすればこの上限が上がるのか、このプログラムにはわかりません。」
4. **The two stale comments about `unsafe`** you found (`planeter-transport/src/delivery/mod.rs` lines 25–26, `planeter/src/password_input.rs`) say "the workspace forbids `unsafe`". Say: "the workspace forbids `unsafe` except one block in `planeter-store/src/space.rs`". Search `docs/`, `SECURITY.md` and `README.md` for the same claim and change it the same way; **not** the threat model or the security review (mine).

The rest of the Japanese (the other 14 rows, the four hop words, `tokens.used`, `signins.used`, the first three rewrite lines, the quota sentences) is **read and approved**. `「ログイン」` is the project's word and you used it throughout.

## 2. Answers to your section 7

1. **The CI step that makes the sheet and keeps it: keep it.** It is the only way to produce the sheet without a local compile, and it is small. Name the artifact in RELEASING (one line).
2. Stale `unsafe` comments: item 4 above.
3. 「ログ（-wal ファイル）」: item 2 above.
4. The per-row count of old sign-ins: unchanged, and **not** this step's. Leave it.

## 3. Steps 6, 7 and 8 under the heat rule (D-189)

**Step 6 (documents):** as in the first handoff (RELEASING's tag-commit rule naming the gate scripts; the **four** test files and one fixture `planeter-web`'s package leaves out; `docs/accounts.md` after the hop) **plus**: RELEASING names the `ja-sheet` artifact; the notes' three sentences of the step 3 answer (C.4: the second link within ten seconds; Chromium only; `serde_json`); **IS-112's known limit** (the tokens and sessions tables are cramped at 320 px and at 200 %, nothing scrolls sideways); the one `unsafe` call, in one sentence (section 2.5 of the step 4 answer). No compile.

**Step 7 (the sui-id 0.97.1 measured run, IS-109):** it compiles sui-id and needs the candidate image, so it is a compile and an image build. **At the one no-wait check: quiet → run it as written. Not quiet → do not run it, and do not wait.** Write the account of what was not run, and the draft reply to sui-id **saying plainly that the run is not done yet and why**; IS-109 stays open and goes to 0.13.0. A reply that says "not measured yet" is better than a measurement taken on a machine that is overheating. Either way, **no change of code.**

**Step 8 (the candidate):** version 0.12.1 (the workspace, the internal crates, the lock only as step 4 already moved it); CHANGELOG as the release notes, as in the handoff (**before you upgrade: nothing you must do**; fixed; not done: IS-101, IS-96, Firefox and Safari for the hop, IS-112, prikk 0.64.0 and 0.65.0 not adopted).

## 4. The candidate's evidence comes from CI

The first handoff asked for the local release tier once. Under D-189 **CI is the machine** unless the one no-wait check finds a quiet one:

1. **CI on the candidate commit: all jobs green** (the `maintenance-gates` job holds `package-keys`, floors, pins; `enf2`; `supply-chain` on a fresh database).
2. **The dry-run dispatch of `release.yml` from `main`** (`gh workflow run release.yml -f mode=dry-run`): gates, both builds, the no-push image build, `build-info.txt`, the tarballs as artifacts. It publishes nothing. **Not `rehearsal`.** Give the run id; it is the release tier's compile, done on GitHub.
3. **The upgrade look from the released 0.12.0 to the candidate** (`tools/upgrade-look`, as written for 0.12.0 steps) **on the dry run's tarball** (download the artifact; verify it against its `.sha256` with `fetch.py` as the tool does) **or the candidate binary of CI's `build` job**. It compiles nothing; no quiet window. The pages look and the hop looks run on the same binary.
4. **The Japanese sheet** from CI (`ja-sheet` artifact) with the counts, for me to read; the sign-off file `locales/ja.signed` is **mine** and is not regenerated by you.
5. **If you find that one of the old tier's checks has no CI equivalent** (three clean runs of the flaky-prone tests, the loaded repeats, the review-tier's package list), **say which, once, in the report, and do not run it locally**; I decide whether it matters for a patch.
6. **STOP at the candidate.** No tag, no publish, no rehearsal, nothing sent upstream. Report: the commit; CI run ids; the dry-run's id and artifact names; the upgrade look's output; the sheet's counts; heat lines for each local run (there should be few); what you could not show.

## 5. Not to do

No code change beyond section 1. No second wait. No whole-suite local run. Do not commit `tools/quiet.sh`; delete it and `.git-exclude/tmp/look/` at the end. After the candidate: the threat model, the security review, the Japanese sign-off and the tag commit are mine; the tag is the owner's.
