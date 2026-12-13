# RFC 016 stage 1, handoff 2 (0.13.0 step D1): one way to open the store, one store to test, one door for blocking work — Implementation Handoff (v1)

| | |
|---|---|
| Document | **Step D1 of 0.13.0.** Step D of the scope (`scope-0-13-0-v1.md`) is **split in two by kind of risk** (SCHEDULE D-213): **D1, this handoff, changes no answer of any operation**; **D2 (handoff 3, written after my read of this one)** makes the operations whole and builds the conformance suite, and changes answers only in a race (Amendment 1 §7). |
| Status | Written 2026-12-13. Step C is accepted: CI run `49122791493` green on every job (the publish dry run runs on a dispatch only, after the 0.13.0 version bump, at step E). Tag and publication are not part of this handoff. |
| Basis | RFC 016 Amendment 1 and Correction 1 (`rfcs/accepted/016-storage.md`): §4 (opening), §5 (the door), §6 (retirement); STATUS IS-125; `.git-exclude/reviewed/stage-1-move-v2-review-v1.md`. |
| Audience | Dev team. **One review-request package at the end, then stop.** Stop earlier only at a stop condition below, saying which. |

**The rules of this package.** **No operation changes**: no SQL, no answer, no contract, no schema step, no file change (the equality look and the way back show it, as in step C). No new dependency. No whole operation, no conformance suite (D2). Where the work shows something wrong, **list it, do not fix it.** Nothing is pushed by you: I push when the tip is read, and CI is the whole run.

## T1. One way to open the store

**Purpose.** The binary, the operator commands and every test build the stores by naming SQLite types today (about 45 files name a `Sqlite…` type). After this task **one function in the engine returns every store**, and nothing else names an engine type.

1. In `planeter-store-sqlite`: `Stores`, **a struct of `Arc<dyn …>` for each of the 14 interfaces and for `AccountOps`** (the 14 are those of the audit §1: the repository, membership, revision, lease-record, recovery, key-event, stage, delivery, change and review stores of `planeter-store`; the account, session, credential and account-event stores of `planeter-auth`), **and two constructors:** `Stores::open(path)` (the file, with its pragmas, **the schema steps in the same order and the same number of times as `main.rs` runs them today**) and `Stores::open_in_memory()` (a private database; for tests). A test with racing callers needs a file: `open` serves it.
2. **`main.rs`, `operator.rs`, `operator_account.rs`, `operator_token.rs` and `config.rs` call `Stores::open` and use its fields.** After this, **no file outside `planeter-store-sqlite` names `SqliteDb` or any `Sqlite…` type**, with **the test-support exception of T4(a)** only. A layering test says so (the same textual rule as the driver's, for the word `Sqlite` followed by an upper-case letter or `Db`, outside the engine and outside `tests/`).
3. **The schema steps are not touched.** "The account step runs four times per start" stays true until the schema-version release; **say in the package, with the log lines or a count, that the number of schema steps per start is the same as at `ab98404`** (a start of the binary, `sqlite_master` and `PRAGMA user_version` unchanged).
4. `Stores` stays in the engine for now. **When a second engine exists, the struct moves to where both can produce it** (STATUS IS-125 g; do not design for it).

## T2. Retire the in-memory stores

**Purpose** (Amendment 1 §6): none is used in production; they already answer differently from SQLite (audit §5); one fewer implementation to keep true.

1. **Delete all 14**: `InMemoryRepositoryStore`, `InMemoryMembershipStore`, `InMemoryRevisions`, `InMemoryLeaseRecords`, `InMemoryRecoveries`, `InMemoryKeyEventStore`, `InMemoryStageStore`, `InMemoryDeliveryStore`, `InMemoryChangeStore`, `InMemoryReviewStore` (`planeter-store`) and `InMemoryAccountStore`, `InMemorySessionStore`, `InMemoryCredentialStore`, `InMemoryAccountEventStore` (`planeter-auth`), with their helpers and `memory.rs`. **Not** `InMemoryAuditSink` (`planeter-core`): it is not a store. **`inject_failure` stays on the traits** (Amendment 1 §6); the SQLite stores already implement it.
2. **Every test that built one builds `Stores::open_in_memory()` instead** (one shared database, so foreign keys hold across stores, as `review_store.rs` already wired by hand). A test with racing callers or two handles uses `Stores::open(path)` on a temporary file (a fixture exists: `transport/tests/support/delivery_world.rs`).
3. **Tests of the lower crates** (`planeter-store`, `planeter-core`, `planeter-auth` may not list the engine, dev-dependencies included: the layering rule) **that needed an in-memory store move to a crate above them**: the engine's `tests/` (as in step C) or the crate whose service they exercise. Say in the package, per file, where each went and why that place.
4. **A test that fails on SQLite because the in-memory store answered differently** (audit §5: foreign keys, append-only triggers, order of checks, error kinds, unordered listings, `disable` not ending sessions) **is adapted to SQLite's answer** (SQLite is the production truth). **List each**, with the answer it expected and the one it got. **If one of them shows that a product answer is wrong or differs by a path that is reachable by a person, stop and say so.**
5. **One session behaviour suite, not two** (IS-125 c): the macro in `planeter-auth/src/session.rs` and the engine's copy (`session_behaviour.rs`) become **one**, in the engine, running against `SqliteSessionStore`. Likewise the helper pairs of IS-125 d (`OLD_HASH_ASCII`, `authenticator_with`, the two `be` mappers): one each.
6. **Docs:** every doc comment, README and `docs/` page that says "in-memory store" for a store says what is true now. No CHANGELOG yet (step E); keep a list of **the public items removed or changed in published crates** for the candidate's "For crate users" (the 14 types; the `AccountService::new` change of step C is already on the list).

## T3. One door for blocking work, and a test that keeps it true (RFC 016 D-6)

**What is true today** (audit §4): every database call of a request is already on the blocking pool, except **two**: `DeliveryService::titles` (called from `deliveries.rs` on an async worker) and `DeliveryGuard::drop` → `advance`. `planeter-web` also has several `spawn_blocking` call sites of its own (`gate.rs`, `authn.rs`, `creation.rs`, `transport.rs`, `deliveries.rs`).

1. **One door:** a single function in `planeter-web` (a module of its own, `door.rs` or as you find best) that is **the only place `planeter-web` calls `spawn_blocking`**. `authn.rs`'s `blocking` and `blocking_gated`, `api.rs`'s reads and every other site go through it. **A source test** (the style of `stale_sign_in.rs`) fails if `spawn_blocking` appears in `planeter-web/src` outside the door; a planted call turns it red.
2. **The two calls move through it.**
   - `titles`: the handler reaches it through the door.
   - `DeliveryGuard::drop`: hands its `advance` to the door; if the runtime is shutting down and cannot take it, it calls it in place (a stopped upload must not leave a delivery `uploading`). **If the process dies first, the start-up sweep of non-final deliveries finishes it, as today.**
3. **Shutdown order:** `clear_own_records` (the lease records, from the signal task at `main.rs` about 1117) runs **last**: after the signal, after in-flight work has drained or its grace has ended, **through the door**, so that a write still running does not find its lease record already gone (audit §3, the unsure item).
4. **The guard test:** in the web tests, **a store call made on a runtime thread outside the door fails the test.** The mechanism is yours (candidates: a decorator on the stores in the test world; or a hook in the engine's one funnel to the connection, enabled by a test-support feature, with a thread-local that the door sets). **It must be red when a handler calls a store directly (a planted call in a test handler) and green on the real handlers**, and the red run is kept as a log. **If neither candidate can tell a worker thread from a blocking-pool thread without a new dependency, stop and say** (tokio's `task::try_id` may or may not serve; I have not checked).

## T4. What step C left (IS-125), except the suite

| | Do |
|---|---|
| (a) | `SqliteDb::lock` becomes `pub(crate)`; the fourteen test places in `crates/planeter/tests/` (`operator_token.rs` 12, `delivery_real_server.rs` 2) read and change rows through **one test-support entry** of the engine behind a `test-support` feature, which only those tests' crate enables (a dev-dependency feature; a production build must not see it: **show it with `cargo tree -e features -p planeter` or the compile of the release profile, and say which**). `apply_schema`, `ensure_column`, `path` and any other item `pub` without an outside user become `pub(crate)`. |
| (b) | `AccountOps::reserved_handles` loses its predicate argument: the engine returns the handles; **the service applies the predicate** after the read. The operator's answer is the same (compare the output of `account` commands that print it). |
| (e) | `schema_migration::no_code_deletes_or_rewrites_an_event`: **replace the count `seen >= 5` by an assertion that the scan read `account_ops.rs`, `events.rs` and `auth.rs`** (the files that hold the account SQL), and keep a floor on the total. |
| (f) | `recent_events` applying the events schema on each call: **leave it** (it is the schema step's count; the schema-version release replaces it). Say so in the package. |

## Stop conditions (stop, say which, do not redesign)
- a test that shows a product answer wrong or reachable by a person differently on SQLite (T2.4);
- neither guard mechanism can tell a worker thread from a blocking thread (T3.4);
- a `Stores` field that cannot be built without a type from an upper crate;
- a test that cannot move above the lower crates without losing what it tests (name it);
- anything else the work shows wrong: list it.

## Evidence (as step C, and in this order)
1. Commits by task. 2. **The equality look, 0.12.2 against this build: equal** (same script, same normalization table); **the way back** (0.12.2 opens the database this build used; `integrity_check` ok; `sqlite_master` identical; `user_version` 0). 3. The layering tests green, **including the new rule of T1.2**, with its red run before T1.2 is done. 4. The list of the adapted tests (T2.4), the moved tests (T2.3), the public items removed or changed (T2.6). 5. The guard's red and green logs (T3.4), and the source test's planted red (T3.1). 6. The schema-step count at start (T1.3). 7. `cargo fmt`, clippy `-D warnings`, `cargo doc -D warnings`: clean. 8. **Heat:** a run that compiles waits **one** window of at most 60 minutes, then CI compiles (D-189); no whole-suite run here; capped, one at a time; own images and containers by name, never `prune`.

## Non-change scope
D2's work (whole operations, the conformance suite, the planted race), the schema version, a second connection, IS-118 to IS-124, the CHANGELOG, the version bump and the date (step E), prikk's floor. **No edit of STATUS, SCHEDULE, ledgers, RFCs, the threat model or the security review** (mine). Nothing sent upstream. **No tag, no publication, no push.**

**Final reply: the review-request path only.**
