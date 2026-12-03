# Security review of the 0.11.0 work

| | |
|---|---|
| Document | The security pass before a release, for what changed since 0.10.0 (the earlier reviews stay as the records of those releases). A **review by the architect of the design, the code paths and the evidence**, not an external audit. 0.11.0 is **a compatibility release, kept small on purpose**. |
| Date | 2026-12-02. Basis: threat model v0.11 (C-17d, C-20j), the candidate review request (`release-0-11-0-candidate-review-request.md`) and the tag-commit package, ledger PK-96, SCHEDULE D-156…D-158; the release tier on `8748c80` (all 17 steps, 1,710 tests in each of four runs; I verified the log), CI on the commit tagged, the dry run of `release.yml` (`46646663837`), my own whole-suite run against prikk 0.60.0 on 0.10.0's code (1,692 passed, 5 failed: the reason for this release). |
| Verdict | **No open finding blocks 0.11.0.** One compatibility defect of 0.10.0 on prikk 0.60.0 (IS-78) is fixed; it was a behaviour change, not a security hole (nothing unverified was ever published as a branch, and the delivery rule refused any received ref). |

**Correction, 2026-12-03 (IS-87).** This review, and those before it, did not find that planeter's sandbox cannot start `prikk` or `curl` on Debian- or Ubuntu-based x86_64 systems, **the published container image included**; every release from 0.1.0 carries the fault. Statements here that rest on the image running (the dry run's image gate "starts it") are weaker than they read: that gate ran `--version` only. The fault fails closed: no confinement was weakened. See RFC 010 Amendment 3.

## Surfaces

| Surface | What it defends against | Controls and evidence |
|---|---|---|
| **History received under an unadopted key** (T-17, T-20; C-17d, C-20j) | a repository or an archive that looks verified when part of its history is not | planeter reads prikk 0.60.0's `received_unadopted[]`: creation says *not verified* and refuses what no carried key can verify, as on 0.58/0.59; the delivery rule counts the array as well as the received refs; the page says the history is kept apart and not verified (*test* with the real 0.58.0 and 0.60.0 documents; the three creation tests unchanged on both versions; *measured*: the five failures of 0.10.0 on 0.60.0 before, none after) |
| **The floor** (T-11) | an older prikk that lacks the reports planeter now reads | the server refuses to start under 0.60.0, naming the floor, in nine test versions below it; the client refuses in English and Japanese; the image carries 0.60.0, its asset checked against the release's own `.sha256` at build; the dry run's image gate runs `prikk --version` and the glibc check inside both architectures' images (*test*, *gate*, *seen*) |
| **A fresh stage** (T-20) | a delivery that needs a merge or a seal the forge never makes | measured on the released 0.60.0: a copy of the live repository lands the archive as a received copy and leaves the branch where it was; a fresh stage adopts it; the stage stays fresh (*measured*, PK-96) |
| **`lock-conflict`** | a refusal misread (a lock conflict taken for a plain failure, or the reverse) | the id is read when present, the words as the fallback for the text-form call that prints no document; a test per source and the end-to-end propose case (*test*, mutation) |
| **A damaged trust-policy container** | a page that says "verified" over a damaged repository | prikk 0.60.0's `log` refuses it; the history page is an honest outage (`503`), never verified, never a wrong page (*test*) |
| **The read-path cost table** (T-9) | admission budgets that rest on a measurement of an older prikk | re-validated on 0.60.0: 77 rows, none tripped its ceiling, the `extract` rule stands (*measured*) |
| **The development machine** (not the running service) | gates that heat a person's computer and evidence that repeats itself | the runner's default cap is a sixteenth of the cores, refused below 200 %, with a per-user lock and a sampler; the review tier is what CI cannot do; the whole release evidence ran **once** on this release (*gate*, RFC 010 Amendment 2) |
| **What a package holds** (T-11) | a private key in a published crate | the `package-keys` step passed (456 files looked at, no private key in any package) (*gate*) |
| **Dependencies and the chain** | an advisory on the lock or the image | no third-party crate changed since 0.10.0 (the lock moved only the 18 `planeter-*` entries); no pin moved but prikk's; `cargo deny` and `cargo audit` 0 with no ignore against a database of 1,593 advisories (*gate*; **correction 2026-12-02 (SCHEDULE D-161): the first version of this line said the local tier ran `cargo-audit` 0.22.2 against the 0.23.0 pin; it did not: the tier puts `gate-tools/bin` first on `PATH`, where the pins are, and 0.22.2 was the developer's own binary looked at afterwards; the true gap was that the log did not name its tools, mended by IS-79**) |

## What was not done (said plainly)
* **No rehearsal of the release chain** (the change is a prikk version and its checksum; a dry run was run instead: RELEASING records why).
* **The earlier lists still hold:** no external penetration test or fuzzing campaign; no second factor (RR-10); rate limits in memory (RR-11, RR-13); **the sui-id sign-in through a running planeter server is still a stand-in** (RR-23).
* **0.10.0's code was not re-run on 0.60.0 in this release's package** to show the old behaviour again: the architect's own run of 2026-12-01 is the record.
* **The Japanese** of the three new messages was read by the architect, an AI assistant, **not a native speaker**, on the owner's delegation (the eighth record); the earlier seven readings stand.
* **The image was not started locally**; the dry run's image gate starts it on both architectures' native runners.
* **`trust export`/`import` and `init --format`** (prikk 0.61.0, not built): D-3 by statement and any use of prikk's chain wait for them; **a 0.61.0 `init` writes format 9, which would upgrade a repository a delivery replaces**: asked of prikk, not answered (ledger PK-96); **do not move the floor to 0.61.0 before it is**.

## Findings made on the way, all closed before this review
*Found by the architect, by running:* **0.10.0 on prikk 0.60.0**: five failures, two of them a trust-label consequence (a key left out reported verified; an archive no carried key can verify not refused); *found by the dev team:* the cost-table test that requires the re-measure at a floor change; a sampler report that complained on a one-second job; a racy test of the heat runner (fixed in the tag handoff); the local tier's `cargo-audit` that was not the pin (IS-79).

## Recorded for later
RFC 014 step 2 (a person's own pages) and step 3; RFC 013 D-3 by statement (waits for prikk 0.61.0 and its answer on `init --format`); the typed `repair`, `sync-accept-v1` and `doctor-report-v1` adoption; the real sui-id through a running server; IS-79.

## Residual risks accepted
RR-10…RR-23 as in the threat model; the not-done list above.
