# RFC 016 stage 1, handoff 1 (0.13.0 step C): the equality look, the layering test, and the move — Implementation Handoff (v1)

| | |
|---|---|
| Document | **Step C of 0.13.0** (`scope-0-13-0-v1.md`): a tool that shows "nothing a person can see has changed", a test that says where SQLite may be named, and then **the move** of all SQLite code into a new crate, `planeter-store-sqlite`, and of the account records and interfaces into `planeter-store`. **No logic changes in this handoff.** |
| Status | Written 2026-12-13, after the owner accepted RFC 016 Amendment 1 (SCHEDULE D-208). Tag and publication are not part of it; **nothing is released from this handoff**. |
| Basis | `rfcs/accepted/016-storage.md` (D-2, and Amendment 1 §4, §6, §9); the audit `audit-v1.md` §1, §5; STATUS IS-118 to IS-120 are **not** in this handoff. |
| Audience | Dev team. **One review-request package at the end, then stop.** Handoff 2 (step D: whole operations, the suite, the door, the retirement) is written after my read. Stop earlier only for a stop condition in §3, saying which. |

**The rules of this package.** **The diff is a move.** No change of any SQL statement, of any answer, of the order of the schema steps, of the database file (no table, column, index, trigger, marker or pragma added or removed), of any page, API, message or setting. No new dependency (`rusqlite` is already one). No whole operation, no new contract, no retirement of an in-memory store, no door for blocking work: **those are handoff 2**, and doing them here would hide a change inside a move. **Where the move shows something wrong, record it in the package; do not fix it.**

## T1. `tools/equality-look/`, proven on the released 0.12.2 before anything is moved

**Purpose.** A tool that answers "does this build answer exactly as 0.12.2 did?" by comparing bytes. Built first, shown to work, and only then relied on.

**What it does.**
1. **Seed one installation with the released 0.12.2** (fetched and checked as `tools/upgrade-look/fetch.py` does; with its prikk 0.63.0): reuse `upgrade-look`'s seeding where it fits (accounts, a token, a session, two repositories, a proposal). **It must add what `upgrade-look` does not have:** a second proposal with a comment (one hidden, one not), a review decision and its history (a changed decision), a revision pushed to a proposal, a closed proposal, a repository grant, a delivery confirmed, key events, and a repository renamed.
2. **Copy** the seeded data directory twice (A, B); start the **old** binary on A and the **new** binary on B, each with its own prikk and port.
3. **Replay one fixed script of requests against both**, in the same order: the pages and the `/api` reads of every thing seeded (as a signed-in person and by token; and as nobody, for the refusals), **and a fixed list of writes** (create a repository, push a proposal, comment, hide it, decide, close, grant, make and revoke a token, change a password, sign out the other sign-ins, rename). **Also the operator commands that read** (`account list`, `account show`, `token list`) run against each copy, and one that writes (`account set-password`).
4. **Compare:** each status and body, byte for byte. **Then the database of each copy:** every table's rows, and `sqlite_master`.
5. **Print the differences** and exit 1 if there is one; print equal and exit 0 otherwise.

**The volatile part is named, never guessed.** The tool has **one table** of what it normalizes, each with the reason (a clock field, a random id, a CSRF token, a session handle, a cookie value, a port), printed in every run. A field not in the table that differs **is a difference.** A normalization is a rule by name and place (a JSON key, a header, a column), not a pattern over bodies.

**Required evidence (each shown, with its output):**
1. **0.12.2 against 0.12.2, twice: equal.** (This is what proves the normalization table is enough and that the seed and the script are deterministic.)
2. **0.12.2 against 0.12.2 with one planted change** (the tool's own `--plant` flag, which alters one word in one body of the new side's replies): **it reports that difference and no other.** Also one planted change in a table row.
3. A self-test of its own parsing, as `upgrade-look` has (`--self-test`).

Standard-library Python as the other looks. Passwords, tokens and cookies are never printed. Scratch under `.git-exclude/tmp` or the session's scratch directory, deleted when done; nothing added to any trust store; capped (`tools/capped.sh`).

## T2. The layering test, red first

Add to `tools/boundary-check/` (in `tests/layering.rs` or beside it), **committed first, with the code as it is, so that it fails and names the files:**
1. **`rusqlite` is named only by `crates/planeter-store-sqlite`.** A **textual** rule, as IS-105's lesson says (fail, do not guess): the word `rusqlite` in any `*.rs` or `Cargo.toml` of any other crate fails, naming the file and line. `Cargo.lock`, the workspace's `[workspace.dependencies]` entry and `deny.toml` are the only other places it may stand.
2. **The engine depends on `planeter-store` and on no other workspace crate**; **no crate except `planeter` lists the engine under `[dependencies]`** (a crate's tests may list it under `[dev-dependencies]`). `planeter-store-sqlite` joins the lower crates in the existing rule that none of them depends on an upper crate.
3. **`planeter-store` and `planeter-auth` do not list `rusqlite`** (a consequence of 1, said in its own assertion so that the failure reads clearly).

**Evidence:** the red run before T3 (the files named), and the green run after.

## T3. The move

**One commit per step; each step compiles.** Move with `git mv` where a file moves whole, so that history follows; the review reads `git diff -M --color-moved=zebra`.

**3.1 The crate.** `crates/planeter-store-sqlite`: a workspace member, published (the same manifest fields as the other crates; `version.workspace`; a description saying what it is), depending on `planeter-store` and `rusqlite`. **It is the twelfth published crate**, which changes the release chain: find **every place that lists the crates** (known: `docs/RELEASING.md`'s publish order, `tools/boundary-check/tests/layering.rs`, `tools/package-keys/check.sh`, `tools/tests/gates.sh`; `grep -rn planeter-registry` finds the rest) **and update each; say how the CI publish dry run learns its list.** The new crate publishes **after `planeter-store`, before `planeter-core`**. `Cargo.lock` gains the one package and moves nothing else.

**3.2 What moves out of `planeter-store`** into the engine: `SqliteDb` and every `Sqlite*` type, with their SQL, schema steps and pragmas, **as they are**: `sqlite.rs` (`SqliteDb`, `SqliteRepositoryStore`, `SqliteMembershipStore`) and the `Sqlite…` types of `lease.rs`, `revision.rs`, `change.rs`, `recovery.rs`, `review.rs`, `stage.rs`, `delivery.rs` and `key_events.rs`; **and the tests that use `rusqlite`** (`crates/planeter-store/tests/proposals.rs`, `change_store.rs`, `creation_store.rs`). What stays in `planeter-store`: the records, the traits, `StoreError`, the **in-memory implementations** (retired in handoff 2, not here) and everything that names no engine. `SqliteDb::lock` becomes `pub(crate)` of the engine: **the compiler then proves that nothing outside reaches into the connection.**

**3.3 What moves from `planeter-auth` into `planeter-store`:** the **records and interfaces** of accounts, sessions, tokens and account events: `AccountStore`, `SessionStore`, `CredentialStore`, `AccountEventStore`, their record types (`Account`, `Session`, `TokenRecord`, `AccountEvent`, `EventBy`, …), **the stored forms their fields use** (`PasswordHash`, `TokenHash`, the ids), and their **in-memory implementations** (they go with their traits and are retired in handoff 2). **What stays in `planeter-auth`:** what a password or a handle may be, hashing and the hasher traits, throttling, the proofs (`proof.rs`), `Authenticator`, `AccountService`'s rules, OIDC, SSH-key text. **No re-export shims:** callers' `use` lines change; a shim is a second path that must be removed later.

**3.4 `AccountService` stops holding a database.** It holds `SqliteDb` and runs SQL in `self.txn(|conn| …)` closures (twelve in `accounts.rs`), in `recent_events` (which builds the SQLite event store itself), and in six `.lock()` reads (`sole_administrator_of`, `repo_has_administrator`, `list_accounts`, `collisions`, `reserved_handles`, `show_account`). **Each becomes a method of a new trait in `planeter-store`** (call it `AccountOps`; one trait, or two if reads and writes read better), implemented in the engine **with the closure's body verbatim**: the same SQL, the same order, the same refusals. Its arguments are what the closure captured (the key, the hash, the name, the time, the event: **all computed by the service before, as now**); its return is what the closure returned, with each refusal a small enum that the service maps to the **same `AccountError` as today**. The helpers (`immediate`, `handle_taken`, `insert_event`, …) move with them. **The names of §2.5 of Amendment 1 are used where an operation matches one; the contracts of §2.5 are handoff 2's, not these.** The hashing and the checks stay in the service; the service reaches the engine through the trait. `planeter-auth`'s `sqlite.rs` (the SQLite account, session, credential and event stores, the account schema steps and the 0.12.x rewrite) moves to the engine **whole**, with `tests/schema_migration.rs`, `first_start_rewrite.rs`, `account_writes.rs`, `account_admin.rs`, `account_own_changes.rs`.

**3.5 The binary and the rest.** `planeter` (`main.rs`, `operator.rs`, `operator_account.rs`, `operator_token.rs`, `config.rs`) names the engine's types from the new crate, **with no other change** (the single opening function is handoff 2). Tests elsewhere that build `Sqlite*` stores (for example `transport/tests/support/delivery_world.rs`) take the engine as a `[dev-dependencies]` entry. **The schema steps run in the same order, the same number of times** (the account step still runs four times per start: that is for the schema-version release, not here).

**Stop conditions (stop, say which, do not redesign):**
- **a closure that cannot move whole**, because it calls a rule in the middle (a hash, a check that needs a row read inside the transaction);
- **a type the engine needs that lives in `planeter-core` or `planeter-auth`** (the engine may depend on `planeter-store` only);
- **two copies of one helper** that would sit side by side in the engine: **keep both** (a merge is a change of logic) and list the pair for handoff 2;
- **anything the move shows wrong:** list it, do not fix it.

## T4. The candidate of this step

**What the review will look at, and what the package must therefore carry:**
1. **The move map:** a table, old path and item → new path, for every file and every public item that moved; and **a list of every changed line that is not inside a moved block**, by kind (a `use`, a visibility, a manifest, a new trait declaration, a trait impl's signature) with the count of each. **A changed line of any other kind is a deviation and is listed with its reason.**
2. **The equality look: 0.12.2 against this build, equal** (the same script and the same table of normalizations as T1's proof), with its output.
3. **The way back:** a database used by this build (after the look's script) is opened by the **released 0.12.2**; `PRAGMA integrity_check` is `ok`; the pages and the API answer as before; **`sqlite_master` is identical before and after** (the object count and each object's name; compare `PRAGMA table_info`, not stored SQL).
4. **The layering test green**, with the red run of T2 kept.
5. **CI green on every job on the last commit**, including the publish dry run (the list of twelve), and the `cargo deny` and `cargo audit` results (nothing should differ).
6. `pages-look` is **not** needed (nothing a person sees can change, and the equality look says so); `tools/tests/gates.sh` as it is.

**Heat:** a run that compiles waits **one** window of at most 60 minutes, then CI compiles (D-189); a run that compiles nothing needs no window, niced, one core, time-boxed, stop at 95 °C. **No whole-suite run on this machine:** `cargo check` by crate as you go (capped), and CI for the whole. Own images and containers by name, never `prune`.

## Non-change scope

Handoff 2's work (whole operations, the suite, the door, the retirement, one opening function), the schema version, a second connection, IS-118 to IS-122, the CHANGELOG and the version (**no `0.13.0` heading and no version bump yet**: they belong to the candidate, step E), and no edit of STATUS, SCHEDULE, ledgers, RFCs, the threat model or the security review (mine). Nothing sent upstream. **No tag, no publication.**

## Required evidence (summary)

Commits by task; the T1 proofs (two equal runs, the planted differences); the T2 red and green runs; the move map and the list of lines outside moved blocks; the equality look and the way back on this build; CI run ids; the list of every place the crate lists were updated; the stop conditions you met and what you did; heat lines. **Final reply: the review-request path only.**
