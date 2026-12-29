# STOP THE LINE: main is red since `b8bbb57` (the 0.71.0 floor), one test — Implementation Handoff (v1)

| | |
|---|---|
| Document | **CI is red on every push since `b8bbb57` and on both dispatches (`52410442216`, `52410555255`; also `52410849161` and `52410881551`, which are only my documents on top).** One job, `build`, one test: **`recovery_converges_wherever_a_300_patch_accept_is_killed`** (`crates/planeter/tests/propose_kill.rs:465`): *"[70pct] the accept had already finished (263681 of 263681 bytes, 300 pending): the window was missed"*. The package's local `cargo test -p planeter` (123 passed) did not see it: it is a **race with the speed of the machine**, and CI's runner is faster than the development machine. **This is the first thing you do, before T6 and T7** (they wait; your T6 commit `2d225ae` stays local; **nothing is pushed by you**, I push after reading the tip). I pushed `b8bbb57` after reading the tip and before CI had run: **my slip**, the same as in 0.15.0; the red is mine to have caught sooner, and the fix is yours. |
| Status | Written 2026-12-29 (SCHEDULE D-257). No tag, no publication. |
| Audience | Dev team. Heat rules as before (one heavy job at a time through `tools/run-capped.sh` after the quiet check; **watched**; stopped at 95 °C by process id). **The working copy is shared: read-only except your own paths, explicit pathspecs, no reset/checkout/stash.** |

## What I read (to be checked by you, not trusted)
- The test kills the server when the repository's `.prikk` has grown to `pct %` of the full growth of one 300-patch accept, **polling every 2 ms** (`kill_and_recover`, lines 481 to 502), and then **asserts that the kill fell inside the accept** (`assert_kill_in_window`: `0 < grown < full_growth` and nothing pending).
- On CI at 70 % the poll found **all 263,681 bytes written** and all 300 patches pending: the accept took **less than one poll** to go from below 70 % to done. (The 15 % and 40 % points passed, by luck of the poll.)
- **prikk 0.71.0's notes: "import waits for the disk once per chunk (4 MiB or 4,000 objects), not once per object"** (row 12 of your table, which I read as "faster; the interrupted-import behaviour is the thing to look at": it also applies to `sync accept`'s writes). **A 300-patch accept is now one chunk: its bytes arrive together.** On the development machine, under a CPU quota and other projects' load, it was slow enough to be caught; on a fast runner it is not.
- The same reasoning puts at risk **`a_server_killed_in_the_middle_of_a_1000_patch_accept_…`** (it passed at 10 % on CI: by margin, not by design).

## T8. Make the window deterministic (test only)
1. **Show the cause first** (read-only, one run each, small): time one 300-patch accept on **0.70.0 and on 0.71.0**, at one core and uncapped-but-quiet (the milliseconds, and how the bytes grow in 1 ms steps: a sampler at 1 ms of `prikk_bytes` during the accept). **Say whether the bytes arrive in one step on 0.71.0 and gradually on 0.70.0.** If it is not so, stop and tell me: my reading is wrong.
2. **Fix the test so that a kill point inside the accept exists by construction, not by the speed of the machine.** My criteria (you choose the means, say which and why):
   - **No sleep and no poll interval is the synchronisation.** (A shorter poll only moves the race.)
   - **It still asserts what it asserted:** the kill is inside the accept (some bytes written, nothing pending), **recovery converges, exactly one revision, the resumed accept's text**. **`assert_kill_in_window` is not weakened and no point is dropped silently** (15, 40, 70, 90 %, or the points the new design gives: say so).
   - The means I would try first: **an accept that spans several of prikk's chunks** (more patches than one chunk holds: 4,000 objects or 4 MiB: say how many patches that is in this fixture and what the fixture costs to build and how long the accept then lasts), so that the bytes grow in steps whatever the machine; **or** a kill at a *step* of the accept that is visible from outside without timing (a file that appears, the lease record, a journal line). **If neither exists, say so and propose.**
   - **Not acceptable:** `#[ignore]`, a retry loop that hides a miss, a lower `pct` list that happens to pass, a longer artifact that only makes the race rarer.
3. **Evidence:** the new test **10 times in a row at one core** (heat watched), **and once at four cores** (a faster machine: the case that failed), all green; the same for the 1,000-patch test (it too). **I read CI after I push**: that is the proof; say that it is not yet.
4. Gates, one at a time: fmt, floor-check, pin-check, clippy `-D warnings`, `cargo test -p planeter --test propose_kill` (and `-p planeter` whole once). **Test-only change**: if the cause needs a code change (the server's accept or recovery), **stop and tell me**.
5. **Commit** (one, own paths only) on top of `2d225ae`; a short review request `prikk-0-71-0-ci-red-review-request.md` with item 1's numbers.

## Then
T6 and T7 as written (`prikk-0-71-0-floor-fix-handoff-v1.md`), with one addition to T7: **the same race may hide a real behaviour of 0.71.0's accept: is a kill *inside* a chunk now all-or-nothing, and what does recovery see?** (T8's item 1 answers it; put it in T7's table.)
