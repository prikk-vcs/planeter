# 0.12.1: the answer to the second stop (step 4 written, not compiled)

**Status:** architect's answer, 2026-12-08 (D-189). It adds to `release-0-12-1-handoff-v1.md` and `release-0-12-1-step3-answer-v1.md`; where they differ, this one rules.
**Read first:** your `.git-exclude/review-requests/release-0-12-1-stop2-review-request.md`. **Review result:** `.git-exclude/reviewed/release-0-12-1-stop2-review-v1.md`.

## 0. The short of it

You stopped as the heat rule says, and said so; that was right. A, B and C are approved (green run `47948027398`, all eight jobs). **The rule changes for step 4 and after (D-189): when a compile has had one failed window of 60 minutes, the compile moves to CI; nobody waits a second time.** `libc` for `statvfs` is **approved** (section 2). Your step 4 diff, read without compiling, is good in its design and has three things to change (section 3). Then push, let CI compile and run it, and **the look runs in CI too** (section 4).

## 1. The heat rule, as of today (D-189)

1. **A run that compiles nothing:** no wait (D-182, unchanged).
2. **A run that compiles:** one check of `tools/quiet.sh` **without a wait** (or one wait of at most 60 minutes, as you did). If the machine is quiet, compile locally, capped, niced, boxed, with the 95 °C stop. **If it is not, the compile is CI's.** You do not wait a second window, and you do not queue a chain behind a wait.
3. **What goes to CI:** commit and push to `main` as for A, B, C. A red run on `main` between commits is accepted until the candidate (as it was for 5b and 5c); **a red run at the candidate is not.** CI is GitHub's machine, not the owner's.
4. **The price, so that you pay it carefully:** CI is slower than a local run, so **read your own diff once more before each push**: the two faults of 5b and 5c (the plural placeholder, the test's list) were findable by reading. One coherent commit per fault, no force.
5. Delete `release-0-12-1-logs/scripts/test4.sh` and the waiting chain; `tools/quiet.sh` stays untracked and is removed at the end, as you said.

## 2. `libc` and the one `unsafe`: approved, with conditions

Your question: `libc::statvfs` with one `unsafe`, or a `df` subprocess. **`libc`.** A subprocess is a program the server must find (a minimal image has none) and whose output it must parse; one audited call is the smaller risk. Conditions:

1. **One `unsafe` block**, in `space.rs`, in `free_bytes` only. Today there are two (the call and `assume_init`): write it as one block (`let mut found: libc::statvfs = unsafe { std::mem::zeroed() }` together with the call, or one block that does both), with one `SAFETY:` comment that says what the pointer is, that the structure is plain data, and that the result is read only after the call returned 0.
2. **The `allow` sits on that function**, not on the module: replace `#![allow(unsafe_code)]` at the top of `space.rs` by `#[allow(unsafe_code)]` on `free_bytes` (the crate root keeps `#![deny(unsafe_code)]`, which is what makes one allow visible).
3. **A source test keeps it one**: `crates/planeter-store/tests/unsafe_scan.rs` (like the delivery engine's ENF-2 test): the word `unsafe` appears in **no** file under `crates/*/src` except `planeter-store/src/space.rs`, **exactly one block there**, and **every other crate root** (`lib.rs`, `main.rs`) still holds `#![forbid(unsafe_code)]`. A second `unsafe` anywhere fails the build.
4. `docs/dependency-policy.md`: a row for `libc` as a **direct** dependency of `planeter-store` (`cfg(unix)`; the lock gains one edge, no crate; version 0.2.189 as in the lock). The threat model and the security review get the sentence from me; you only write the row.
5. The wording for the notes (step 6): "one `unsafe` call, in `planeter-store`, to ask the filesystem for its free room; held to one by a test".

## 3. What I read in your uncommitted diff, and three changes

Read, not compiled. The marker table in the **same transaction** as the drop; cleared only after `VACUUM` and a **successful** truncating checkpoint (retried five times, 200 ms apart, `busy` read from the first column); the check before the drop and before a retry (2 × the file + the `-wal`; the SQLite temporary directory in the order SQLite uses; a filesystem that cannot be asked is taken to have room, said in the comment); the failpoints in a debug build only; the numbers in the error. That is what I asked for.

1. **The rewrite belongs to one place.** Today every constructor (`SqliteAccountStore::new`, `SqliteCredentialStore::new`, `SqliteSessionStore::new`, `AccountService::new`) calls `prepare`, and each finds the marker and **rewrites again** if the first start's checkpoint was busy (up to four silent rewrites in one start, three with no line). Change it: **only `new_observing` runs the check and the rewrite**; the other constructors still drop `sessions` and write the marker (in the transaction, as now) and **do not rewrite**. The server's start-up calls `new_observing` first or later; whichever order, the rewrite happens once, announced, and a marker left by a test or an operator command is finished at the next server start. Say in the doc comment that a marker with no rewrite is normal for anything but the server.
2. **The allow on the function** (2.2) and **one block** (2.1).
3. **`contexts.tsv`** has four new keys without a line (you said so); add them. And `provider.line.*`: say in the report whether the other start lines are catalogued (E.5 of my last answer).

Not changed, said so: the marker is a table (`pending_rewrite`); it is created `IF NOT EXISTS`, holds nothing, and its presence is the whole fact. I accept that over a row in a settings table: there is none to put it in.

## 4. The look runs in CI

`tools/rewrite-look` is the evidence for the four scenes; it needs a small filesystem for the short-disk scene. **On the CI runner a tmpfs is one line with `sudo`** (`sudo mount -t tmpfs -o size=…`); the user-namespace route you wrote is blocked on `ubuntu-24.04` by AppArmor unless the runner lets it, and works on your machine. So:

1. Give `rewrite_look.py` **two ways to get the small filesystem**: your user-namespace one, and one that **takes a directory that is already a small tmpfs** (`--small-fs DIR`), so that CI mounts it with `sudo` and hands it over.
2. Add the look to `build` in `ci.yml` **after the debug `planeter` binary exists** (as `pages-look` and the hop looks run): mount, run, unmount (`always()`), non-zero exit on any expectation. The looks need the **debug** binary (the failpoints); that is the one `build` already makes.
3. The five scenes stay as you wrote them (refused, roomy, killed, failed, short), each searching the file, the `-wal` and the log for the old cookie value, and the peak sampled every 50 ms in `roomy`.
4. **Save the run's log** under `release-0-12-1-logs/step4/` when you report (the CI log is not kept for ever).
5. A look that cannot be made to pass on the runner is a **STOP** with the log, not a loosened expectation.

## 5. Order

1. The three changes (section 3) and the `libc` conditions (section 2) in the working tree; read the diff once more.
2. **One commit** "0.12.1 (4): …" including `tools/rewrite-look` and the `ci.yml` step; push to `main`.
3. Follow CI; fix each fault in its own commit (section 1.4).
4. **STOP and report** when the head commit's run is green in all jobs **with the look in it**, with: the diff size; the run id; the look's log; the lines the server prints (en and ja) and whether the other start lines are catalogued; the Japanese messages new since the first request (a sheet from `tools/i18n-sheet`, for me to read; **generating the sheet compiles: it follows the section 1 rule**); the dependency-policy row; ENF-2 on the release binary (CI's `enf2` job shows it).
5. After my answer: steps 6 to 8 of the first handoff.

## 6. Not to do

No second wait for a quiet machine. No whole-suite local run. No change to the ten seconds of the hop's cookie, no stacked tables (IS-112), no setting. Do not commit `tools/quiet.sh` or `release-0-12-1-logs/scripts/`.
