# 0.15.0, package C: the migration machinery and the baseline — Implementation Handoff (v1)

| | |
|---|---|
| Document | **Package C of 0.15.0.** Contract: **RFC 016 Amendment 2 (accepted 2026-12-27, D-243): read all of it, with its verification table**. Scope: `scope-0-15-0-v1.md`. Corpus and goldens: `crates/planeter-store-sqlite/tests/fixtures/corpus/` and `tools/schema-corpus/` (packages A, A2; read `RELEASES.md`, `GOLDENS.txt`, the two reviews in `.git-exclude/reviewed/schema-corpus-*-review-v1.md`). |
| Status | Written 2026-12-27 (SCHEDULE D-243). **No tag or publication is authorized for 0.15.0** (asked at its candidate). |
| Audience | Dev team. **One review-request package at the end.** You do not edit STATUS, SCHEDULE, the ledgers, the RFCs, the threat model or the scope. |
| Split | **C = the engine** (`planeter-store-sqlite`): the record, the runner, the baseline, the one open, the typed outcomes, the tests on the corpus. **D (next handoff) = the binary**: the four catalog messages with their Japanese, the operator commands' printing, the documents, IS-125 e. **In C the binary only compiles**: map each typed outcome to the nearest existing text, and say where D must replace it. **No catalog key is added in C.** |

## 1. What to build (engine)
1. **`schema_migrations`** exactly as Amendment 2 §1 (columns, the version = greatest `version` or 0; **no `PRAGMA user_version`**). Reading it **validates** the record (M-1): shape, no gap, names the program knows, **values of the form the amendment says** (`applied_by`: letters, digits, `.` `-` `+`, ≤ 40; `name`: the same plus `_`; times positive integers) → a typed `Damaged`, **never repaired, never printed raw**.
2. **The runner** (a module of its own, small): a **registry** of migrations in one list (`version`, `name`, `additive: bool`, the work, `needed(…)` room). **Open sequence:** read the version **without the write lock**; if it equals the program's, **stop: nothing written, nothing printed** (M-7); if above → `TooNew { found, known, applied_by }` **before any write** (M-3); if below → check room (M-5) **before the first write** → for each pending migration, **one `BEGIN IMMEDIATE` transaction that re-reads the version inside it, does the work, and writes its own row** (M-2; M-4: each migration's statements safe to run again). A waiter that cannot get the lock within the connection's busy timeout → `Busy` (never the raw error). **A migration declared exclusive is refused** by the runner (M-9: its only reader; one test).
3. **Migration 1, the baseline** (Amendment 2 §2). **Move** today's statements, do not rewrite them: `SqliteDb::init`'s first schema and the eleven `Step`s, **once, in the server's order** (`Stores::fill_records`/`fill_accounts` as they run today; the change records twice and the account step four times become once), `auth.rs` `prepare_in_one_transaction` included. **The one statement that changes** is the collision recompute (§2.2): **one `GROUP BY handle_key HAVING COUNT(*) > 1` pass that writes only rows whose flag differs**, before the unique index is made (also the order that makes every corpus file pass; **the hand-made refusal case**, a file with keyless rows beside the index, must be **refused whole** with the file unchanged: a test). `pending_rewrite` stays a table of its own and the server's `VACUUM` rewrite with its room check stays **after** the migration, server-only, **unchanged** (the rewrite look is the evidence; do not edit it). The line "Rewriting…" on an empty old `sessions` is kept.
4. **One open.** `SqliteDb::open` / `open_in_memory` run the runner; **the stores no longer apply schema** (`Step`s, `apply_schema` repeats, `ensure_column` calls, the `recent_events` schema call of IS-125 f go from the stores; `Part` names only which stores to build). **A missing file is not made by the operator commands that refuse a missing database today** (`account`, `token`): keep that refusal as it is. **A fresh file** runs migration 1 on an empty database and says nothing.
5. **Typed outcomes for D:** `Migrated { to, seconds }` (only when the file had tables; none for a fresh file; none when nothing was pending), `TooNew { found, known, applied_by }`, `NoRoom { needed, free, place }`, `Busy`, `Damaged`. Pick the smallest shape that lets the server and the operator commands both report; **say in the report what you chose**.
6. **Room (M-5):** `needed` is the migration's own function of the file (what it will write), checked **before the first write** with a free-space function that **a test can fake**; the formula goes in the report **for my review** (state the bound and why). A filesystem that cannot be asked is taken to have room, as today.
7. **Frozen (M-6):** a test pins the **SHA-256 of each released migration's SQL text** (`sha2` is already a dev-dependency); a comment says the Rust data steps are held by the corpus, not by the hash.

## 2. Tests (in the crate; `cargo test -p planeter-store-sqlite` named files only, never the whole workspace: CI is the whole suite)
- **The corpus, in Rust.** For each of the **eighteen dumps and two variants**: load the dump into a file, open with the new code, and assert: **the fingerprint equals `fresh-0.14.0`'s** (the Rust fingerprint **reproduces `tools/schema-corpus/fingerprint.py` byte for byte against `fingerprints/schema-*.json`**: implement the fingerprint as a **test helper** in `tests/` using `rusqlite` only; the goldens are the proof; if the form cannot be reproduced, stop and say where); the rows equal the dump's but for the steps' work; **a second open changes nothing (fingerprint, rows, file bytes) and writes 0 bytes to the log** (compare `-wal` before and after); **the same after an operator-style partial open** (`Part::AccountOps` only): one open of any kind lands on fresh.
- **Adopted = fresh**: `open` on an empty path and on each dump give equal fingerprints (a fresh file and an adopted one are made by the same path).
- **M-3**: a file at version 2 (a row added by SQL) → `TooNew` naming `applied_by`, **no byte written**; a row naming an unknown migration, a gap, a wrong shape, a hostile `applied_by` (control characters, 10,000 characters) → `Damaged`, nothing printed raw, nothing written.
- **M-4**: a failure injected (the engine's failpoint hook as the rewrite uses) inside migration 1 leaves the file as it was; the next open completes; the result equals a clean run's fingerprint.
- **M-2**: two threads opening one old file: both succeed or the loser gets `Busy`; the file equals a single migration's; **no raw `database is locked` reaches a caller**.
- **M-5**: boundary on both sides with the faked free space; refusal writes nothing.
- **M-7**: an open of the 0.14.0 dump after it is current writes **0 bytes to the file and the log** (the measure of package A); **the server-order open of every dump writes nothing on its second open**.
- **M-9**: the gate refuses an exclusive migration (a test-only registry).
- **The refusal case**: the keyless-rows-with-index file is refused whole, file unchanged.
- **The old tests keep passing** (`schema_migration.rs`, `first_start_rewrite.rs`, `open_parts.rs`, the conformance suite): where one asserted a step ran **per store**, change it to assert the open did it **once**, and **say which and why** in the report.

## 3. Heat (D-189) and how to run
`tools/quiet.sh` then every heavy command through `tools/run-capped.sh`, **one at a time, named test files and `-p planeter-store-sqlite`**; private target dir for anything that mutates; **no whole-workspace test run** (CI is it); **stop at 95 °C**. Report the peak.

## 4. What you do not do
No crate other than `planeter-store-sqlite`, except **the minimum in `planeter`** (and, if the compiler asks, `planeter-store`) to keep the workspace building; **no new catalog key, message, setting, route, command or dependency**; do not change the rewrite look, the equality look, the upgrade look or the corpus tools; do not touch `crates/planeter-store-sqlite/tests/fixtures/corpus/` (read-only; a wrong golden is a finding to report, not an edit); do not store or compute anything for IS-131 (0.16.0).

## 5. Stop conditions (stop, say which, do not redesign)
- a corpus file that does not land on fresh's fingerprint, or whose rows change in a way a step does not explain;
- the Rust fingerprint cannot reproduce a golden;
- an open of a current file that writes anything, which you cannot remove without changing a step's meaning;
- a test of the old suite that fails for a reason other than "per store" → "once";
- anything that seems to need a change in a crate beyond §4, a message, or a dependency.

## 6. The report
What you built (files, the shape of the typed outcomes, the room formula and its reason); the table "corpus file → fingerprint equal / rows / second open bytes / partial open" for all twenty; the old tests you changed and why; M-1 to M-9 each with the test that holds it; **what D must do**; heat peak; what you could not do. **I read it before D is written.**

**Final reply: the review-request path only.**
