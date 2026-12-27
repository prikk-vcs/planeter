# 0.15.0, package D: the binary, the four messages, the documents (and three small fixes to C) — Implementation Handoff (v1)

| | |
|---|---|
| Document | **Package D of 0.15.0.** Contract: RFC 016 Amendment 2 §3, §6, §7 (accepted, D-243). Read C's review `.git-exclude/reviewed/migrations-review-v1.md` first; C is pushed (`9d961b5`). |
| Status | Written 2026-12-27 (SCHEDULE D-244). **No tag or publication is authorized for 0.15.0** (asked at its candidate). |
| Audience | Dev team. **One review-request package at the end.** You do not edit STATUS, SCHEDULE, the ledgers, the RFCs, the threat model, the scope, or the corpus. |

## 0. Three fixes to C first (the review's required changes)
1. **The room formula (M-5) is derived from what the migration will write, not from the size of the file.** C asks `db + log + 2 MiB`. For the commonest upgrade (a 0.14.0 file, where the baseline writes about 20 KB) that is a **new refusal condition that 0.14.0 did not have**: a 5 GB file on a disk with 4 GB free would be told to free 5 GB for a write of 20 KB. Replace it with: **`2 MiB + 3 pages (page_size × 3) per row the baseline can write`, never more than `db + log`**, where the rows are counted by the predicates the data steps use, all read **before the first write**: accounts without a `handle_key` (all rows when the column is absent), tokens without an `id` or a `name` (all rows when the column is absent), accounts in a group sharing one `handle_key` whose flag is not yet right (the grouping query), and **0 when the table is absent**. An over-count is allowed, an under-count is not. **The corpus bound test (`the_room_asked_for_covers…`) stays** and gains: **a 0.14.0 file with 100,000 accounts (built by SQL in the test; one run, capped) asks for about 2 MiB, not for the file's size**, and **a file of 100,000 keyless accounts asks for more and still covers what the migration wrote**. The server's rewrite need (the larger of the two) is unchanged.
2. **`SqliteDb::migrated()` is `pub`** (a published crate's surface) for one test: make it `pub(crate)`, or `test-support` only. Check the other items C added to the crate's public surface the same way (`cargo doc` or `rg "pub fn|pub struct|pub enum"` on the diff) and **list in the report what is public and why**.
3. **Do not run `planeter-web`'s whole suite** (C's report: it reached 94.9 °C); CI is the whole-suite run. Named test files only.

## 1. The four messages (the catalog, English and Japanese)
Keys follow the neighbours (`provider.line.*`): **`provider.line.schema_migrated`**, **`.schema_too_new`**, **`.schema_no_room`**, **`.schema_busy`**. English words are fixed by the Amendment (§6), **with the verified change**:
| key | English (placeholders) |
|---|---|
| `schema_migrated` | *The database was brought up to date, to schema version {to}, in {seconds} s.* |
| `schema_too_new` | *This database was made by planeter {program} (schema version {found}); this planeter knows schema version {known}. Use planeter {program} or a later one, or restore a backup taken before. Nothing was changed.* |
| `schema_no_room` | *Bringing the database up to date needs {needed} of free room in {place}; {found} is free. Free some room and try again. Nothing was changed.* |
| `schema_busy` | *Another program is bringing this database up to date. Try again in a moment. Nothing was changed.* |
- **Japanese: you draft, I read** (the twelfth reading); follow the register of `provider.line.rewrite_begin` and `rewrite_end` (です・ます, the same words for "database", "file", "free room", "server"); **the same placeholders in both languages** (the catalog test checks it). Put your Japanese and the reasoning of any choice that was not obvious in the report.
- `{needed}`/`{found}` are made as `provider_env::room` makes them (whole MiB/GiB). `{place}` is a path.
- **No fifth message.** `Damaged` and `MigrationFailed` use **the existing generic line** (`planeter: cannot open database {path}: …`) with the engine's `Display` as it is: it says nothing from the record (C's test holds that) and nothing of the engine's words. **Read those two `Display` texts**; if either does not tell a person what it is (a database whose schema record is damaged / a migration that failed and changed nothing), **give it the clearer English**; do not add a catalog key.
- `schema_no_room` is **not** the rewrite's `ProviderLineRewriteNoRoom` (that one speaks of rewriting): keep both; `NoRoomToRewrite` keeps its sentence.

## 2. Where they are said
- `main.rs::open_failed`: `TooNew` → `schema_too_new`, `NoRoom` → `schema_no_room`, `Busy` → `schema_busy` (exit 1, one line, `planeter:` prefix like its neighbours); `Damaged`/`MigrationFailed`/`Database` → the generic line. **`applied_by` is validated by the engine already**: print it as it is.
- **The server**: `Stores.migrated` → `schema_migrated`, printed **before** the accounts lines, once, only when `Some`. **Every operator command** (`key add`, `account …`, `token …`) prints the same sentence **once, on its error stream, before its own output**, only when its open migrated (the stores they open now migrate); a command that refuses a **missing** database still does, and never makes one (untouched).
- A fresh file: **nothing**. A current file: **nothing**.

## 3. Tests (named files; the binary's own)
- Catalog: both languages have the four keys, **the same placeholders**, no key is unused (the catalog's existing tests; add the keys to whatever list they read).
- **The binary, end to end** (extend `operator_account.rs`/`operator_token.rs`/`operator_key_add.rs` style, no new harness): an old file (a corpus dump loaded into a data directory, `0.9.0` and `0.14.0`) → `account list` prints the migrated sentence once on stderr and its list on stdout, a second run prints nothing; a file at version 2 (a row added by SQL) → exit 1 with `schema_too_new` naming `applied_by`, **no byte written**; a held `BEGIN IMMEDIATE` → `schema_busy`; faked room is C's (do not repeat). **The server's start on `0.14.0`'s dump prints the migrated sentence, and its second start prints no migrated line and writes 0 bytes to the file and the log** (the number IS-139 is about; measure as package A did).
- **Japanese**: with the Japanese catalog selected the four sentences come out (one test per key reading the catalog, as the neighbours do).

## 4. IS-125 e, and the documents
- **IS-125 e:** `schema_migration::no_code_deletes_or_rewrites_an_event` scans by a count (`>= 5`, loosened from 8): make it **scan the named files that hold the SQL** (the list of files in the test), and say which. C moved the SQL into `baseline.rs`: check the scan still covers every file that can hold an `events` write.
- **`docs/accounts.md`**: the table of start-up lines gets the four rows (English; "when it is said"), in the form of its neighbours (including the Japanese words if the table has a column for them).
- **`docs/RELEASING.md` "Deploying"**: how to see the schema version of a file (`sqlite3 <file> "SELECT version, name, applied_by FROM schema_migrations ORDER BY version"`; the table is absent on a file from before 0.15.0, which is version 0), that **an older program than the file is refused**, that **0.14.0 still opens a 0.15.0 file** (the going-back run proves it at the candidate: **do not claim it as run**), and that **a start with a pending migration and a short disk is refused before anything is changed**. Keep it to what is true today; **no backup advice** (Amendment 2 §7, D-243).
- **No CHANGELOG, README, ROADMAP, version or date edit** (the candidate's).

## 5. Heat (D-189), and what you do not do
`tools/quiet.sh`, then every heavy command through `tools/run-capped.sh`, one at a time, **named files** (`-p planeter-store-sqlite --test corpus --test migrations`; `-p planeter --test operator_account` and the like; `-p planeter-web` only the catalog tests by name). **Stop at 95 °C**, not after it; report the peak. No whole-workspace test run. No new dependency, setting, route, command or key beyond the four. No change to the migration contract; if something in it seems wrong, **stop and say which**.

## 6. Stop conditions (stop, say which, do not redesign)
- the new room formula under-counts for a corpus file or the 100,000-row file (a migration writes more than it asked);
- a message whose placeholders cannot be the same in both languages;
- an operator command that **writes to a current file** when it opens it, or prints the migrated sentence twice;
- anything that seems to need a change to the contract (M-1 to M-9), the engine's open sequence, or a crate not named here.

## 7. The report
The three fixes (what changed, the formula, the numbers of the two new file cases, the list of what is public); the four messages in English and Japanese with the reasoning; where each is printed; the end-to-end results (the server's second start: file and log bytes); the IS-125 e change; the documents' diffs by name; heat peak; what you could not do. **I read the Japanese and the documents before anything else.**

**Final reply: the review-request path only.**
