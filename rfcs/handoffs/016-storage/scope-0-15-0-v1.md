# 0.15.0: the database knows its own version — scope, schedule and design order (v1)

> **Renumbered 2026-12-28 (SCHEDULE D-248):** the release this document calls 0.16.0 (IS-131, the one-way release) is now **0.17.0**; **0.16.0 is the prikk floor move to 0.71.0**, a small compatibility release before it. Nothing else here changes.


| | |
|---|---|
| Document | The careful scope of 0.15.0 (RFC 016 D-5, "the schema has a version"), what it leaves to the release after it, the order of the work, and what is designed before any handoff. **For the owner's decision, not a handoff.** It replaces the "0.15.0 = versioned migrations (IS-131)" line of SCHEDULE D-226. |
| Status | Written 2026-12-26 (SCHEDULE D-239), on the owner's word: *"Scope 0.15 carefully with my fundamental philosophy kept in mind."* **The owner answered the one question (the split) with "Authorized." and asked for each decision to be checked against the philosophy; that check is the *Verification* section below, and it corrected this document (D-240).** **No tag or publication is authorized for 0.15.0:** that is asked at its own candidate, as for every release; "Authorized." is read as the answer to the question asked, not as that. |
| Basis | RFC 016 (D-5, D-8, Amendment 1 R-4 and §8, Correction 1); STATUS IS-120 b and c, IS-125 e and f, IS-126 e, IS-129, IS-131; the scope of 0.13.0 (`scope-0-13-0-v1.md`, the same method); **the code as read on 2026-12-26** (below; reading only, nothing compiled or run). |

## The philosophy, as it decides here
*Finally clean, safe, secure, robust and sophisticated; an interface must not confuse; less is more; long-term stability; the development machine is not overheated by us.*

1. **The file is the one thing a server cannot get back.** A wrong answer is fixed by the next release; a wrong *migration* of an installation's data is fixed only by a backup, if there is one. So this work is designed before it is built, **every migration can be shown on real databases made by real releases, and the first one changes nothing a person can see.**
2. **One risk per release** (the rule of 0.13.0, which paid for itself). Two different risks sit under "versioned migrations":
   - **the machinery** (a place where the schema lives, an order, a record of what ran, a refusal of a newer file, one safe way to open): a risk to *start-up and to every old file the code must still adopt*;
   - **the first real changes of the file** (stored keys, a trigger, a sequence column: IS-131): a risk to *the data*, and a door that opens one way.

   **If the machinery adds only a record of itself to the file, the way back stays cheap: the previous release still opens the file.** If the two ship together, the way back is gone on the first day, for the machinery as well as for the changes. **This scope separates them (the question).**
3. **Shown, not said.** Adoption is proved on a **corpus of databases made by the real published releases**, not on databases a test wrote by hand; the equality look and the upgrade look (both exist) are repeated on the candidate.
4. **Less is more.** 0.15.0 adds **no setting, no page, no route, no `/api` field, no command, no dependency, and one table.** What a person sees on a page or in the API does not change. What an operator sees is **a few start-up sentences, each only when it is true** (the start that migrated; the refusals): **at most four messages, in the catalog, in English and Japanese** (the start-up lines of the rewrite and of the short disk are catalog messages too, `provider_env::rewrite_line`; the first version of this scope said "no Japanese" and was wrong: corrected, D-240). Each is decided in Amendment 2, and I read the Japanese (the twelfth reading).
5. **A refusal is better than a guess.** A file newer than the program is refused before any write, naming both numbers; a migration that cannot run (no room, another process) says so and changes nothing.

## What the code is today (read 2026-12-26)
- **No schema version.** The schema is applied by **the first schema of `SqliteDb::open` (repositories, grants, teams, roles) and eleven store steps**, each `CREATE TABLE IF NOT EXISTS …`, run **at every open, in the order the server always made them** (`Stores::fill_records`, `fill_accounts`: the change records twice, the account step four times; kept as they were in 0.13.0 on purpose: "the schema-version release replaces them, not this one", `stores.rs`). An operator command opens **only the stores it uses**, so it creates only their tables.
- **Four kinds of step hide under the one name**: (1) `CREATE … IF NOT EXISTS` (tables, indexes, **eight triggers**: comments, moderation log and decision history are append-only by trigger); (2) `ensure_column` (**two** in `repositories`, **ten** in `accounts` and `tokens`): check, then `ALTER`, **not in a transaction** (IS-120 b); (3) **data steps** on every start: keys for handles without one, a **recomputed** `handle_collides` for every account, ids and names for old tokens, two unique indexes built after the data is ready; (4) **one destructive step**: the old `sessions` table is dropped with the marker `pending_rewrite`, and the server alone then `VACUUM`s the file and truncates the log (IS-111; the room is checked first, and only for this).
- **Where the room is not checked** (IS-120 c): on a database from 0.9.0 or earlier the missing tables are created *before* the check, so "refused, nothing changed" is not exact there. **Where two openers race** (IS-120 b): a server and an operator command opening an old file at one moment can make one fail; a retry works.
- **A file made by a newer planeter is opened without a word** and written to: nothing checks.
- **Handles are compared two ways.** `accounts` has a stored `handle_key` (and a unique index on it); `org_roles.org`, `teams.org` and `repositories.owner` have **none**, and the cross-table check (`handle_taken`) compares them with SQL `lower()`, which is ASCII-only in SQLite and Unicode-aware in PostgreSQL (RFC 016 R-4). **This is IS-131; it changes the file; it is not this release.**
- **`account_events` has no append-only trigger** (the comments and the decision history do); **ties in listings are broken by `rowid`**, which PostgreSQL has not (IS-131). Also not this release.
- Measured by the 0.14.0 candidate: **a fresh database is 82 objects** (27 tables), **`user_version` is 0**, and 0.13.0 opens a database 0.14.0 has used.

## The decision

**0.15.0 gives the file a version and one safe way to open it, and changes nothing else in the file.**

1. **The record.** One new table, `schema_migrations(version INTEGER PRIMARY KEY, name TEXT NOT NULL, applied_at INTEGER NOT NULL, applied_by TEXT NOT NULL)` (the program's version that applied it). **The schema version is the highest `version`, and 0 when the table is absent.** One table for every engine (D-5: per engine, recorded in the database); `PRAGMA user_version` is **not** used (SQLite only; two records would one day disagree).
2. **Migration 1, the baseline, is "the schema of 0.14.0".** It is **today's first schema and eleven steps, once, in one fixed order, as one unit**: the same statements, the same data steps (kept as they are, including the keys, the token ids, the drop of the old `sessions` and its marker). It is what adopts **any database an earlier release made** (D-5), and what builds a fresh one: **one path, so a fresh file and an adopted file cannot differ.** The server's `VACUUM` rewrite stays where it is (after the migration, the server's alone, its room check first): its marker is a property of the data, not of the version.
3. **One open.** Every program that opens the database file (the server and each operator command) brings it to the version it knows, **or refuses**. The stores no longer apply schema; **`Part` keeps only what it must: which stores to build.** No request, route or command runs a migration on its own: the open does it (and `IS-125 f`, `recent_events` applying a schema on every call, goes).
4. **The contract (M-1 to M-8, written into RFC 016 as Amendment 2 and tested; the owner accepts it before the machinery is handed over):**
   - **M-1 the record**: as above; a table that cannot be read as that shape is refused, not repaired. **Every column has a reader**: `applied_by` is what the refusal of a newer file names ("made by planeter 0.16.0"), so the operator knows which release to use; `name` and `applied_at` are what the migrated line and an operator's one query show.
   - **M-2 one safe run**: pending migrations run **in order, each in its own transaction that takes the write lock first and records itself in the same transaction**; two programs opening an old file at once: one migrates, the other waits and finds it done (**closes IS-120 b**). **The one that cannot wait long enough is told in a sentence** ("another program is bringing this database up to date; try again"), **never `database is locked`** (IS-129's kind of answer).
   - **M-3 newer is refused**: a version above the program's, **before any write**, in words that name both numbers and say what to do (use that planeter, or restore a backup). Never "repaired", never opened read-only on a hope.
   - **M-4 interrupted is whole**: a kill or an error leaves the file as it was; the next open completes. (SQLite does this with its transactional DDL; **each migration is also written to be safe to run again**, because a later engine may not roll a schema change back: D-5, D-8.)
   - **M-5 room**: a migration that needs room says how much, and it is checked **before** the first write; a short disk is a refusal that changes nothing (**closes IS-120 c**). The `VACUUM` rewrite keeps its own check.
   - **M-6 frozen**: a released migration is **never edited**; a test holds each one's SQL text (a pinned hash), so a change is a new migration, and the test says so. **The hash does not hold the Rust data steps of the baseline**: those are held by the corpus (the fingerprint and the rows), which is why the corpus is part of the contract and not a convenience.
   - **M-7 quiet**: an open with nothing to do writes nothing and prints nothing; **the server says it when it migrated** (from, to, how long). The start-up's other lines are as they were, **including the lines that report a *state* the baseline used to recompute at every start** (the count of colliding accounts): the baseline keeps reporting a state, and runs a *work* step once (A lists which is which).
   - **M-8 nothing new to attack**: no input of a person reaches a migration; the table is in no page, API or log of a request.
   - **M-9 who may run what (Amendment 2 decides it, because 0.16.0 needs it)**: each migration **declares whether it is additive** (safe while an older program has the file open: a table, nothing an older program writes into) **or exclusive** (it changes what an older program writes: it may run only when nothing else has the file). 0.15.0 has one migration and it is additive; **the declaration exists from the first migration, so that 0.16.0 cannot forget the question.**
5. **What "the same" means is defined, not hoped for.** A **schema fingerprint** (for each table: its columns with type, `NOT NULL`, default and primary-key place, **order ignored** (`ALTER … ADD COLUMN` appends, a fresh `CREATE` does not); each index with its uniqueness, columns and `WHERE`; each trigger by name and normalized text; each foreign key) is the measure. **A database adopted from any release in the corpus has the fingerprint of a fresh one, its rows are unchanged, and a second open changes nothing.**
6. **The corpus** (the first handoff builds it): a database **made by each published release's own binary** (the upgrade look's seeding: accounts, a token, a sign-in, repositories, a proposal) from the oldest release that has a database file to 0.14.0 (at most sixteen), **kept as a text dump** with its provenance in the header (the release, the date, the checksum of the binary), **never as a binary file** (a reviewer can read it; no secret in it: throw-away data). **A dump holds the schema and the rows, not the pages**: what the old-sessions rewrite does to a real file (free pages, the log) stays the **rewrite look's** on a real file, as it is today. If a release's database cannot be opened by today's code, that is **found and written down, and the notes say "upgrade through X first"**: nothing is promised that is not shown.
7. **Documents:** `docs/RELEASING.md` "Deploying" gets the schema version (what the table is, how to read it with one `sqlite3` line, that a newer file is refused, that **going back is restoring a backup**, and **for 0.15.0 only, that 0.14.0 still opens the file**); the notes say the same plainly. **No Japanese**: the refusal and the migration line are operator text in English, as the room and rewrite lines are.

## What 0.15.0 is not
- **Not IS-131**: no stored handle key for the three tables, no cross-table uniqueness, no `account_events` trigger, no sequence column. **No column, trigger or index is added to any table.** (That is the next release.)
- **Not a second connection** (IS-129 waits for it), **not PostgreSQL**, not MariaDB; no `planeter-store-postgres`; no change to the conformance suite beyond what the migration tests need.
- **Not prikk**: the floor stays 0.70.0 (a later prikk is its own decision, ledger PK-116).
- **Not a promise of an unbounded past**: adoption is what the corpus shows.

## The way back, for the owner's reading
- **0.15.0 → 0.14.0 works**: the only difference in the file is the new table, which 0.14.0 ignores; it re-runs its own idempotent steps and does not touch the table. **Shown, not said**: the upgrade look's "going back" part on the candidate, and 0.14.0's `integrity_check`, `sqlite_master` delta and a sign-in.
- **From the release after this one, the way back is a backup**, and 0.15.0 is the program that **refuses** that file instead of misreading it. So the notes of 0.15.0 say: *take a backup of the data directory now; from the next release there is no other way back.*

## What is designed first, and by whom (order of work)
A. **The corpus and the inventory (dev team, measure first, no behaviour change, no crate code: tools and fixtures only, released binaries only, one run at a time under the cap).** Seed and keep the dumps; for each release, a table of what its database has and what today's code does with it (opens or not; the fingerprint after); **which of today's every-start steps are *work* (done once) and which are *state* (a count someone reads, at every start)**; **for each operator command, whether it wrote to the file before and what it opened**; build the **fingerprint tool** (the form is fixed in the handoff, so that C's Rust version can be held to it) and its self-test; **stop and report.** *Findings change the design, and may change this scope.*
B. **Amendment 2 of RFC 016 (mine, for the owner's acceptance)**: M-1 to M-8, the table, the baseline, what "one open" means for the operator commands, the exact words of the refusal and of the one line; written **from A's table, not before it**.
C. **The machinery (dev team)**: the migrations module and the table; the baseline from today's steps; the one open; refusal; quiet; tests: adoption of every corpus database (fingerprint equal to fresh, rows equal, second open no-op), frozen texts, **two processes opening one old file at once**, **a kill at each point of a migration** (the failpoint tool that the rewrite already uses), the newer refusal, no room.
D. **The integration (dev team)**: the server's start-up and the operator commands over the one open; the one line; **IS-125 e and f, IS-126 e** (the scan, `recent_events`, the unused `pub`); `docs/RELEASING.md`. *C and D may be one package if C stays small; I decide when I read C.*
E. **The candidate (dev team), documents and version only**, with: **the upgrade look from 0.14.0 and the way back** (0.14.0 opens the file), the corpus run on the release build, **the equality look 0.14.0 against the candidate (431 replies equal; the one database difference is the new table with its one row)**, the rewrite look still passing, the start time on a large file measured, `deny` and `audit`, and the usual gates. The tag is mine, under the owner's authorization for 0.15.0 (not given yet).

**While the dev team does A and C, I design 0.16.0** (IS-131: Amendment 3, **and who may run an exclusive migration while a running program has the file** (M-9): **one handle namespace** that all four tables write into, so that "unique across the four tables" is one index and works on every engine; the sequence for ties; the `account_events` trigger (and that `account_events.kind` carries a `CHECK` list, which SQLite cannot alter: a new kind of event is a table rebuild, so migrations must be able to say that); **what happens to collisions already in a file**, which today are counted and never renamed; and **whether the first start of 0.16.0 takes a copy of the database**, with the room rule and the file's mode). It is a document the owner accepts, as Amendment 1 was; no code waits on it.

## Risks, and what answers them
| Risk | Answer |
|---|---|
| The baseline differs from what today's steps do, and an adopted file differs from a fresh one | the fingerprint measure over the corpus; **the same path for fresh and adopted** |
| An old database that today's code opens by luck is not adoptable | found in A, before any design; written down; "upgrade through X first" |
| The unified open changes what an operator command does (it used to touch only its own tables) | listed in A; tests on every operator command; the equality look's start lines; any difference is named in the notes |
| A migration half done | M-2, M-4, M-5; killed at every point and shown |
| Two programs at once | M-2; a test with real processes |
| An edited old migration | M-6 |
| The version table is read as something it is not | M-1: refuse, never repair |
| The way back is lost for 0.14.0 | the only change is one table; shown by the going-back run |
| Start-up time on a large file | the baseline does its data steps once, not at every start (today they run every time); measured |

## Stop conditions of the work (the dev team stops and says)
- the corpus shows a release whose database today's code cannot open, or opens and changes, in a way A did not expect;
- an adopted file's fingerprint differs from a fresh one, and the difference is not one of order;
- the baseline needs a statement that is not in today's steps;
- an operator command's output or exit changes;
- the going-back run shows 0.14.0 failing on a 0.15.0 file;
- anything wants a column, a trigger or an index: **that is the next release**.

## The question for the owner
**Do you accept the split: 0.15.0 is the version and the safe open (with the way back kept), and the first real changes of the file (IS-131) are 0.16.0 (with a backup as the way back)?** My recommendation is **yes**, for the reason in philosophy 2: it keeps the cheap way back for the larger new machinery, and it gives 0.16.0 a proven door to walk through. The alternative is **one release with both**, which is one release fewer and a one-way door from the first day. Say "yes" or "one release", and I record it and hand the first package (A) to the dev team.


## Verification against the philosophy (2026-12-26, on the owner's request; each decision, and what it changed)

| Decision | Clean, safe, robust | Less is more | Not confusing / i18n / accessibility | Long-term stability and heat | Result |
|---|---|---|---|---|---|
| **The split** | one risk per release; the cheap way back kept for the machinery | two smaller releases, not one large | nothing for a person to learn twice | the 0.13.0 method; one more release's CI, no more local heat | **stands** |
| **`schema_migrations`, not `user_version`** | one record for every engine; no two records to disagree | one table | n/a | portable to PostgreSQL and MariaDB | **stands**; `applied_by` kept because the refusal reads it (M-1) |
| **Migration 1 = today's steps, once** | one path for fresh and adopted; a corpus proves it | removes eleven repeated steps | n/a | frozen text, `ALTER` race gone | **stands, with a correction:** some steps recompute a *state* at every start (colliding accounts); the baseline must keep reporting a state (M-7, A) |
| **One open for every program** | a file is never half-adopted by a command that touched only its own tables | removes the per-store schema code | an operator command behaves as it did on a current file (writes nothing) | the same on a stale file, plus the table | **stands**; A lists each command |
| **A newer file is refused** | before any write, naming both numbers and the program | no mode, no flag | **a sentence a person can act on** (which release to use) | the door for 0.16.0 | **stands** |
| **Contract M-1 to M-8** | transactions, the room first, frozen text | eight statements, tested, no framework | the loser of a race is told in a sentence | written for PostgreSQL to lift | **stands, with three corrections** (the waiting loser's sentence; the hash does not cover Rust steps; **M-9**: additive or exclusive) |
| **Corpus of real databases as text dumps** | proves adoption on what real releases made | a few text files, no binary | reviewable by a person | provenance in each header | **stands**; dumps do not hold pages (the rewrite look does) |
| **Messages** | n/a | **at most four, only when true** | **English and Japanese, in the catalog like the rewrite lines** | the Japanese is read by me | **corrected:** the first version said "no Japanese" and was wrong |
| **Order A to E; the dev team measures first** | findings may change the design | no code before the inventory | n/a | **released binaries only, one run at a time, capped; no old tag is compiled** | **stands** |
| **0.16.0 designed meanwhile** | the one-way door is designed, not improvised (the copy, collisions, who may migrate) | no code waits on it | one handle namespace is one rule to explain | PostgreSQL-ready | **stands** |
| **No tag or publication authorized** | each release has its own authorization | n/a | n/a | n/a | **stands**: asked at the candidate |
