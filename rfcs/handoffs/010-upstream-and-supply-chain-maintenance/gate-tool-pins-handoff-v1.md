# The local gate says which tools it ran, and refuses the wrong ones (IS-79) — Implementation Handoff (v1)

| | |
|---|---|
| Document | **First package of 0.12.0** (SCHEDULE D-160). The local release tier of 0.11.0 ran `cargo-audit` **0.22.2** against the workflows' pin **0.23.0**, and did not say so; nobody could tell from its log which tool made the evidence. CI installs the pins and its `supply-chain` job was green, so no advisory was missed, but **evidence that does not name its tool is not evidence of the pin**. Small, tooling only, no product code. |
| Status | Assigned 2026-12-02. |
| Basis | RFC 010 Amendments 1 and 2; `tools/gates.sh` (the block "tools and the fresh advisory database", about line 500); `.github/workflows/ci.yml` (the `cargo install cargo-deny --version …` and `cargo-audit` lines); `planeter-pin-check` (one version across the workflows); STATUS IS-79. |
| Audience | Dev team. **Heat rules (Amendment 2): one heavy job at a time through the runner; no tier twice on one commit; this package needs no release tier and no review tier (see "Evidence").** |

## The decisions
1. **The gate prints, in its log header, the version of every tool it is about to rely on**: the compiler (it does), `cargo-deny`, `cargo-audit`, **and the `prikk` first on `PATH`** (`prikk --version`), each on its own line with the path it resolved to. A reader of the log six months later must be able to say which versions made the green.
2. **It compares each with the pin, and refuses a mismatch.** The pin of `cargo-deny` and `cargo-audit` is the one in `ci.yml` (the same value in every workflow: `pin-check` already enforces that; the gate **reads the pin the way it does today**, from the commit it gates, not from the working tree). A tool whose `--version` is not the pin is not accepted: the gate **installs the pin once into `.git-exclude/tmp/gate-tools/` as it does now** (this is how 0.10.0 did it, and the model), then checks again, and **stops with one sentence** that names the tool, the version it found, the pin, and what to do, if it is still not the pin. **Today's check is `grep -q "$v"` on the output, which accepts `0.20.20` for `0.20.2` and any text that contains the number: make it an exact comparison of the version field.**
3. **`prikk`:** the gate has never named the prikk it ran the real tests with, and they are the reason the review and release tiers exist. **Print it. Refuse a prikk below `MIN_PRIKK_VERSION`** (the floor of the commit being gated, read as `floor-check` reads it). A prikk **above** the floor is allowed and **said** ("prikk 0.61.0 is above the floor 0.60.0 and above CI's 0.60.0: the run is evidence for this version only"). The evidence line in the result says the version too.
4. **The commit tier** (the developer's own, where the developer is) **prints the versions it can see and refuses nothing**: it does not run the supply-chain tools and must stay light.
5. **No new dependency, no network call that is not already there.** Printing a version is `--version`; nothing else.

## Change scope (each its own commit; tree clean and CI green before the next)
1. **The exact comparison and the refusal** (decisions 1, 2), with a stand-in `cargo-audit` and `cargo-deny` under `tools/tests/` (the way `run-capped.sh` is tested: stand-in sysfs and proc; **deterministic by construction**, no real install, no network): a tool at the pin passes; at an older version, at a newer one, at a version that merely **contains** the pin's text, and absent: refused or installed-then-checked, each with its sentence.
2. **`prikk` in the header and the refusal below the floor** (decision 3), tested with a stand-in `prikk`.
3. **The log header and the result line** carry the versions; **`docs/RELEASING.md`'s paragraph about the tiers says so in one sentence** (the log names its tools; a mismatch stops the tier).

## Evidence (light, strict)
- **The mutation:** make the comparison inexact again (`grep -q`): the stand-in test for "contains the pin's text" fails. Show it.
- `cargo test --locked -p planeter-pin-check --test shell_tools` once through the runner (the shell tests of the gates and the runner), CI green on the final commit (all jobs).
- **One real look, not a tier:** run `tools/gates.sh --tier docs` (or the lightest tier that prints the header) once on the final commit and attach the header lines. **A release tier is not run for this package**: it changes the tool that makes the evidence, not the product, and the next release tier will run it for real.

## Non-change scope
No product code; no pin moves (the pins stay `cargo-deny` 0.20.2, `cargo-audit` 0.23.0); no change to what a tier runs, to the runner, or to CI; no edit of STATUS, SCHEDULE, the ledgers or the threat model (mine); no tag, no publish.

## Acceptance criteria
A tool that is not at the pin cannot make a green tier; the header names every tool and the prikk it ran with; `0.20.20` is not accepted for `0.20.2`; the mutation fails the test; the commit tier is as light as before (state its time before and after).

## Required evidence
Commits (hash → what); the test's cases and the mutation; a header from a real run; the commit tier's time before/after; CI's run id; deviations and open questions. Final reply: the review-request path only.
