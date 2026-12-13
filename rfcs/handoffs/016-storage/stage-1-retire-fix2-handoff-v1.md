# RFC 016 stage 1, handoff 2 (0.13.0 step D1): the pin check refuses the engine's own dev-dependency — Fix Handoff 2 (v1)

| | |
|---|---|
| Document | **A second small fix to D1.** CI on `d9bb04a` (run `49176699804`) is red on **one** test, and the cause is in D1, not in the fix you delivered. |
| Status | Written 2026-12-14 (SCHEDULE D-215). The first fix (`stage-1-retire-fix-handoff-v1.md`) is approved: the 42 cases equal against both binaries, the step traces identical (`.git-exclude/reviewed/stage-1-retire-fix-review-v1.md`). |
| Audience | Dev team. **A short review-request package, then stop.** |

## What failed
`planeter-pin-check --test pins`, `the_real_repository_passes`, and the maintenance gate's *Pin check* step:

> `crates/planeter-store-sqlite/Cargo.toml:29: the dependency planeter-store-sqlite has its own path: declare it in the root's [workspace.dependencies] and say workspace = true here (IS-89)`

It is the engine's dev-dependency **on itself** (`planeter-store-sqlite = { path = ".", features = ["test-support"] }`), which enables the `test-support` feature for its own integration tests. It is **the only failed target** (`error: 1 target failed`); the steps after *Test* did not run.

## Decision (mine): a narrow exception in the pin check, not a change of the manifest
IS-89's rule exists so that a path dependency is declared once, in the root, and cannot drift from the version of the crate it names. **A crate's dependency on itself, `path = "."` and its own name, cannot drift**, and the workspace form would carry a `version` that `cargo package` keeps, so that packaging would ask the registry for the engine's own, unpublished version (which is why you wrote the path-only form: it is dropped by `cargo package`). So:

1. **`planeter-pin-check` allows exactly this and nothing else:** a `[dev-dependencies]` entry whose name is **the package's own name** and whose `path` is exactly `"."`, with no `version`. Any other path in a crate's own manifest is still refused, with the same sentence. **Tests, red first:** the real repository fails now (the log above is the red run); a dependency on **another** crate with its own path still fails; a self-dependency **with a `version`**, or **in `[dependencies]`**, or with **`path = "../x"`**, still fails; the exact form passes. Say in the code's comment why (one sentence, IS-89).
2. **Prove the packaging claim, once, without a build:** `cargo package --no-verify -p planeter-store-sqlite --offline --locked` (nothing compiles), then **show the dev-dependencies the packaged `Cargo.toml` really has** (list the file from the tarball and paste its `[dev-dependencies]` table): the self-entry must be absent and every other entry present with a version. If cargo keeps the self-entry, **stop and say so**: then the design changes, and I decide.
3. **Run what is small:** `cargo test -p planeter-pin-check` (capped, niced; it is a small crate) and the same pin-check command the CI step runs on the real tree (read `ci.yml`'s *Pin check* step for it). Paste both tails. **Do not run the whole suite.**
4. **Read the other CI steps that come after *Test*** (fmt, clippy, doc, ENF-2, deny, audit, package-keys, the Japanese sheet, the pages and rewrite looks, the browser gate) **against the new manifest line and the `test-support` feature**, and say which could fail because of them and why not. Reading only.

**One commit** for the exception with its tests, local; I push and read CI. Do not rewrite earlier commits. No edit of STATUS, SCHEDULE, ledgers, RFCs, the threat model or the security review.

**Final reply: the review-request path only.**
