# After the sandbox fix: recovery's second look, the gate's options, the review tier (IS-92, IS-93) — Implementation Handoff (v1)

| | |
|---|---|
| Document | Follow-ups of the approved IS-87 package: your open questions 1 and 2, and three findings of the review. Small. |
| Status | Written 2026-12-04. Do before the sui-id run and the workspace dependencies. |
| Basis | SCHEDULE D-170; RFC 004 D-6 (the note of 2026-12-04); RFC 010 Amendment 3 C and D; `planeter-transport/src/recovery.rs`; `.git-exclude/reviewed/sandbox-fix-review-v1.md`. |
| Audience | Dev team. **Heat: CI does the repeated runs; locally the touched crates' tests through the runner; no whole-suite run.** |

## 1. An unattended run looks again before it gives up (IS-92)
- **Rule:** in an **unattended** run, at **each** look at the witnesses (the plan in `auto`; the first look in `recover`; the look under the lease): when the look has blockers and **all** of them are `foreign_process` or `processes_uninspected`, look again every 250 ms, for at most 2 s at that look, then decide as today. One helper, not three loops.
- **Unchanged:** the condition for acting (the last look must have no blocker); any other blocker means no waiting; an administrator's run; the sentences, codes, records and metrics.
- **Tests** with the injected process table: uninspectable once, then gone, at each of the three looks → recovered; stays → left to an administrator, flag set, same blocker; with another blocker beside it → no wait; an administrator's run as before. Each look's second look removed fails its test (mutation).
- **Then remove `tests/common/host.rs` and every call of it** (`bc20e64`), keeping the server log in the assertion message. Repeat the three binaries in CI as you did (80 rounds). If one fails, **bring me the log; do not restore the lock**.
- The module's documentation, `docs/propose.md` ("Recovery", if it says otherwise) and one CHANGELOG line.

## 2. The release gate cannot be given other options (IS-93)
`planeter-pin-check` refuses a `release.yml` that names `GATE_FLAGS` or `CONTAINER_ENGINE` anywhere (workflow, job or step `env`, or a command line). Tests for each place; the mutation fails.

## 3. The review tier's sandbox set (Amendment 3 C)
The derived set is the test binaries **of `planeter-prikk`** that ask `sandbox_gate::sandbox_works()` (still derived, never listed; an empty set still fails). `tools/tests/gates.sh` and the sentence in `docs/RELEASING.md` follow.

## 4. Two sentences
`release.yml`'s release notes: "bundles all three" → "bundles them all". `docs/container.md`, "Measured": add rootless Podman 6.2.1 with what was measured on it, and nothing more.

## Non-change scope
No limit, ceiling, sandbox flag or documented container option; no change of what recovery does once it acts; no dependency; no edit of STATUS, SCHEDULE, ledgers, RFCs, threat model, security reviews; no tag, no publish.

## Required evidence
Commits (hash → what); the new tests and their mutations; the repeated rounds' run id and result; the review tier's new set as it prints it (do not run it for show); CI green on the last commit, all jobs; deviations. Final reply: the review-request path only.
