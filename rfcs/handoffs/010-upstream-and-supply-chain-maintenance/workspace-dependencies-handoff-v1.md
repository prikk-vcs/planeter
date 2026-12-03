# Dependencies are declared once, in the workspace (IS-89) — Implementation Handoff (v1)

| | |
|---|---|
| Document | `[workspace.dependencies]` is empty: `rusqlite` is declared in two crates, `serde` in six, `serde_json` in seven, and the internal crates repeat `version = "0.11.0"` in 28 places. The owner wants them declared once at the root and inherited (2026-12-04). **A change of how things are written, not of what is built.** |
| Status | Written 2026-12-04. **Start after the sandbox follow-ups and the sui-id run (D-170), and finish before the 0.12.0 candidate.** |
| Basis | SCHEDULE D-168; `docs/dependency-policy.md`; `planeter-pin-check`; `docs/RELEASING.md` (the version bump). |
| Audience | Dev team. **Heat: no build is needed to show most of it; one commit tier through the runner; CI is the whole-suite run.** |

## 1. The rule
- **Every** dependency of any member (normal, dev, build, target-specific), external and internal, is declared in the root's `[workspace.dependencies]`; a member says `workspace = true`.
- The root holds the **source and version** (and `path` for an internal crate) and `default-features`. A member holds the **features it needs**. **One exception:** a feature that is a project decision and not a crate's need (`rusqlite`'s bundled SQLite; the `aws_lc_rs` backend, D-50) stays at the root, with the comment that records the decision moved there with it.
- Where any user disables default features, the root says `default-features = false`.

## 2. A check, so that it stays so
`planeter-pin-check` refuses a member manifest whose dependency entry has its own `version`, `path` or `git`, naming file and line; tests for each kind of table (target-specific included); the mutation (the check removed) fails a test.

## 3. Show that nothing changed
- **`Cargo.lock` is byte-identical.**
- **`cargo metadata --no-deps --format-version 1`: each package's dependency list** (name, requirement, kind, target, features, default features, optional, path) **is the same before and after.** Save both and the empty difference.
- Each publishable crate still packages (`cargo package --no-verify --list`, and the manifest Cargo writes for it carries concrete versions).
- If anything differs, say what and why before changing anything to make it match.

## 4. The documents
`docs/RELEASING.md`: the version is changed in the root only (say which two places: `workspace.package` and the internal entries). `docs/dependency-policy.md`: where a dependency is declared.

## Non-change scope
No version, feature, pin or floor changes; no dependency added or removed; no code; no edit of STATUS, SCHEDULE, ledgers, RFCs; no tag, no publish.

## Required evidence
Commits (hash → what); the before/after metadata and their difference; the lock's checksum before and after; the packaging check; the new check's tests and mutation; the commit tier's exit; CI green on the last commit, all jobs; deviations. Final reply: the review-request path only.
