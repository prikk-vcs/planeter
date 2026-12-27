# Release 0.15.0 candidate: addendum — prikk 0.71.0 is out and is on this machine

| | |
|---|---|
| Document | Addendum to `release-0-15-0-candidate-handoff-v1.md` (§1, "say whether upstream has a newer prikk"). Written 2026-12-28 (SCHEDULE D-248). Nothing else of that handoff changes. |

**prikk 0.71.0 was released on 2026-12-28 and the owner installed it on this machine** (`~/.cargo/bin/prikk` reports 0.71.0). **0.15.0's floor stays 0.70.0**: this release changes no prikk behaviour we rely on, and the move to 0.71.0 is **0.16.0, a release of its own** (ROADMAP, D-248), with its own measurements.

**What that means for your evidence, which is the reason for this note:**
1. **Every run that needs a prikk uses the 0.70.0 binary the tools fetch** (`tools/upgrade-look/fetch.py`, checked against its published `.sha256`) **first on `PATH`**, as in every earlier candidate, and **the image's prikk is 0.70.0**. **A run that finds `~/.cargo/bin/prikk` first is not evidence for this candidate**: say in the report, per run, which prikk it used (`prikk --version` printed into the log).
2. **Do not fix, adapt or "make green" anything because of 0.71.0.** If a test under the machine's 0.71.0 differs from 0.70.0, **tell me what and where** (one line each) and do not change the code: it is data for 0.16.0.
3. **The floor check is a minimum**: the candidate accepts 0.71.0 and later (it does not refuse it). **Do not claim 0.71.0 as tried** anywhere in the notes or the README: the sentence "which prikk it has been tried with: 0.70.0" stays true.
4. **The way-back run** (the released 0.14.0 on the 0.15.0 file) uses prikk 0.70.0 as well.

**Final reply: the review-request path only.**
