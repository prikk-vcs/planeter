# Release 0.12.0: finishing the candidate, second round — Implementation Handoff (v2)

| | |
|---|---|
| Document | `release-0-12-0-finish-handoff-v1.md` (with its §6) stands. **This v2 changes the heat rule, the order and two things that need the owner.** |
| Status | Written 2026-12-07. |
| Basis | `.git-exclude/reviewed/release-0-12-0-finish-review-v1.md`. |
| Audience | Dev team. |

## 0. The heat rule for this package (replaces v1's "one quiet check")
- **A run that compiles nothing** (prebuilt binaries, scripts, `cargo package --list`, `gh`, a push for CI) **needs no quiet window.** Run it with `nice -n 19` under `systemd-run --user -p CPUQuota=100%`, one at a time, **with a time box you state first**; a sampler stops it at **95 °C**. Report the CPU temperature at the start and end of each.
- **A run that compiles** (the sheet tool, a test build) keeps the quiet rule with a wait of **at most 60 minutes**; then stop and say so. Do not queue chains behind a wait.
- Everything else of v1 stands: your own images and containers by name only, never `prune`; scratch under `.git-exclude/tmp/`, deleted by exact path after; nothing added to this machine's trust store.

## 1. Order (each step stands alone; stop and report at any doubt)
1. **Push `31e8437` now** (approved). Nothing else rides on it.
2. **Documents, no heat** (one commit): `CHANGELOG.md` item 3 and `docs/RELEASING.md` "Restore a repository's `.prikk` whole" made exact (v1 §6.4: **say only what prikk's letter and your own look hold**; the case that prikk 0.63.0 only warns on `verify` is *prikk's account*: say "prikk reports", do not claim you measured it); the notes' first item (v1 §6.3: prikk 0.64.0 came out after the candidate; which sentence is true is decided in 4); the sui-id sentence (v1 §6.5); T5's prikk row ("0.64.0 exists, not adopted"); README if it quotes the Japanese count (after 6); RELEASING's log row. Run only the tests that read these documents (`accounts_doc`, the README, CHANGELOG and RELEASING tests, `keys_doc`): they are runs that compile. **If the compile cannot start in 60 minutes, push the documents and let CI be the test**; say that you did.
3. **T7(a), the upgrade from 0.11.0** (v1 §1, unchanged, now under the §0 rule). Re-fetch into a new scratch directory: the released 0.11.0 `planeter` (tarball and `.sha256`), prikk 0.60.0 (its `.sha256`), prikk 0.63.0 (checked against `prikk.sha256`), and the candidate's binary from **the rehearsal run 47641723655** (`gh run download`, the x86_64 tarball of its build job; say its sha256). First on `PATH` is the prikk of the step, and `prikk --version` heads each saved output. **Time box 30 minutes for the whole look; if a step does not carry over, stop and tell me before anything else.** Then the going-back look, once.
4. **The CI look on prikk 0.64.0** (v1 §6.2): a throw-away branch, GitHub's machines only. Report by test name; do not fix.
5. **§4 (`package-keys`)**: read your diff once more yourself, **run the script on a planted key in a throw-away worktree (red) and on the real tree (green), and `tools/tests/gates.sh`** (all no-compile; `cargo package --list` is not a compile), then commit with the evidence. CI on the push must be green on its new step.
6. **T7(b): the owner pulled the image on 2026-12-07** (I checked: `ghcr.io/prikk-vcs/planeter-rehearsal@sha256:524d91968ede7af4d60fc8c68a0bead3d3b03623cbb4b2d1869eaf85d2c3f5a1`, the digest of the rehearsal's attestation, is in the local store; amd64, made 2026-12-06 11:16 UTC; it is **the owner's pull: do not remove it**, and remove only the containers you make, by name). It is the image of `a58d55c`; the tag commit differs by documents, catalog and sign-off data only, so the pages are the same. Then: then v1 §2 on that image (`tools/browser-gate --image …` and the account flows), minus the `bwrap` look, which is **already measured** (the rehearsal's image job: `bubblewrap 0.12.0-1~deb13u1`). **If the image is not available, do not build one**: say so and the notes say the pages were not seen in a browser on the release image.
7. **The Japanese sign-off** (v1 §3 B). **The owner chose (a) on 2026-12-07: the sheet build may run now, capped, even when the machine is not quiet**: `nice -n 19`, `systemd-run --user -p CPUQuota=100%`, **a time box of 45 minutes** you state first, the 95 °C stop, one build only, and the heat lines in the report. No quiet wait for it. Do it once: sheet, sign-off record, baselines, the notes' Japanese line, README. (I read the 17 column-heading rows I had not seen before: no change to the five corrections.)
8. **The tag commit** (v1 §5): CI green on all jobs; the diff from `a58d55c` listed with what each part is; **stop**, the tag is the owner's.

## Required evidence
Commits; each run's time box, temperatures and outputs (T7(a) in full: the start's lines, the answers, going back); the CI run ids (31e8437, the documents, §4, the 0.64.0 branch); what was not done and why. Final reply: the review-request path only.
