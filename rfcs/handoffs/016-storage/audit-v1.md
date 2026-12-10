# RFC 016 stage 1: the audit (v1)

| | |
|---|---|
| Document | Step A of 0.13.0 (`scope-0-13-0-v1.md`): what the persistence does today, what is atomic and why, and what RFC 016 Amendment 1 must decide. **The basis of the design; not a handoff.** |
| Status | Written 2026-12-10 by the architect (D-199, D-200). |
| Method | **Reading only:** nothing was compiled, run or written in the working copy. Five inventories were made in parallel, each from the code: the store methods, the account persistence, the callers' sequences, the calls by thread, and the schema history from the release tags. **Every claim of a fault was verified by the architect in the code.** One claim was refuted: the grant's "raise, never lower" uses `Role`'s `Ord` (`membership.rs:53-56`), not text. Line numbers are as of `b8e46d5`. |

## 1. The shape today
- **One `rusqlite::Connection` behind one `Mutex`** (`planeter-store/src/sqlite.rs:24-28`). `lock()` is public (`:107`), and planeter-auth uses it.
- **Pragmas** at every open: WAL (persists in the file), `foreign_keys=ON` and `busy_timeout=5000` (both per connection, so a pool must set them on each connection).
- **14 traits, 108 methods.** Each has a SQLite implementation and an in-memory one.
- **Who names SQLite:**
  - **SQLite and `rusqlite` are named only in `planeter-store` and `planeter-auth`.**
  - The binary (`planeter/src/main.rs`, `operator.rs`, `operator_account.rs`, `operator_token.rs`, `config.rs:46`) builds the SQLite types by name.
  - planeter-web and planeter-transport reach storage only through the traits and `AccountService`.
- **planeter-auth reaches into the store's tables** through `lock()`:
  - it reads `repositories`, `org_roles`, `teams` and `team_members`;
  - **it writes `repo_grants`** (`accounts.rs:789`, `:871`);
  - it compares `lower(org)` and `lower(owner)` on them (`planeter-auth/src/sqlite.rs:426-428`).
- **Two processes write the file.**
  - `planeter operator account` and `operator token` run **beside a live server**, with no process lock. Each write is one `BEGIN IMMEDIATE`.
  - `operator key add` runs only with the server stopped, under the process lock.
- **Per-process state that is not in the database** (for D-9): the login and IP throttles, `AccountService`'s rate limiters (an operator process is not counted against them), the creation and transport limits, the pending OIDC sign-ins, and the lease table.

## 2. Atomicity of the store methods
**Classes:**
- **SINGLE:** one statement.
- **SAFE-ANY:** atomic whatever the number of connections or processes. On SQLite this means `IMMEDIATE`, a conditional statement checked by `changes()`, or a constraint mapped to an answer.
- **MUTEX-ONLY:** correct only because the one mutex is held across statements.

### 2.1 MUTEX-ONLY, read and then write (each needs a whole operation)

| Method | Where | The whole operation it becomes |
|---|---|---|
| `ChangeStore::leave_open` | `change.rs:1211` (deferred; its UPDATE has no state condition) | move the proposal from open to landed/closed, or say it was not open / does not exist |
| `ChangeStore::leave_open_observed` | `change.rs:1239` (the revision count is not re-checked in the UPDATE) | leave open only if still open **with exactly k revisions** |
| `ChangeStore::open_or_resume_intent` | `change.rs:1346` | open an intent for (repository, artifact), or add one attempt to the open one; return it |
| `ChangeStore::complete_intent_with_revision` | `change.rs:1440` (the intent's UPDATE has no `state='open'`; no check that the proposal is open; the number is chosen by the caller) | **record the revision only if the intent is open and the proposal is open, with the next number assigned here** (IS-118 a, b) |
| `ReviewStore::hide_comment` / `unhide_comment` | `review.rs:715`, `:745` | hide if visible (unhide if hidden), and append the log entry; else say why |
| `KeyEventStore::record_all_if_none` | `key_events.rs:252` | insert all these rows if the repository has none; else say it had some |
| `MembershipStore::grant_user` (via `grant_repo_role`) | `sqlite.rs:554` (no transaction; **already raced by the operator process**) | raise the grant to at least R, never lower, in one statement |
| `RepositoryStore::create` / `reserve` (via `insert`) | `sqlite.rs:287` | insert, or say whether the id or the owner/name is taken. **A racing loser today gets `Backend`, not `Conflict`.** With IS-119: reserve **only if the owner has fewer than N** |
| `RepositoryStore::rename` | `sqlite.rs:374` (row count not checked) | rename the ready repository, or NotFound / Conflict |
| `RevisionStore::bump` | `revision.rs:90` (write, then read) | add one and return the value this call produced |

### 2.2 MUTEX-ONLY for read consistency only
These need one snapshot read:
- `ChangeStore::usage`, which feeds the propose quota;
- `RecoveryStore::get` and `recent` (N+1 queries);
- `ReviewStore::decisions_on`, where a repeated pair returns duplicates and order within a pair is unspecified;
- in the auth crate, `sole_administrator_of`, `repo_has_administrator`, `list_accounts` (total and rows) and `show_account`.

### 2.3 Safe on SQLite only by `IMMEDIATE` (for stage 2)
**[PG]** below means PostgreSQL would need a row lock, a table lock or SERIALIZABLE.
- `StageStore::put`: counts all rows in Rust.
- `StageStore::claim`.
- `DeliveryStore::start`: per-principal and budget checks in Rust.
- `DeliveryStore::advance`: the compare-and-set is done in Rust, and the UPDATE has no `AND state = from`.
- `ReviewStore::record_decision`: copies to history, then upserts.
- `AccountService`:
  - `create_account`, `link_oidc`, `grant_role`, `create_token_for`, `revoke_token_of`, `SessionStore::create`;
  - `revoke_role`: **write skew on PostgreSQL**, so two revokes of the last two administrators would both pass.

**The interface must state these as whole operations, so that each engine keeps its own way of being atomic (RFC 016 D-1).**

### 2.4 Benign MUTEX-ONLY
`touch_token` and the touch in `SessionStore::get` promise to write "at most once an hour". Each becomes one conditional UPDATE. Losing that promise costs only a duplicate write.

### 2.5 No partial writes
**Every method that makes two writes uses a transaction.** A failure inside a transaction rolls back: an uncommitted rusqlite `Transaction` rolls back when dropped. **One exception at the edge:** `immediate()` does not roll back when `COMMIT` itself fails (`planeter-auth/src/sqlite.rs:106`; IS-120 a).

## 3. The callers' sequences
The mutex is released between calls, so **these race today**.

| Id | Sequence | Serialized by | Consequence | Goes to |
|---|---|---|---|---|
| IS-116 | delivery `confirm`: state read before the lease; `discard` whether or not `advance` succeeded (`delivery/mod.rs` 1343-1349, 1425-1434); the expiry path discards without the lease | nothing | **the kept previous generation deleted** by a second confirm; at the expiry instant, an install in progress | **0.12.2** |
| IS-117 | sign-in: `get`, then verify, then `sessions.create` (`ui.rs` 1222/1252; OIDC 1526/1530); self-service change: verify, then `set_password_keeping` (`account_password.rs` 269/278); rehash: `get`, then `set_password_hash` (`authenticator.rs` 151-170) | nothing | **a session survives a password change or a disable** (practical: sign in in a loop); an operator's reset overwritten; latent rehash revert | **0.12.2** |
| IS-118 a | propose checks *open* before the upload (`propose.rs` 700); close and landing take no lease | nothing | a revision on a closed or landed proposal | 0.13.0 (**design: the order of close and accept**) |
| IS-118 b | the revision number is chosen before the upload (`propose.rs` 675) | nothing | the second push's record fails *duplicate* after the accept, so the **repository is flagged** until recovery | 0.13.0 |
| IS-118 c | review decision: *open* checked in `own`, not in `record_decision` (`reviews.rs` 482/526) | nothing | a decision on a closed proposal | 0.13.0 |
| IS-118 d | the recovery flag read before W, not under it (`propose.rs` 637/865; `delivery/mod.rs` 1355/1363) | nothing | a queued write into a flagged repository (UNSURE whether it matters) | 0.13.0 |
| IS-119 | creation quota (`count_owned`, then `reserve`), propose quotas (usage read before the upload), review rate limits | nothing | a limit exceeded by up to one per concurrent request | 0.13.0 |
| — | a token made from a session that was just ended (`account_pages.rs` 535/601) | nothing | the token outlives the purge (low) | 0.13.0 |
| — | authorization read, then the write in another call (every repository write; role reads in three calls) | nothing (leases do not cover membership) | one act by a principal just revoked (low) | 0.13.0: the write checks the grant in its own operation, **where the design can afford it** (Amendment 1 decides) |
| — | `DeliveryService::resume` from a row read before W (`delivery/mod.rs` 1806/1818) | W, but on a stale row | a duplicate completion (idempotent), or a flag on a finished delivery | 0.13.0 |
| — | stage sweep: `expired`, then an unconditional `remove` (`creation.rs` 1180/1191) | nothing | a claim at the edge, files removed mid-import (very unlikely) | 0.13.0: remove if still staged and expired |
| — | key backfill and creation's own key events (`keys.rs` 300-355; `creation.rs` 1139/1150) | nothing | keys labelled *backfilled* (low) | 0.13.0: written with `mark_ready` |
| — | `release_and_exit` clears the lease records while writes still run (`main.rs` 1117; `lease.rs` 362-372) | — | the next start's orphan check is blind to that write (UNSURE) | Amendment 1 to decide |
| — | operator commands print *"the newest event"* in a separate read | — | a server event printed as the operator's | 0.13.0: the operation returns its event |

Harmless as they are: the name check before reserve (backed by `UNIQUE`), the token and session listings, close through `leave_open`'s re-check, a duplicate artifact pushed concurrently, delivery `start`, `cancel`, `sweep` and `finish` (each discards only after its compare-and-set), the retention sweep, and recovery's re-read under W.

## 4. Calls by thread (D-6)
- **Already off the request threads:** the signed-in person (`authn.rs` `principal` → `blocking`), the header name, the read gate, every service call of the web.
- **On an async worker while serving, exactly two:**
  - `DeliveryService::titles`, from `deliveries.rs:254`, one `get_change` per proposal in the report;
  - `DeliveryGuard::drop` → `advance`, when an upload is cut off or refused before `spawn_blocking`.
- **Elsewhere:**
  - at shutdown, `clear_own_records` (`main.rs:1116`, from the signal task);
  - start-up's work before the bind, where nothing is served yet;
  - `SessionStore::ttl_secs` is a trait call with no I/O.
- **Hence D-6 is in 0.13.0** (D-200):
  - the two call sites are moved;
  - Amendment 1 says how the rule is held from then on: one door for blocking work, as `api.rs:585` already does for reads, and a test.

## 5. The in-memory implementations (D-4)
- **None is used in production.** Every construction is under `#[cfg(test)]` or in a test crate.
- **No test needs anything only an in-memory store can do:**
  - the failure seams (`inject_failure`) are on the traits, and both engines implement them;
  - the test doubles wrap a store only through its trait.
- **Differences no test relies on, but which would change the answers if a test moved to SQLite:**
  - the in-memory review store has no foreign key and no append-only triggers;
  - the in-memory change store checks in a different order, and some error kinds differ;
  - the in-memory listings are unordered where SQLite orders (`list_by_owner`);
  - the in-memory account store's `disable` does not end sessions (it says so).
- **Retiring all 14 is possible.** The cost is wiring: stores that share foreign keys need one shared `SqliteDb`, as `review_store.rs:56-75` already does. About 90 test files construct them; 30 web test files construct five each.
- **`SqliteDb::open_in_memory`** gives a private database per connection. Tests with racing callers (D-4) need a temporary file; a file fixture already exists (`transport/tests/support/delivery_world.rs:406`).

## 6. The schema and its history (for the release after 0.13.0; recorded now)
- **No `user_version` or `application_id`, ever:** every released file reads 0, like an empty file.
- **Eight shapes exist** (A: 0.1.0; B: 0.1.1; C: 0.2.0 to 0.4.0; D: 0.5.0 to 0.7.0; E: 0.8.0; F: 0.9.0; G: 0.10.0 and 0.11.0; H: 0.12.0 and 0.12.1).
  - **Within a shape, optional table groups depend on configuration and on which commands were ever run:** the spool, the artifacts directory, an operator command.
  - A file keeps the union of everything any version ever created in it.
  - **The adopting migration must therefore recognise tables, not releases.**
- **Nothing was ever renamed or rebuilt.** The only drop is `sessions`, from 0.12.0 on. Every change was an added table, an added column or an index.
- **The same logical table can have different stored SQL** (fresh 0.5.0+ `repositories` versus one altered up from 0.1.0). **A migration must verify by `PRAGMA table_info`, never by comparing `sqlite_master.sql`.**
- **CHECK lists can change only by rebuilding the table.** Today's CHECK lists:
  - `deliveries.state`
  - `repo_stages`
  - `repo_key_events.source`
  - `account_events.kind` and `by`
  - `changes.state` and `intents.state`
  - the review tables
  - `repositories.state`

  The migration framework must support a rebuild that is safe to run again.
- **Steps at open today:**
  - the account step runs **four times per server start**, and once per operator account or token command;
  - it recomputes `handle_collides` on every row each time;
  - 10 `ensure_column` calls autocommit one by one, before its transaction;
  - `ensure_column` is a check and then an ALTER with no transaction (IS-120 b).
  - **The schema-version release replaces all of this with one migration step under one lock, run once.**
- **Dead step:** `ensure_column(intents.artifact_bytes)` (`change.rs:883`) cannot fire on any released file.
- **0.12.x:**
  - IS-120 c: the room check runs after the store's own schema steps.
  - IS-120 d: a failed 0.12.0 rewrite is never retried.

## 7. What differs between engines (for D-3 and D-8; to be stated in Amendment 1)
- **Exact comparison.** Every id, hash, key, fingerprint, session handle (base64url, case-significant), OIDC subject, token id and token name is compared exactly.
  - On PostgreSQL every such column needs a binary (`C`) collation.
  - **On MariaDB the default collations are case-insensitive**, so each must be declared binary.
- **Handles.**
  - The case-insensitive key is `to_ascii_lowercase` in Rust (`planeter-core/src/creation.rs:201`). The backfill uses SQLite's ASCII-only `lower()`, which agrees today.
  - **On PostgreSQL `lower()` is Unicode-aware.** The key must be computed in Rust on every engine, and `lower(org)` / `lower(owner)` must be replaced by stored keys.
  - `AccountStore::upsert` does not validate a handle, so legacy rows could hold non-ASCII.
- **Ordering.**
  - Text is ordered by bytes today; PostgreSQL's default locale differs.
  - Tie-breaks by `rowid` (sessions, tokens) are not stable across VACUUM and do not exist on PostgreSQL. **An explicit sequence column is the schema-version release's matter; until then the order is stated by the trait.**
  - NULLs sort last in SQLite's `DESC` and first in PostgreSQL's (`last_done`).
  - `ORDER BY id` on AUTOINCREMENT: on PostgreSQL with several connections, sequence order is not commit order.
- **Syntax that only SQLite has, or that MariaDB lacks:**
  - `INSERT OR REPLACE`, `INSERT OR IGNORE`;
  - `ON CONFLICT … DO`;
  - partial unique indexes: `deliveries_one_in_flight`, `intents_one_open_per_artifact`, `accounts_handle_key`;
  - `LIMIT -1`;
  - untyped `?2 IS NULL OR state = ?2`;
  - CHECKs using `trim(x, chars)` and `CAST(… AS BLOB)`.

  These belong to the engine crate. **The partial indexes carry invariants** (one delivery in flight, one open intent per artifact, unique handles), and **the interface must state each invariant**, so that an engine without partial indexes enforces it another way.
- **Integers.** u64 is converted to i64 in two ways: `as i64` wraps (`review.rs`, `change.rs`, `recovery.rs`), while `try_from(...).unwrap_or(i64::MAX)` saturates (the other stores). **One rule, stated once.**
- **Append-only.**
  - Comments, the moderation log and the decision history are append-only **by trigger**.
  - **`account_events` is append-only only by the program**: no trigger.
  - D-3 asks for the engine itself; the trigger is added in the schema-version release.

## 8. What Amendment 1 must decide
1. **The operation catalogue:** every method of §2.1, and every sequence of §3 marked 0.13.0, as one whole operation with its contract (what is atomic, what two racing callers get, how values compare, how ties order).
2. **The order of close and accept (IS-118 a).** Close and landing take no lease today, while an accept holds W for its whole run. Proposed for the amendment:
   - the record is conditional on the proposal being open, and re-checked under W **before** the accept;
   - close and landing become conditional operations;
   - **what happens to patches prikk has already accepted when the proposal closed in between** must be decided and written down. They are pending and unrecorded; the intent can be abandoned, and the bytes are retained as for an incomplete accept.
3. **Authorization inside the write, or not.** Checking the grant inside each write closes the revoked-principal race, at the cost of passing the principal down into every operation. To decide by cost.
4. **The crate layout and one error type.** `Conflict` and `Duplicate` are used inconsistently today, and a racing loser gets `Backend`.
5. **The door for blocking work** and the test that keeps D-6 true.
6. **The in-memory retirement:** all 14, and the shared-database wiring for tests.
7. **The u64→i64 rule**, and **the invariants that partial indexes carry**, stated in the trait.
8. **What 0.12.2 changes first** (IS-116, IS-117, IS-120 a), if the owner authorizes it. The equality look's baseline is then 0.12.2.
