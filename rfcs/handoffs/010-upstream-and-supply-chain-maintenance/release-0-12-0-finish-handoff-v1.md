# Release 0.12.0: finishing the candidate — Implementation Handoff (v1)

| | |
|---|---|
| Document | The candidate `a58d55c` passed its tier, CI and the rehearsal. **What remains is small:** the upgrade from 0.11.0 nobody has run, the account pages in a real browser, five Japanese corrections, and one gate fix. Then the tag commit. |
| Status | Written 2026-12-06. |
| Basis | `release-0-12-0-candidate-handoff-v1.md` (T7 as written there, shrunk below); `.git-exclude/reviewed/release-0-12-0-candidate-review-v1.md`; `docs/RELEASING.md` (the tag commit after a release-tier commit, RFC 010 Amendment 2). |
| Audience | Dev team. |

**Time and heat.** The owner wants this finished with care and without more waiting than the machine forces. **One quiet check before each build or run, as before. No release tier again** (the diff after `a58d55c` is documents, catalog wording, sign-off data and CI/tier scripts). CI does the rest. Your own images by name only; never `prune`.

## 1. T7(a): the upgrade from 0.11.0 (first; it decides whether anything else here matters)
Scratch directory under `.git-exclude/tmp/`, deleted after. **Download the released 0.11.0 `planeter` binary** (its tarball and `.sha256`) and **prikk 0.60.0** (its archive; check against its own published `.sha256`: this is a one-off check of old files, not a pin). Run 0.11.0 with prikk 0.60.0 and make: two accounts (one with a password, one linked to a stand-in provider if cheap, otherwise password only), a token, a signed-in browser session (a cookie from a real sign-in), two repositories (one with history, one with an open proposal). Stop it. **Copy the data**, then start `a58d55c`'s release binary with prikk 0.63.0 on the copy. Show, saving each answer:
- the start's lines (how many sign-ins ended; the file rewritten; the disk it took, and the database size before and after);
- the old cookie refused; the password sign-in works; the token works;
- both repositories still format 8 (`format show`), readable, `verify` passes; a delivery to one leaves it 8; the proposal is still there and can be read;
- a **new** repository is format 10.
**If anything does not carry over: stop and tell me, before anything else.** Then, once, on a second copy: start 0.11.0 on the data the candidate touched, and **say what happens** (the notes say going back was not tried; this makes it tried). Do not fix anything.

## 2. T7(b): the account pages in a real browser, smaller
On the candidate's release binary, through `tools/browser-gate`'s throw-away image (`--image`), in headless Chrome: sign in with a password; make a token and use it from `curl` (200); revoke it and see it refused; change the password and see another sign-in end; end that other sign-in; open the log. **Once in English and once in Japanese** (a language cookie). **One flow by keyboard only** (Tab, Enter): the token form. Save the pages' text and a screenshot of each page; read your own screenshots and say what looks wrong. Also: `bwrap --version` inside the image, and `prikk --version`. No provider run.
If this needs a change to `tools/browser-gate`, keep it small and say so.

## 3. The Japanese, and the notes
Apply the five corrections of the review (a table of key, now, correction) as one commit, catalog only. Regenerate the sheet; **record the sign-off as on 2026-12-02** (commit `5aab6a0` is the model): reader "the architect of the project (an AI assistant, Claude), reading on the owner's delegation on 2026-12-06", with the sheet's fingerprint, and regenerate the baselines. Then the notes' last "What is not done" line (Japanese unread) changes to say: the 131 were read by the project's architect, an AI assistant and not a native speaker, on the owner's delegation, five were corrected. Look at how 0.10.0's notes said it and do the same. `README` and the `--status` line of the server if they quote the count. Run the i18n tests, nothing else heavy.

## 4. `package-keys` in CI and in the review tier
Run the release tier's `package-keys` step in CI's build job and in the review tier (it takes a second). Show it red on a planted key in a package (a throw-away worktree), green on the real tree. Update `tools/gates.sh --help` and RELEASING's tiers paragraph.

## 5. What the tag commit needs
The commit after these, **documents-only apart from §3's catalog and sign-off data and §4's scripts**: CHANGELOG (whatever §1 and §3 change), RELEASING's log row. CI green on it, all jobs; the targeted tests of what changed. Say if the diff from `a58d55c` contains anything else, and then stop: the rule is that anything else needs a second tier.
Not in this package: the tag, any publication, deleting the rehearsal's package (the owner's), STATUS, SCHEDULE, ledgers, the threat model and the security review (mine: I am writing them now).

## Required evidence
Commits; §1's saved outputs and what happened going back; §2's pages, screenshots and your reading of them; §3's sign-off record and notes; §4's red and green; CI run ids; heat lines; deviations and open questions. Final reply: the review-request path only.

## 6. Addendum, 2026-12-06 (later): prikk 0.64.0 and sui-id 0.97.1 came out; what it changes here
Records: SCHEDULE D-180, ledger PK-106 and ID-16. **Nothing of 0.12.0's code, pins or floor moves.** What follows is for the finish package.

1. **The prikk on this machine is now 0.64.0** (the owner installed it). **§1 and §2 use 0.63.0 explicitly**: the downloaded archive checked against `prikk.sha256`, first on `PATH`, and each saved output starts with `prikk --version`. No test "with prikk" is run locally for this package on 0.64.0 and counted as evidence of the candidate. §3 and §4 need no prikk.
2. **0.64.0 passes our version check (`>= 0.63.0`) and nobody has run planeter on it.** So that the notes say something true, **one CI-only look**: a throw-away branch from the finish package's last commit (never main; deleted after), `PRIKK_VERSION=0.64.0` and the four archives' checksums taken the way IS-102 took them (GitHub's asset digests; list how), and CI's jobs that run the tests with prikk. **Nothing on this machine.** Report failures **by test name** and do not fix them. `pin-check` or `floor-check` may go red on the branch because of the pin: say that is the expected one and what else is red. If it is green, the notes say "tried with 0.63.0, and in CI with 0.64.0"; if not, "tried with 0.63.0 only; do not upgrade prikk under it". If you cannot do it in the time, say so and use the second sentence.
3. **The notes' first item** (floor) says that prikk 0.64.0 came out after the candidate, and which of the two sentences in 2 is true. T5's table: the prikk row says "0.64.0 exists (2026-12-06), not adopted".
4. **The notes' sentence on a restored `.prikk` is made exact** (`CHANGELOG.md` item 3; `docs/RELEASING.md` "Restore a repository's `.prikk` whole"). Read prikk's letter §3 (`.git-exclude/upstream/prikk/receive/2026-12-06-0-64-0-is-out-the-archive-lock-id-and-your-clone.md`): in the case of a format-10 repository whose `FORMAT` reads 9 over a `trust/` that disagrees with its anchor, **0.63.0 warned and exited 0** and only `format upgrade` refused; 0.64.0 exits 1. Say what is true for 0.63.0 for the cases we state, and do not claim more than prikk's letter and your own measurement hold. Say in the evidence what you did not measure.
5. **sui-id:** the notes' line on sui-id 0.96.0 gets one sentence: sui-id says its 0.97.1 changes the stop at its own pages; **we have not run planeter against it.** No provider run in this package; it is after 0.12.0 (IS-109).
6. These edits are documents; the diff from `a58d55c` stays documents, catalog, sign-off data and gate scripts. If the CI look needs anything else on `main`, stop and tell me.
