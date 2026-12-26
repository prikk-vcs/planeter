# 0.15.0, package A: the corpus of real databases and the inventory — Implementation Handoff (v1)

| | |
|---|---|
| Document | **Package A of 0.15.0** (scope: `scope-0-15-0-v1.md`, accepted by the owner 2026-12-26, SCHEDULE D-239, D-240; RFC 016 D-5). **Measure first. No change of the program: tools and fixtures only.** |
| Status | Written 2026-12-26 (SCHEDULE D-240). No tag or publication is authorized for 0.15.0 (asked at its candidate). |
| Basis | `scope-0-15-0-v1.md` (read all of it, especially *What the code is today*, M-1 to M-9 and the *Verification* table); `tools/upgrade-look/` (the seeding and the fetching you reuse); `tools/rewrite-look/`; `crates/planeter-store-sqlite/src/{sqlite.rs,stores.rs,auth.rs}` (the steps; **read, do not change**); `docs/RELEASING.md` "Deploying". |
| Audience | Dev team. **One review-request package at the end.** You do not edit STATUS, SCHEDULE, the ledgers, the RFCs, the threat model or the scope. |

**Why this comes first.** The release gives the file a version and one safe open. Whether that is *safe* is shown on databases that **real releases made**, not on ones a test wrote by hand. What the corpus finds may change the design (that is its purpose), so nothing in the program moves until I have read your report.

## 1. The corpus
1. **Which releases.** Every published planeter release that has a database file and a **binary you can fetch** (`gh release list`; the tags 0.1.0 … 0.14.0). **First write a table** (`corpus/RELEASES.md`): per release, the **prikk it needs** (`MIN_PRIKK_VERSION` at its tag: `git show <tag>:crates/planeter-prikk/src/cli.rs`), whether **its planeter asset** and **that prikk's asset** exist and match their published checksums (`tools/upgrade-look/fetch.py` checks each against its `.sha256`; **this is not a pin**), and whether it creates a database at all. A release you **cannot make** (no asset, no matching prikk) is a row that says why; **do not compile an old tag** (the heat rule) and do not invent a database for it. Tell me; I decide.
2. **Seeding.** For each release you can run, **with the upgrade look's own seeding** (two accounts with passwords, a token, a signed-in session, two repositories, one with history and one with an open proposal, **whatever that release can do**: an old release has less), run the release's **own binary** on a fresh data directory with its prikk first on `PATH`, stop it cleanly, and **dump the database as text** (`sqlite3` `.dump`, or Python's `iterdump`; **schema and rows**, with the **provenance in a header comment**: release, date, the planeter asset's SHA-256, the prikk version, how it was seeded). **Passwords and tokens are throw-away.** **Never a binary database file in git.**
3. **Where.** `crates/planeter-store-sqlite/tests/fixtures/corpus/<release>.sql` (one text file each), and `tools/schema-corpus/` for the scripts (stdlib Python, run with `-I`, **`--self-test` as the other tools have**, no dependency). Keep each dump small (a seeded installation, not a load).
4. **The 0.14.0 file also gets a second dump: a fresh database made by the 0.14.0 binary and never used** (`fresh-0.14.0.sql`): it is the reference the others are held to.

## 2. The fingerprint (the form is fixed here, because package C will implement the same one in Rust and be held to your goldens)
A **canonical JSON** (keys sorted, two-space indent, a final newline) of what a database *is*, **order ignored**, built only from SQLite's own answers:
- **tables** (everything in `sqlite_master` of type `table` whose name does not start with `sqlite_`), each by name, with
  - **columns**, sorted by name: `{name, type (upper case), notnull, default (the text SQLite gives, or null), pk (its place in the primary key, 0 for none), hidden}` from `PRAGMA table_xinfo`;
  - **foreign keys**, sorted: `{from, table, to, on_update, on_delete}` from `PRAGMA foreign_key_list`;
  - **checks**: every `CHECK ( … )` expression found in the table's SQL by a balanced-parenthesis scan, **whitespace collapsed to single spaces, case kept, sorted** (SQLite's pragmas do not give them, and `ALTER … ADD COLUMN … CHECK` writes them into the text);
- **indexes** (by name, including those SQLite makes for `UNIQUE` and `PRIMARY KEY`, whose generated names are **replaced by `autoindex(<table>:<columns>)`**): `{table, unique, columns (in order, each with its collation and desc), where (the `WHERE` text of a partial index, whitespace collapsed, or null)}`;
- **triggers**, by name: `{table, sql (whitespace collapsed)}`;
- **not in it**: row counts, the free-page count, `user_version`, `sqlite_sequence`, the order of columns, the text of `sqlite_master.sql` itself.

The tool is `tools/schema-corpus/fingerprint.py` (a database file or a dump in, the JSON out; a **`--diff A B`** that prints the paths where two fingerprints differ). **Its self-test builds two databases that differ only in the order of columns (equal) and in each of: a column's type, a default, a `NOT NULL`, a `CHECK`, an index's uniqueness, a partial index's `WHERE`, a trigger's text, a foreign key (each different).**

## 3. The inventory (what to measure; one run at a time, capped)
For each dump, **load it into a throw-away file and let the released 0.14.0 binary open it** (the real server, started on a copy of a data directory made around that file with the matching 0.70.0 prikk first on `PATH`; or the smallest real path that opens the database as the server does: say which), then stop it and take the fingerprint. Report in one table:
1. **Does 0.14.0 open it, and with what start-up lines?** (the lines, verbatim; exit status). A release whose database 0.14.0 cannot open is **the finding of this package**.
2. **After the open, is the fingerprint equal to `fresh-0.14.0`'s?** If not, **the paths that differ** (`--diff`), per release. (Expected: some old releases lack columns that `ensure_column` adds; show that they come out equal.)
3. **Are the rows unchanged**, table by table, apart from what the steps are meant to add (the keys of handles and tokens, the dropped `sessions`)? (Reuse the upgrade look's row comparison.)
4. **A second open: does it change anything** (fingerprint, rows, the file's size)? And **a third, with a different command** (an operator command, below).
5. **Which of today's steps are *work* (done once) and which are *state* (recomputed at every start and read by someone)?** Read `auth.rs` `prepare_in_one_transaction` and the other steps and list each statement with its kind. **For each *state* step, say where its result is read** (the start-up line, `operator account list --check`, a test). The scope says the baseline must keep reporting a state; **I need the list.**
6. **Operator commands.** For each `planeter operator …` command (`operator.rs`, `operator_account.rs`, `operator_token.rs`): **which stores it opens (`Part`s), and whether it writes to a complete, current file when it opens it** (`strace` is not needed: compare the file's bytes and `-wal` before and after on a current database). **On a file from the oldest release in the corpus, what it does** (creates which tables). One table.
7. **The rewrite.** For the releases whose database holds the old `sessions` table (0.11.0 or earlier): confirm that the dump route and the real route (`tools/rewrite-look`) agree on the *rows*, and say that **the dump does not carry the pages** (what `VACUUM` removes): the rewrite look stays the evidence for that. Do not change the rewrite look.
8. **How long and how big**: the corpus is small; also report, once, **the time the 0.14.0 server takes to start on a 100,000-account file** (a synthetic file you build with SQL, **capped, one run**, deleted after) with the lines it prints, so that the baseline's "data steps once" can be compared later.

## 4. Order, the heat rule, and what you do not do
- **Order:** the releases table (§1.1) → **stop and tell me if a release is missing a binary or a prikk** only if more than three are; otherwise go on → the fingerprint tool and its self-test → the dumps → the inventory → the report.
- **Heat (D-189):** released binaries only; **no old tag is compiled**; **every run through `tools/run-capped.sh` after `quiet.sh`, one at a time** (the seeding of one release is a few seconds of one core; nothing needs a whole-suite run); the large-file run capped and once. Report the heat as the rule asks. **Stop at 95 °C**, not after it.
- **You do not:** change a line of `crates/*/src`; add a dependency; add a message; change the equality look or the upgrade look (reuse them; if one needs a change for a corpus run, **stop and say which**).
- **Cleaning up:** the scratch directory (throw-away keys and data) deleted, by name, after; no `prune`.

## 5. What the report must say
The releases table; the fingerprint's form as built (and anything in §2 that SQLite made impossible); **the inventory table (§3.1 to 3.8)**; **the list of state steps (§3.5) and the operator-command table (§3.6)**; what you would add to the design; **what you could not do**; the dumps' sizes. **I read it before anything else is built.**

## Stop conditions (stop, say which, do not redesign)
- a release's database that 0.14.0 **cannot open**, or opens and **changes in a way that is not a step's work**;
- an opened old file whose fingerprint **differs from the fresh one's in more than order**;
- a step that writes at every start something other than the state in §3.5;
- an operator command that **writes to a current file** when it opens it;
- the fingerprint cannot be made from SQLite's answers alone for something the scope depends on;
- anything that seems to need a change in a crate.

**Final reply: the review-request path only.**
