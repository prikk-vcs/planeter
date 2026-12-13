# RFC 016 stage 1, handoff 1 (0.13.0 step C), v2: the move, with the accounts' interfaces where they are — Implementation Handoff

| | |
|---|---|
| Document | **Supersedes `stage-1-move-handoff-v1.md` (both stay: v1 keeps the reasoning that the reading overturned).** Step C of 0.13.0 after the dev team stopped at two of v1's stop conditions (`.git-exclude/reviewed/stage-1-move-review-v1.md`). |
| Status | Written 2026-12-13 (SCHEDULE D-210). **T1 and T2 are done and approved; T3 and T4 remain.** Tag and publication are not part of it. |
| Basis | RFC 016 **Correction 1 to Amendment 1** (`rfcs/accepted/016-storage.md`, the end of the file): the account records and interfaces **stay in `planeter-auth`**; the engine depends on `planeter-store`, `planeter-core` and `planeter-auth`. |
| Audience | Dev team. **One review-request package at the end, then stop.** |

**What stands from v1, unchanged:** its rules (**the diff is a move**: no SQL, answer, schema-step order, file, page, API, message or setting changes; no new dependency; no whole operation, retirement, door or suite; where the move shows something wrong, list it and do not fix it), T1's tool and proofs, T4's evidence list, the heat paragraph, the non-change scope. **What changes is below.**

## T1, the follow-up
**Wire `python3 -I tools/equality-look/equality_look.py --self-test` into `ci.yml` as the other looks' self-tests are.** It is the only CI change of this package; say what you changed. Nothing else of T1.

## T2, the two rules that change
Edit your tests (keep `t2-red.txt` as the red evidence; do not rewrite the two local commits, add a commit):
1. `the_engine_depends_on_planeter_store_and_on_no_other_workspace_crate` **becomes**: among workspace crates the engine lists **`planeter-store`, `planeter-core` and `planeter-auth`, and no other** (`[dependencies]`; `rusqlite` of course).
2. **The engine joins `LOWER_CORE`** when the crate exists (step A below). No crate in `LOWER_CORE` may list the engine; only `planeter` lists it under `[dependencies]` (your fourth test stands).
3. The others stand. **Comments that name the driver count**: reword them in the other crates.

## T3. The move, in this order (each commit compiles; each step is its own commit or commits)

### Step A. The engine crate, and the accounts leave `planeter-auth`
1. **The crate** `crates/planeter-store-sqlite` (v1 §3.1: workspace member, published, the manifest fields of the other crates). It lists `planeter-store`, `planeter-core`, `planeter-auth` and `rusqlite`. **At this step it still takes `SqliteDb` from `planeter-store`** (its `lock` stays public until step B), so that no crate depends on a crate that depends on it, at any commit.
2. **`planeter-auth/src/sqlite.rs` moves to the engine whole** (the SQLite account, session, credential and event stores, the account schema steps, the 0.12.x rewrite, `immediate`, the helpers) **with** `crates/planeter-auth/tests/schema_migration.rs`, `first_start_rewrite.rs`, `account_writes.rs`, `account_admin.rs`, `account_own_changes.rs` and any other test that names the driver. The traits, records and in-memory implementations **stay in `planeter-auth`.**
3. **`AccountService` stops holding a database.** Each of its twelve `self.txn(|conn| …)` closures, its six `.lock()` reads (`sole_administrator_of`, `repo_has_administrator`, `list_accounts`, `collisions`, `reserved_handles`, `show_account`) and `recent_events` becomes **a method of a new trait in `planeter-auth`** (`AccountOps`: one trait, or two if reads and writes read better), implemented in the engine **with the closure's body verbatim**:
   - **its parameters are what the closure captured** (computed by the service before: checks, hashes, the key, the name, the time);
   - **the events are built inside, as now**, from what the transaction read or did (`SignInsEnded(n)`, `Role{…}`, the token's `shown` names, `ymd`, `escape_display`, `issuer_host`): **the engine calls the same pure helpers**, which are `pub` in `planeter-auth` and `planeter-core` where it needs them (making one `pub` is allowed; say which);
   - **its return is what the closure returned**, each refusal a small enum that the service maps to **the same `AccountError` as today**.
   - **No function of the service runs inside a transaction.** If a closure calls the service's own logic (not a pure helper) in the middle, **stop** (below).
4. **`SignInProof` and `PasswordProof`**: the constructors stay `pub(crate)` and the fields private; add public read accessors for what the engine reads (the user, the hash). `planeter-web/tests/stale_sign_in.rs` stays green (nothing outside `planeter-auth` can make a proof).
5. **`planeter-auth` drops `rusqlite`** from its manifest; it holds no `SqliteDb` and names no SQL. The binary and the tests that build account stores take the engine's types (v1 §3.5).
6. `AccountService::new` takes the trait object(s); **say its new signature in the package** (the binary and tests change by it).

### Step B. The store's SQLite code leaves `planeter-store`
As v1 §3.2: `SqliteDb` and every `Sqlite*` type with their SQL, schema steps and pragmas, as they are (`sqlite.rs`; the `Sqlite…` of `lease.rs`, `revision.rs`, `change.rs`, `recovery.rs`, `review.rs`, `stage.rs`, `delivery.rs`, `key_events.rs`; the tests of `planeter-store/tests/` that name the driver). The records, traits, `StoreError` and the in-memory implementations stay. **`SqliteDb::lock` becomes `pub(crate)` of the engine, and `planeter-store` drops `rusqlite`.** The compiler then proves that nothing outside the engine reaches into the connection.

### Step C. The binary, the tests, the lists
As v1 §3.5 and §3.1's lists: `planeter` (`main.rs`, `operator.rs`, `operator_account.rs`, `operator_token.rs`, `config.rs`) names the engine's types, **no other change**; tests elsewhere that build `Sqlite*` stores list the engine under `[dev-dependencies]`. **Every place that lists the crates** (yours, §5 of the request: `Cargo.toml`, `crates/planeter/Cargo.toml`, `docs/RELEASING.md`'s publish order, `tools/package-keys/check.sh`, `tools/tests/gates.sh`, the layering test) **is updated, and the package says how the CI publish dry run learns its list** (read `ci.yml`). The engine publishes **after `planeter-auth`** now (it lists it): the order is `planeter-i18n`, `planeter-prikk`, `planeter-store`, `planeter-core`, `planeter-auth`, **`planeter-store-sqlite`**, `planeter-ci`, … (verify against the dependency graph, and say if it differs). `Cargo.lock` gains the one package and moves nothing else. **The schema steps run in the same order, the same number of times** (the account step still runs four times per start).

### Stop conditions (stop, say which, do not redesign)
- **a closure or read that cannot move verbatim**: it calls the service's own logic in the middle, or a helper that is private to a module and cannot be made `pub` without moving the module;
- **a type the engine needs that is in `planeter-web`, `planeter-transport` or another upper crate**;
- **two copies of one helper** side by side in the engine: keep both, list the pair (handoff 2 merges);
- **anything the move shows wrong**: list it, do not fix it.

## T4. Evidence, as v1, with these additions
- **The move map** names the new traits and each item's new home; the list of changed lines outside moved blocks, by kind, **includes the visibility changes** (`pub(crate)` → `pub`, with the item).
- **The equality look, 0.12.2 against this build: equal**, same script, same normalization table as the proofs; and the way back (0.12.2 opens a database this build used; `integrity_check` ok; `sqlite_master` identical).
- **The layering tests green on the tip**, CI green on every job.
- **Pushing:** your commits stay local. **I push when the tip is green and I have read it**; I do not push `main` while a commit on it is red on purpose.

**Final reply: the review-request path only.**
