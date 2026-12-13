# RFC 016 stage 1, handoff 1 (0.13.0 step C): one failing test on CI — Fix Handoff (v1)

| | |
|---|---|
| Document | **A fix, not a new step.** CI on `9b4070c` (run `49119551667`) is red on **one** test; the move itself is not in question. |
| Status | Written 2026-12-13 (SCHEDULE D-212). |
| Audience | Dev team. **A short review-request package, then stop.** Do not start handoff 2 (it is written after CI is green). |

## What failed
`planeter-pin-check --test shell_tools`, test `gates_clean_up_on_every_way_out_and_refuse_what_they_must`, at `tools/tests/gates.sh:350`:

> FAIL ...says how many files and which crates it looked at: [looked at 11 files of: planeter-i18n] not in: …

The fake crates tree of that test (line 333) now lists **twelve** crates, so `tools/package-keys/check.sh` correctly prints `looked at 12 files of: planeter-i18n …`; the assertion still expects 11. **It is the only target that failed** (`error: 1 target failed`). The steps after *Test* in the `build` job did not run, and `publish-dry-run` was skipped, so **other failures may be hidden behind it.**

## What to do
1. **Fix the expected count at `tools/tests/gates.sh:350`** (`11` → `12`). Search the other gate tests and the tools' README files for a count of crates, files or packages that the twelfth crate changes (I found no other `11` or `eleven` in `tools/`, `.github/workflows/` and the tools' READMEs; confirm with your own search, and fix what you find in the same way).
2. **Run what can run without compiling the workspace**: `sh tools/tests/gates.sh` as the test runs it, capped (it builds nothing). Paste its tail. **Do not run the whole suite on this machine.**
3. **Read the steps that come after *Test*** in `ci.yml` (clippy, doc, ENF-2, deny, audit, the pins, the publish dry run: `cargo publish --workspace --exclude planeter-runner --dry-run --locked`, which packages the engine for the first time) **against the new crate**, and say in the package which of them could fail for the twelfth crate and why you think it will not (its manifest fields, its `include`/`exclude`, files that `cargo package` would leave out, `#![forbid(unsafe_code)]`, the dev-dependency `argon2`). Reading only; CI is the run.

**One commit** (the fix), local; **I push and read CI.** Do not rewrite earlier commits. No edit of STATUS, SCHEDULE, ledgers, RFCs, the threat model or the security review.

**Final reply: the review-request path only.**
