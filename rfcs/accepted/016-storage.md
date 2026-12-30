# RFC 016 — Storage: one interface of whole operations, and more than one database behind it

**Status.** **Accepted 2026-12-04** (the owner: "RFC 016 is accepted.", and **yes** to PostgreSQL before RFC 014 step 3; SCHEDULE D-169). The direction was decided by the owner the same day (D-168): PostgreSQL is added and SQLite stays; **MariaDB is a recorded future plan, high among them**; one strong server is the first aim and **several server instances are a recorded future plan, lower**; the storage work comes before RFC 014 step 3. (Number 015 is spoken for by the organizations RFC that RFC 014 names.)
**Tracks.** Requirements OPS-1; RFC 001 IQ-4 and D-1 (layering); RFC 004 D-7 (one process per store); internal design IQ-4.
**Touches.** `planeter-store`, a new `planeter-store-sqlite` (later `planeter-store-postgres`), `planeter-auth` (its SQL leaves it), `planeter-core`, `planeter-transport`, `planeter-web`, `planeter` (start-up and the operator commands).
**Evidence.** The code as read on 2026-12-04. **Nothing about load has been measured.**

## Summary

planeter should be a service that several people use at once, run on the database its operator trusts. Today it keeps everything in one SQLite file through **one connection behind one lock**. This RFC puts every piece of persistence behind an interface of **whole operations**, makes SQLite one implementation of it, adds PostgreSQL as a second, and says what must be true so that MariaDB, and later several server instances, can follow without a rewrite.

## Where the code is

* `SqliteDb` is one `rusqlite::Connection` behind a mutex, shared by every request and every store. Every database call in the server waits for that lock, reads included. (The module's note that WAL lets readers proceed during a write holds between processes, such as the server and an operator command, not inside the server.)
* There are **14 store traits** with a SQLite and an in-memory implementation each, split between `planeter-store` and `planeter-auth`.
* **The traits do not contain the persistence.** `AccountService` holds the SQLite handle and runs cross-table transactions itself; `main.rs` and the operator commands build the SQLite types by name; `SqliteDb::lock` is public.
* **27 tables and 8 triggers** (comments and decision history are append-only by trigger), in two crates.
* **No schema version.** A change reaches an existing database by `CREATE TABLE IF NOT EXISTS`, an `ensure_column` helper and one-off steps.
* **Transactions come in three styles** (`BEGIN IMMEDIATE` by a helper, `transaction_with_behavior(Immediate)`, and a plain deferred `transaction()`), and **some sequences are atomic only because one lock is held**: `change.rs` reads a state and then updates it in a deferred transaction.

## Decisions

- **D-1 — The interface is made of whole operations, not of tables or queries.** Each method is one act that is atomic by contract ("set this password, end the other sign-ins, write the event"; "move this proposal from this state to that one, or say it was not in it"). No method returns something that the caller must check and then write back in a second call where two callers could both pass the check. No query builder, no generic SQL layer, no connection or transaction handle crosses the interface. **Each engine keeps its own way of being atomic.**
- **D-2 — The rules stay above, the persistence moves below.** `planeter-store` holds the record types and the interfaces and nothing about an engine. The account, token, session and event records and their interfaces move there from `planeter-auth`; what a password or a handle may be, hashing and throttling stay in `planeter-auth`. One crate per engine: `planeter-store-sqlite`, then `planeter-store-postgres`. The layering gate (RFC 001 D-1) covers them, and **no crate but an engine's names its driver**.
- **D-3 — What the interface promises is written down and tested, because engines differ exactly there:** what is compared exactly (ids, hashes, key material) and what without case (handles); ordering, including ties; what happens when two callers race for each atomic operation; append-only records (comments, decision history) refused by the engine itself, not only by the program.
- **D-4 — One conformance suite runs against every engine**, including two callers racing. It is the definition of "supported": an engine is supported when the suite passes for it **in CI**. The in-memory implementations are retired where an in-memory SQLite database serves a test as well: one fewer implementation to keep true.
- **D-5 — The schema has a version.** Numbered, forward-only migrations per engine, recorded in the database. The first adopts any database that an earlier release made. A server refuses a database newer than it knows, and says so. Going back is restoring a backup, and the release notes say so. **Each migration is small and safe to run again after an interruption**, because not every engine rolls back a schema change.
- **D-6 — The interface stays synchronous**, and no database call runs on the threads that drive requests: a call that takes microseconds on a local file takes milliseconds over a network. Stage 1 inventories every call and proves it. An asynchronous interface would reach every crate for a gain nothing has shown yet.
- **D-7 — SQLite stays the default**: one program and one file for a small installation. PostgreSQL is chosen by configuration, in **the same server binary**, so that there is one thing to release and to test. Its settings, TLS and credentials (never in a log) are designed in stage 2.
- **D-8 — MariaDB is planned, after PostgreSQL.** Until then nothing in the interface may depend on what only SQLite and PostgreSQL have: D-3's comparison rules are stated and not left to an engine's default collation, and D-5's migrations do not assume that a schema change can be rolled back.
- **D-9 — Several server instances are planned, later and lower.** A shared database is only a part of it. The rest, recorded here so that nothing new makes it harder: the repository leases (they would need fencing), the one-process rule, the rate limits and admission gates, the pending provider sign-ins, the spool and artifact store, and the repositories on local disk (RFC 004 D-7: repository affinity, one writing server per repository store, no shared filesystem). **A change that adds state only one process holds says so in its RFC.** It gets its own RFC.

## What does not change

What any page, API, command or file does. The sandbox, prikk, the repositories on disk. An operator who keeps SQLite changes no setting.

## Threats

A race that the single lock hid (D-1, D-4: the main risk of this work); a migration interrupted half way (D-5); a database reachable over a network (stage 2: TLS, a least-privileged role, credentials out of logs and `/proc`); two engines that answer the same question differently, so that an authorization check passes on one (D-3: exact comparison of ids and hashes is tested on every engine).

## Phasing and releases

1. **Stage 1, the first release after 0.12.0, before RFC 014 step 3. SQLite only, no change of behaviour.** First an audit: every place that holds the lock over more than one statement or reads and then writes, each with its atomic operation. Then the interface (D-1, D-2), the conformance suite (D-4), versioned migrations (D-5), the call inventory (D-6). **Then, as its own step, more than one connection**: measured before and after, and only after every sequence of the audit is atomic without the lock.
2. **Stage 2, also before RFC 014 step 3: PostgreSQL** (D-7), the suite in CI against a real server, and **a documented, verified way to move an existing installation** from SQLite.
3. **Planned later, each with its own decision:** MariaDB (D-8, higher), several instances (D-9, lower).

## Dependencies

A PostgreSQL client, a connection pool and later a MariaDB client are new dependencies: each is chosen in its stage under the dependency policy, with its tree reported before it is added. Stage 1 adds none.

## Open questions

1. ~~The order of stage 2 and RFC 014 step 3.~~ **Settled by the owner on 2026-12-04: stage 2 first.** Every table step 3 adds would otherwise be ported afterwards, and a second engine is what proves the interface.
2. **The oldest PostgreSQL (and later MariaDB) we support.** To settle in stage 2 from what is then maintained upstream.

## Amendment 1 (2026-12-13) — stage 1 as it will be built

**Status.** **Accepted 2026-12-13** (the owner: "Accepted."; SCHEDULE D-208). Proposed the same day by the architect (D-207). The 0.13.0 handoffs are written from it (`rfcs/handoffs/016-storage/`). Sections are cited as §1 to §10 of this amendment.
**Basis.** The accepted RFC 016; `rfcs/handoffs/016-storage/audit-v1.md` (step A; its §8 is the list this answers); `scope-0-13-0-v1.md`. **Everything here was read in the code on 2026-12-12 and 2026-12-13; nothing was compiled or run.** What the handoffs must still read before they build is listed in §9.
**Touches.** The same crates as RFC 016, and **one more**: `planeter-store-sqlite` is a published crate (§4).

### What the owner is asked

To accept, or to change, the decisions below. They are the ones that fix the interface that PostgreSQL and MariaDB will be held to. **The ones that decide what a person can see are few, and they are all about a race (§7): in a sequence of requests every answer is as it is today.** The rest is how the code is cut.

### 1. Four rules the whole catalogue follows

**R-1. A refusal that two honest callers can meet is an answer, not an error.**
- An operation that can be refused for a reason the caller must tell apart returns a **small enum named for the operation** (`Reserved | IdTaken | NameTaken | OwnerAtLimit`), as `DeliveryStore::advance` and `start` already do; **a bare `bool` only where there is one reason**.
- **`StoreError` is four variants:** `NotFound`, `Conflict(Rule)`, `Invalid`, `Backend`. `Duplicate` joins `Conflict`, and `Rule` is an enum of named rules, never a value. **A racing loser of a uniqueness rule gets `Conflict`, never `Backend`**: the engine maps its own constraint error (today the loser of a repository `reserve` gets `Backend`).
- A nested `Result<Result<…>>` goes away.

**R-2. A check and the act that relies on it are one operation.** This is the rule of 0.12.2 (threat model C-23k) made general. **No operation returns something the caller must check and then write back in a second call.** Where the act needs a fact from the database, the operation takes the fact it expects and acts only if it still holds (`UPDATE … WHERE state = 'open'`, `… AND password_hash = old`, `… AND revisions = k`), and says which refusal it was. Each engine does this in its own way (RFC 016 D-1).

**R-3. Authorization is checked after the wait and before the act, not inside every write** (audit §8.3, decided by cost).
- *Cost of the alternative:* every operation of §2 would carry a principal, and the store would have to know what each role may do: the rules would sink below the interface, against RFC 016 D-2.
- *What is true instead:* **no act begins after a revocation is committed**; an act that began before it may complete. The window that matters is a **wait**, and the longest one is a repository lease (an accept holds W for up to its deadline): **a write that waits for a lease reads the grant again after it holds the lease**, as the recovery already re-reads under W. The handoff lists each lease-taking path, and moves the check after the lease where it stands before it.
- The residue (a comment, a decision, a close, in the milliseconds around a revocation) is recorded in the threat model as accepted.

**R-4. What the interface promises is written in the trait, per operation, and tested** (RFC 016 D-3):
- **Exact comparison:** ids, hashes, key material, fingerprints, session handles, OIDC issuer and subject, token ids and names are compared **byte for byte**; the engine declares them binary. **Handles and owner and organization names** are compared by a **key computed in Rust** (`to_ascii_lowercase`, `planeter-core/src/creation.rs:201`) and **stored**; no engine's `lower()` is used (it differs: SQLite's is ASCII-only, PostgreSQL's is Unicode-aware).
- **Order:** each listing says its order in the trait. Today's SQL says it already (`ORDER BY …`); **the handoff writes it down, and where the tie-break is `rowid` the trait says "insertion order"** and the suite asserts it on SQLite. A stored sequence column is the schema-version release's matter.
- **Integers:** **a `u64` that does not fit an `i64` is `Invalid` on write**, never wrapped (`as i64`, today in review, change and recovery) and never saturated (`unwrap_or(i64::MAX)`, today in the others). A negative stored value is a `Backend` fault when read. One rule, in one place.
- **Invariants that a partial index carries are named in the trait** and tested, so that an engine without partial indexes enforces them another way:

| | Invariant | Today by |
|---|---|---|
| I-1 | one delivery in flight per repository | `deliveries_one_in_flight` |
| I-2 | one open intent per (repository, artifact) | `intents_one_open_per_artifact` |
| I-3 | one account per handle key | `accounts_handle_key` |
| I-4 | an identical artifact is one revision of a repository; a proposal's revisions are numbered 1, 2, … once each | the `Duplicate` rules of RFC 005 D-1 |
| I-5 | at least one administrator remains | the account service |
| I-6 | comments, the moderation log and the decision history are append-only, **by the engine** | triggers (`account_events` has none: the schema-version release adds it) |

### 2. The catalogue: whole operations, store by store

**Names are proposals; the contract binds.** A handoff may change a name and no contract. Operations not listed (single reads, single statements that name one row) are **moved as they are**, with their contract written in the trait. **An operation with no caller outside tests is removed** by the handoff, and named in its package. The known one is the unconditional `SessionStore::create` (today only the base of `create_for` and of tests); **`create_for` becomes the only way to make a session.**

#### 2.1 Repositories, membership, revision
| Operation | Replaces | Contract: what is atomic; what racing callers get |
|---|---|---|
| `reserve(record, owner_limit: Option<u64>) -> Reserved \| IdTaken \| NameTaken \| OwnerAtLimit` | `count_owned` then `reserve` (IS-119) | One transaction: the limit is checked **in** the reserve. Of several callers for the last place, one is `Reserved`. A loser of the id or the name is told which. |
| `mark_ready(repo, key_events)` | `mark_ready`, then the key events in another call (`creation.rs` 1139/1150; the backfill at `keys.rs` 300-355) | Ready and its first key events together, once. A repository is never ready and unlabelled at a moment the backfill can see. |
| `rename(repo, owner, name) -> Renamed \| NotFound \| NotReady \| NameTaken` | `rename` (row count unchecked) | Renames a ready repository only; the loser of a name is `NameTaken`. |
| `grant_at_least(user, repo, role)` | `grant_user` (no transaction; already raced by the operator process) | One statement: the stored role becomes the greater of old and new by `Role`'s order, never lower. |
| `bump(repo) -> u64` | `bump` (write, then read) | Returns the value **this** call produced; two callers never get the same value. |

#### 2.2 Proposals (`ChangeStore`)
| Operation | Replaces | Contract |
|---|---|---|
| `leave_open(change, to, reason, now, retain_until, expect_revisions: Option<u32>) -> Left \| NotOpen(state) \| NotFound \| RevisionsChanged` | `leave_open` and `leave_open_observed` (one operation, not two) | Moves a proposal **from open** to landed or closed, only if it is open and, when asked, has exactly *k* revisions. Of a close and a landing racing, one wins and the other is told the state it found. |
| `open_or_resume_intent(…) -> Intent` | the same, deferred read then write | At most one open intent per (repository, artifact) (I-2). Callers racing for one artifact all get **the same** intent; each adds one attempt to it. |
| `record_revision(intent, target, revision, now) -> Recorded{number} \| IntentNotOpen \| ProposalNotOpen \| NotFound` | `complete_intent_with_revision` (the intent's UPDATE had no `state='open'`, the proposal's openness was not checked, the **number was chosen by the caller**) | In one transaction: the intent is open, the target proposal (new, or an existing one) is **open**, **the number is assigned here** as the next one, the revision is written, the intent closes. The number the caller derives earlier is for the quota only (IS-118 a, b). |
| `abandon_intent(intent, now) -> bool` | the same | Only an open intent; repeating it is harmless. |
| `usage(repo, principal, now)` | the same, several reads | **One snapshot**; the propose quotas rest on it. |

#### 2.3 Reviews (`ReviewStore`)
| Operation | Replaces | Contract |
|---|---|---|
| `record_decision(d) -> Recorded \| ProposalNotOpen \| NoSuchRevision` | `record_decision` (open was checked in the caller's `own`, not here; IS-118 c) | One immediate transaction: the proposal is open and the revision exists, the old decision is copied to the history, the new one is written. |
| `hide_comment` / `unhide_comment -> Done \| AlreadyInThatState \| NotFound` | the same (the UPDATE had no state condition) | The state changes only if it is not already so, and the log entry is written **only then**, in the same transaction. Two moderators racing: one entry. |
| `decisions_on(pairs)`, comment and moderation reads | the same | **One snapshot; one answer per distinct pair, in the order (proposal, revision)**; the handoff reads that no caller relies on a repeated pair's duplicates. |

#### 2.4 Key events, stages, deliveries, recovery, leases
| Operation | Contract |
|---|---|
| `KeyEventStore::record_if_none(repo, events) -> bool` (was `record_all_if_none`) | All the rows or none, in one immediate transaction; `false` if the repository had any. |
| `StageStore::put(limits)`, `claim` | **Whole operations with the contract stated** (today safe only by `IMMEDIATE`): the limits are checked in the same transaction as the insert; of several claimers of a stage, one wins. |
| `StageStore::remove_if_expired(stage, now) -> bool` | Replaces the sweep's `expired` then unconditional `remove` (`creation.rs` 1180/1191): removed only if it is still staged and expired. |
| `DeliveryStore::start(limits)`, `advance(from, to)` | Contracts stated; **`advance`'s UPDATE gains `AND state = from`**, so that it is safe by itself on any engine and not only under `IMMEDIATE`. I-1 holds under racing starts. |
| `RecoveryStore::get`, `recent` | One snapshot each (the N+1 reads become one). |
| `LeaseRecordStore` | Unchanged. **At shutdown the records are cleared last** (§5). |

#### 2.5 Accounts, sign-ins, tokens (moved from `planeter-auth`, RFC 016 D-2)
`AccountService` keeps the rules (what a password or handle may be, throttling, hashing) and **stops holding a database handle**: each of its cross-table transactions becomes one operation here, with the event it writes inside it.

| Operation | Contract |
|---|---|
| `create_account(account, event) -> Created \| HandleTaken \| IdTaken` | One transaction; the handle key is stored (R-4), I-3. |
| `link_oidc(issuer, subject, user) -> Linked \| TakenBy(user)` | Exact comparison; of two callers linking one subject, one wins. |
| `change_password(user, expect_old, new, keep_session, event) -> bool` | Only while the stored hash is `expect_old`; ends the other sign-ins; writes the event (0.12.2's rule, as one operation). `false` = the password is no longer the one the caller verified. |
| `reset_password(user, new, event)` | The operator's: ends **all** the account's sign-ins. |
| `rehash(user, old, new) -> bool` | Conditional on `old` (today `set_password_hash`). |
| `disable(user, reason, at, event)`, `enable(user, event)` | Both end the account's sign-ins and write the event, in one transaction. |
| `grant_role(…)`, `revoke_role(…) -> Revoked \| NotHeld \| LastAdministrator` | **I-5: of any number of racing revokes, one administrator remains.** (On PostgreSQL this needs a lock or SERIALIZABLE; that is the engine's, and the suite tests it.) |
| `create_token(user, spec, from_session: Option<handle>, event) -> Created \| SessionEnded` | Made from a session only if that session is still live and the user's (audit §3: a token from a session just ended). |
| `revoke_token(user, id, event) -> bool`; `touch_token` | `touch_token` is **one conditional UPDATE** ("at most once an hour"): losing the promise to a race costs a duplicate write and nothing else. |
| `SessionStore::create_for(verified, now, expires) -> Option<Session>` | Only for an account that is still as it was verified (0.12.2). **The proof types stay in `planeter-auth`** (a crate boundary cannot keep a constructor private); the store takes the *verified facts* (the user, and the hash or link it was verified against), and `Authenticator` remains the only door. `planeter-web/tests/stale_sign_in.rs` stays. The session's touch is one conditional UPDATE. |
| `sole_administrator_of`, `repo_has_administrator`, `list_accounts`, `show_account` | One snapshot each. |

**Every operator command returns the event it wrote** (audit §3), instead of printing "the newest event" from a second read.

### 3. The order of a close and an accept (IS-118 a; audit §8.2)

**Decision: no new lease. The record is conditional; the push is told.**
- **Before the accept**, under W, the proposal is read again; closed or landed, the push is refused at once, and nothing reaches prikk.
- **A close or a landing that comes in during the accept** is not held up (a moderator never waits for an accept's deadline). It wins its own conditional operation. The accept then finishes, and **`record_revision` answers `ProposalNotOpen`.**
- **Then:** the intent is **abandoned**; the artifact's bytes are kept under the normal retention, as for an incomplete accept; **no recovery flag is set**; the pusher is told *the proposal was closed while the push was received* (the answer of the closed-proposal refusal, no new text unless the wording does not fit; if it does not, the Japanese line is read by me as usual).
- **What stays:** the patches prikk accepted are pending in the repository and cannot be taken back. They are what an incomplete accept leaves, and **the handoff shows that recovery and the pages read them as such** (§9, item 3). **This is the one decision of the amendment with a visible consequence**, and it is only visible in a race.
- *Why not a lease on close:* a lease on every close couples a quick act to the longest operation in the system, for a rare case that the conditional record already makes safe.

### 4. Crates, the error, and how the binary opens the store

- **`planeter-store`:** records, interfaces, `StoreError`, and **the conformance suite** (§6) behind a `conformance` feature. **Nothing about an engine.** The account, token, session and event **records and interfaces** move here; algorithms and rules stay in `planeter-auth`.
- **`planeter-store-sqlite`** (new): the engine: `SqliteDb`, every SQL statement, the schema steps as they are today. **Only this crate names `rusqlite`**; a layering test says so and is **red before the move** (scope step C). `SqliteDb::lock` is not public.
- **How it is opened:** the engine exposes **one function that returns every store at once** (`Stores`: the 14 interfaces over one database). `main.rs` and **every operator command call that one function**; no one names a SQLite type. When PostgreSQL comes, the **binary** chooses by configuration in one place (RFC 016 D-7); it names the engine's crate, never a driver.
- **A twelfth published crate is a change to the release chain.** It touches `docs/RELEASING.md` (the publish order: after `planeter-store`, before `planeter-core`), `tools/boundary-check/tests/layering.rs`, `tools/package-keys/check.sh`, `tools/tests/gates.sh`, and the CI publish dry run. **The handoff lists each; the candidate runs the dry run on CI, and I decide then whether the release rehearsal is needed** (the scope assumed it was not).

### 5. The door for blocking work (D-6), and how it is kept true

- **One door:** `blocking(f)`, the one function that moves a store call off an async worker. `api.rs:585` and `authn.rs` each have their own today; they become one, in one place.
- **The two calls found on a worker move through it:**
  - `DeliveryService::titles` becomes a blocking call that the handler reaches through the door;
  - `DeliveryGuard::drop` hands its `advance` to the door (`spawn_blocking`, from the runtime that is dropping it). If the process dies first, **the start-up sweep of non-final deliveries already finishes it.**
- **Shutdown:** `clear_own_records` runs **last**: after the signal, after in-flight work has drained or its grace has ended, and **through the door**. It is the answer to the audit's unsure item (a write running while its lease record is already gone).
- **The test that keeps it true:** the web tests' stores are wrapped by a **guard that fails when a store method is called on a runtime thread outside the door** (the door sets a thread-local; a thread with no runtime is allowed). **A planted call from a handler turns it red, and the red run is kept as a log.**

### 6. The in-memory implementations, and the conformance suite

- **All 14 in-memory implementations are retired.** None is used in production, none gives a test anything SQLite cannot, and **they already differ from SQLite in what they answer** (audit §5: no foreign keys, no append-only triggers, another order of checks, unordered listings). Tests use one shared in-memory SQLite (the wiring of `review_store.rs:56-75`, as one helper in the engine crate); **a test with racing callers uses a temporary file.**
- **`inject_failure` stays on the traits for 0.13.0.** Moving the seams into a decorator in test support is right and is **not** done here: one risk per release. It becomes its own small step (an IS row when this is accepted).
- **The suite** (RFC 016 D-4) runs **every operation of §2 and every invariant of §1**, and **racing callers**:
  - threads on one handle (what the server does);
  - **and two handles on one file** (what an operator command beside the server does), which tests atomicity across connections **today**, on SQLite, before any pool exists;
  - the racers start together on a barrier; a round is repeated a fixed small number of times; **finite and capped** (D-189).
- **The planted race:** a decorator that makes one operation two calls with a yield between **must turn the suite red**; the red run is kept as a log, as the 0.12.2 rows were.

### 7. What changes, and only in a race

In a sequence of requests **every answer is as today**; the equality look (scope step C) shows it. These are the answers that differ when two callers race, **all of them from a check made once or not at all, to the fact checked as it is when acted on**:

| Race | Today | After |
|---|---|---|
| two creations of one name | the loser gets a backend error | the loser is told the name is taken |
| a push racing a close | a revision on a closed proposal, or a recovery flag on the repository | the push is refused; nothing is flagged (§3) |
| a second push racing the first | the second's record fails *duplicate* after its accept; **the repository is flagged** | numbers are assigned in the record; no flag |
| a decision racing a close | the decision is recorded on a closed proposal | refused |
| two creations at the owner's limit | both pass | one |
| a token made from a session just ended | made | refused |
| a stage claimed at the edge of its expiry | files removed under a claim | the removal is conditional |
| a `u64` above `i64::MAX` | wrapped or saturated | refused (`Invalid`) |

### 8. What this does not do

- **No change of the file:** no table, column, index, trigger or marker (the schema version is the release after 0.13.0, D-198).
- **No second connection** (its own release, measured); **no PostgreSQL**; no new dependency, setting, page or message.
- **Not here:** the sequence column for ties, `account_events`'s trigger, the seams' move (§6), prikk's floor (IS-122 and IS-108 are separate).

### 9. What the handoffs must read before they build (not read yet)

1. **`AccountService`'s transactions one by one** against §2.5: the audit lists them; the catalogue is drawn from the list and the methods, not from every line of SQL.
2. **Each lease-taking path's order** of authorization and lease (R-3): which already re-read, which must move.
3. **That recovery and the pages read a closed proposal's leftover pending patches** as they read an incomplete accept's (§3): shown by a test, or the amendment is reopened.
4. **Which operations have no production caller** (`SessionStore::create` is known; `RepositoryStore::create` and others are not yet read) and go.
5. **That no caller relies on** `decisions_on`'s duplicates or on today's tie order beyond what the trait will state.

### 10. Order of work (unchanged from the scope)

C: the equality look proven on **0.12.2**'s baseline (the scope said 0.12.1; 0.12.2 is released), the red layering test, and the **move** into the two crates with no change of logic; stop. D: §2 to §6, with the suite, the retirement and the door; stop. E: the candidate.

### Correction 1 to Amendment 1 (2026-12-13, SCHEDULE D-210) — the account records and interfaces stay in `planeter-auth`

**Found by** the dev team, who stopped at the stop conditions of the first handoff (`rfcs/handoffs/016-storage/stage-1-move-handoff-v1.md`) and read before moving anything. **The fault was mine:** Amendment 1 §4 and RFC 016 D-2 said that the account records and interfaces move to `planeter-store`, and I had not read what those records name.

**What they name.** A token's `Scope` is made of `ScopeAccess` and `RepoScope` of `planeter-core`, whose rules name `Action`; the events name `RepoRole` and the text rules (`escape_display`, `ymd`) of `planeter-auth`; the sessions use `sha256_hex` and `touch_due`; `create_for` names `SignInProof`. And the account transactions **build their events from what they read inside the transaction**, with those rules. Moving the records into `planeter-store` means moving authorization vocabulary into it (a refactor with a wide diff, not a move), or keeping two copies of a type.

**Decision.**
1. **The records, interfaces and in-memory implementations of accounts, sessions, tokens and account events stay in `planeter-auth`.** The account operations of §2.5 are interfaces **there**. What leaves `planeter-auth` is **all SQL, and the driver**: no `rusqlite` and no `SqliteDb` in it.
2. **The engine implements the interfaces of both crates.** Among workspace crates it may list `planeter-store`, `planeter-core` and `planeter-auth`, and no other. The order: `planeter-store` < `planeter-core` < `planeter-auth` < `planeter-store-sqlite` < `planeter`. Nothing lower lists the engine; only the binary lists it under `[dependencies]`.
3. **The transactions move into the engine verbatim**, and may call the pure helpers of `planeter-auth` and `planeter-core` that they call today (building an event, the text rules, `handle_key`). What the service computes before the transaction (checks, hashing, the key) stays in the service and arrives as arguments.
4. **Proofs.** `SignInProof` and `PasswordProof` keep their private fields and `pub(crate)` constructors (their point); the engine reads them through public accessors.
5. **What this changes in the text above:** the sentence of D-2 "the account, token, session and event records and their interfaces move there from `planeter-auth`", the first bullet of §4, and "(moved from `planeter-auth`, RFC 016 D-2)" in the heading of §2.5. **What it keeps:** D-2's aim (no SQL above the engine), R-1 to R-4, the catalogue, and the conformance suite.
6. **The cost, named:** a PostgreSQL engine will depend on `planeter-auth`, and through it on `planeter-core` and `planeter-prikk`. If that matters then, a crate that holds the shared vocabulary is a step of its own (STATUS IS-124), not part of a move.


## Amendment 2 (2026-12-26) — the schema version as it will be built (0.15.0)

**Status.** **Accepted 2026-12-27** (the owner: "Accepted. Verify carefully it matches my fundamental philosophy."; SCHEDULE D-243). Proposed 2026-12-26 by the architect (D-241). **The verification the owner asked for was done on the accepted text and changed it in the places marked *(verified, D-243)* below; the table at the end of this amendment lists each.** It builds D-5 ("the schema has a version") and fixes what PostgreSQL and MariaDB will be held to. The scope is `rfcs/handoffs/016-storage/scope-0-15-0-v1.md` (the split accepted by the owner, D-240); the first real changes of the file (R-4's stored keys, I-6's trigger, the sequence for ties) are **the release after this one** (Amendment 3, not written here).
**Basis.** D-5, D-8, Amendment 1 R-4 and §8; **package A, which measured the real databases of seventeen published releases** (`.git-exclude/review-requests/schema-corpus-review-request.md`; the corpus in `crates/planeter-store-sqlite/tests/fixtures/corpus/`; the code as read on 2026-12-26). **Nothing here was compiled by me.**
**Touches.** `planeter-store-sqlite` (the migrations, the one open), `planeter` (start-up and the operator commands: their open), the catalog (four start-up messages), `docs/RELEASING.md`. **No other crate; no table or column of any existing table; one new table.**

### What the owner is asked
To accept, or change, the decisions below. **What a person sees on a page or in the API does not change.** What an operator sees: **four start-up sentences, each only when true** (§6), and **one real fault of every release since 0.10.0 gone** (the first finding). The way back for 0.15.0 is kept (§7).

### What the measurement found (the reasons for what follows)
1. **Every start recomputes `accounts.handle_collides` for every account, and it is quadratic.** The real 0.14.0 server took 0.5 s to start with 2,000 accounts, 1.5 s with 4,000, 5.6 s with 8,000 and **16 minutes with 100,000**; the same statement runs **four times** in one start. It writes the values it already holds, so **every start of the server writes 16 KiB to the log of a database with accounts, and every `operator account` command (even `list`) 4 KiB, every `operator token` command 8 KiB**, on a file that is complete and current. *Released since 0.10.0; nobody is known to run that many accounts (IS-139).*
2. **An operator command adopts a part of an old file** (it makes some tables and adds some columns, and drops `sessions` and leaves the marker), so a file can be left in states that **three programs reach three ways**: 7 to 75 places away from a fresh file (the fingerprint).
3. **Adoption by today's steps is sound for every release**: 0.14.0 opens the database of every one of the seventeen releases (0.1.0 to 0.14.0), and after a **server** open the fingerprint of each equals a fresh 0.14.0's (eight distinct schemas); the rows change only by the steps' work. **What no real file can show**: no release before 0.10.0 can make an account or a token, so the steps that give a key to a handle, an id to a token and flag a colliding pair work on no real row.
4. **The fingerprint cannot see** `AUTOINCREMENT` (three tables use it), `STRICT`, `WITHOUT ROWID`, a foreign key's deferral. Extended before the machinery is built (the second package).

### 1. The record (M-1)
One table, **`schema_migrations`**: `version INTEGER PRIMARY KEY`, `name TEXT NOT NULL`, `applied_at INTEGER NOT NULL` (seconds), `applied_by TEXT NOT NULL` (the program's version). **The schema version of a file is the greatest `version`, or 0 when the table is absent or empty.** A table of another shape, a gap, a name that is not the program's for a version it knows, or **a value that is not of the form the program writes** (`applied_by` is a version string of letters, digits and `.` `-` `+` only, at most 40 characters; `name` the same with `_`; the times positive integers) is **refused, never repaired** (§4 M-1). *(verified, D-243: the refusal of a newer file prints `applied_by`, text that comes from a file; a hostile or damaged file must not be able to put control characters or a long line on an operator's terminal.)* `PRAGMA user_version` is not used. **Every column has a reader:** `applied_by` is what the refusal of a newer file names; `name` and `applied_at` are what the migrated line and an operator's one query show.

### 2. Migration 1, the baseline (the schema of 0.14.0)
1. **Content.** The first schema of `SqliteDb::open` and the eleven store steps of 0.14.0, **once, in one fixed order, as one unit**: the 53 `CREATE … IF NOT EXISTS`, the 13 `ensure_column`, the handle keys, the collision flags, the two unique indexes, the token ids and names, the drop of the old `sessions` with the marker `pending_rewrite`. **It is the only path that makes a database**: a fresh file and an adopted one are made by the same code, so they cannot differ.
2. **Where it may differ from today's text, and only there.** A statement may be **rewritten for cost or to write nothing when nothing changes, if its result is the same**, shown by the corpus and by the labelled variants (§5). **The one such statement is the collision recompute:** it becomes **linear** (one `GROUP BY handle_key HAVING COUNT(*) > 1`) and **writes only the rows whose flag changes**. It is **work done once** here: the creation path already refuses a taken handle case-insensitively (*verified, D-243, in the code*: `handle_taken` compares the stored `handle_key`, which `handle_key()` in `planeter-core` writes as the ASCII lower case, the same as SQLite's `lower()` the data step used, so the two cannot disagree; the only other writer of `accounts` is the `test-support` fixture `upsert`, which keeps the flag true), so **no collision can be created after the baseline**, and the column is a fact of the file that the start-up line, `operator account list --check` and the partial unique index read as they do now. (Whether the column should exist at all is Amendment 3's: it is the handle namespace.)
3. **What it keeps as it is.** The old-`sessions` rewrite: the marker table `pending_rewrite` is **not** moved into `schema_migrations` (**0.14.0 reads that marker, and the way back would break**); the `VACUUM` and its room check are **the server's alone**, after the migration, as in IS-111; the rewrite look is unchanged. The line "Rewriting the database file once…" on a file that has an empty old table is **kept**: an empty table can have held sign-ins whose pages are on the free list, so emptiness proves nothing.
4. **What it adds.** The row `(1, "baseline", now, <program version>)`, written in the same transaction as the rest. **Nothing else in the file.**

### 3. One open (the operator commands included)
Every program that opens the database file **brings it to the version it knows, or refuses (§4 M-3)**: the server, `planeter operator key`, `account`, `token`. The stores **no longer apply schema** (the eleven steps, the repeats and the `recent_events` call go); **`Part` names only which stores to build.** A command that used to make only its own tables now adopts the whole file once, **and then writes nothing at an open** (M-7). **An operator command that migrates an existing file says so in the same sentence the server does, on its error stream, once** (*verified, D-243*: a command that changes the file silently is a surprise); **a command that refuses a missing database today (`account`, `token`) still does, and never makes the file**; `key add` migrates at its open, before it learns that its repository is unknown (the same as a server start; a refused command on a current file still writes nothing). **No request, route or command runs a migration alone.**

### 4. The contract (M-1 to M-9: tested, and written so that a second engine lifts it)
- **M-1 the record** (§1).
- **M-2 one safe run.** **The version is read first, without the write lock; a current file never takes it** (*verified, D-243*: otherwise every open would be a write transaction). Pending migrations run **in order, each in one transaction that takes the write lock first, reads the version again inside it, and records itself in it**. Two programs opening one old file at once: one migrates, the other waits and finds it done. **A waiter that cannot wait long enough is told in a sentence (§6), never `database is locked`.** (Closes IS-120 b.)
- **M-3 newer is refused.** A file whose version is above the program's, or whose rows name a migration the program does not know, is refused **before any write**, naming the file's version, the program's, **the program that applied the greatest version**, and what to do (§6). Never repaired, never opened read-only.
- **M-4 interrupted is whole.** A kill or an error leaves the file as it was; the next open completes. SQLite does it with transactional DDL; **each migration is also written to be safe to run again**, because another engine may not roll a schema change back (D-5, D-8).
- **M-5 room.** A migration declares the room it needs as a function of the file's size; it is checked **before the first write**; a short disk is a refusal that changes nothing (§6). The rewrite keeps its own check. (Closes IS-120 c.) A filesystem that cannot be asked is taken to have room, as today.
- **M-6 frozen.** A released migration is **never edited**: a test pins the hash of each one's SQL text; **the baseline's Rust steps are held by the corpus (§5), not by the hash.**
- **M-7 quiet, and truly.** **An open of a complete, current file writes 0 bytes to the file and to its log, and prints nothing** (tested by comparing sizes, with the measure package A built). The server says it when it migrated an existing file; **a fresh file prints nothing** (no table at all before). Lines that report a *state* (the colliding accounts) are kept, and read the column; they do not write.
- **M-8 nothing new to attack.** No input of a person reaches a migration; the table is in no page, API or request log.
- **M-9 additive or exclusive.** Each migration **declares whether it is additive** (safe while an older program has the file open: a table, nothing an older program writes into) **or exclusive** (it changes what an older program writes: it runs only when nothing else has the file). Migration 1 is additive. **How an exclusive one is run (who may, and what stops a running older server) is Amendment 3's, before the first one exists.** *(verified, D-243: a declaration nobody reads breaks the rule that every column has a reader, so it has one:)* **the runner refuses to run a migration declared exclusive** (it says so as the generic refusal; no sentence is added), a test holds that gate, and Amendment 3 replaces the refusal with the way to run it. Migration 1 is additive **relative to 0.14.0**: 0.14.0 still opens the file it leaves.

### 5. The corpus and the fingerprint (what "adopted" means)
**A file adopted from any release of the corpus has the fingerprint of a fresh file, its rows unchanged but for the steps' work, and a second open changes nothing** (not the fingerprint, the rows, the file's bytes or the log). The corpus is the eighteen text dumps made by the real releases; **plus labelled variants** that no release could make, so that the data steps have rows to work on: **a 0.9.0 file with four accounts (`Alice`, `Bob`, `bob`, `Zed`) and two tokens added by SQL, without keys, ids or names**, and **a 0.14.0 file with a colliding pair already flagged** (the state the baseline must leave alone). The fingerprint **gains `autoincrement`, `strict`, `without_rowid`** before the machinery is built. **The same test is run after an operator command on each dump**: one open of any kind lands the file on the fresh fingerprint. **One more fact of package A2:** a file with keyless account rows *and* the index `accounts_handle_key` already in place is refused by 0.14.0 (the key fill gives both rows of a colliding pair the same key while both still say "not colliding", and the partial unique index refuses it; rolled back, nothing changed). **No release can make such a file** (every row is made with its key and flag), so the baseline does not have to accept it, **but it must refuse it whole (M-4) and say so as the program's own refusal, not as a raw database error**, and its steps are ordered so that every file a release made passes (the flag is set before the unique index is made, as the corpus shows). A test holds this file as a hand-made refusal case; it is **not** a fifth message (the generic start-up refusal of a database that cannot be opened is its place).

### 6. Four start-up messages (the catalog, English and Japanese; the architect reads the Japanese)
| key (a name; the handoff fixes it) | when | English |
|---|---|---|
| migrated | a program migrated a file that had tables | *The database was brought up to date, to schema version {to}, in {seconds} s.* |
| too_new | a newer file is refused (exit 1) | *This database was made by planeter {program} (schema version {found}); this planeter knows schema version {known}. Use planeter {program} or a later one, or restore a backup taken before this database was used with it. Nothing was changed.* |
| no_room | M-5 (exit 1) | *Bringing the database up to date needs {needed} of free room in {place}; {found} is free. Free some room and try again. Nothing was changed.* |
| busy | M-2, the waiter that gave up | *Another program is bringing this database up to date. Try again in a moment. Nothing was changed.* |

The operator commands print the refusals and the migrated line in the same words, through the catalog as their other refusals are. *(verified, D-243: the first draft said "from schema version {from}", which for every file of 0.14.0 or earlier reads "from schema version 0", a number that means "before versions existed" and would confuse; the sentence now says where the file is, which is all a person needs.)*

*(Reading of 2026-12-27, D-247: "a backup taken before" did not say before what; the sentence now says "before this database was used with it". The Japanese follows.)*

### 7. What this changes, and the way back
- **For a person:** nothing on a page or in the API. **For an operator:** the four sentences; **a server with many accounts starts in a second, not in minutes** (IS-139); a command that used to write at its open writes nothing.
- **The file:** **one table more** (`schema_migrations`, one row). **0.14.0 opens that file** (it ignores the table and re-runs its own idempotent steps), **shown on the candidate** by the going-back run. **From the release after this one, the way back is a backup, and 0.15.0 is the program that refuses that file instead of misreading it** (M-3). *(verified, D-243: the first draft had the notes of 0.15.0 say "take a backup now"; 0.15.0 itself is reversible, so that advice belongs to the notes of the release that is not. The notes of 0.15.0 say that 0.14.0 still opens the file and that the next release will not be reversible.)* **A file that 0.15.0 adopts from an older release than 0.14.0 was already past the way back to that release when 0.14.0's own steps ran; 0.15.0 changes none of that.**

### 8. What this does not do
No column, trigger or index on an existing table; no stored key for the three tables; no change to `handle_collides`' existence (Amendment 3); no second connection; no PostgreSQL; no new setting, page, route, API field, command or dependency; prikk's floor stays 0.70.0.

### 9. Order of work
**A2** (the second package: the fingerprint extended, the two variants, tools and fixtures only), then **C** (the machinery and its tests), **D** (the integration: start-up, the operator commands, the messages, the documents, IS-125 e and f, IS-126 e), **E** (the candidate with the upgrade look from 0.14.0, the way back, the equality look: the one database difference is the new table with its one row, the rewrite look, the 100,000-account start measured again). **The owner's authorization of 0.15.0's tag and publication is asked at E.**

### Verification against the philosophy (2026-12-27, on the owner's request; each decision, and what it changed)
| Principle | Decision | Result |
|---|---|---|
| Clean, safe | M-1 the record is validated | **Changed:** values of the record are checked (a hostile file's `applied_by` reaches a terminal). |
| Safe | M-2 one safe run | **Changed:** the version is read without the write lock; only a pending migration takes it. |
| Robust | M-3 newer refused, M-4 interrupted whole, M-5 room | Stand. |
| Robust, long-term | M-6 frozen | Stands (hash of the SQL; the Rust steps by the corpus). |
| Not confusing | M-7 quiet; the four messages | **Changed:** the migrated line drops "from"; an operator command that migrates says so once. |
| Less is more | one table; no `user_version`; no column without a reader; four messages | Stands; **M-9's declaration gets a reader (the runner's gate) or it would have been the one thing without one.** |
| Nothing new to attack | M-8 | Stands, with M-1's validation. |
| Long-term stability | the way back kept; baseline = today's behaviour; the corpus | Stands; **wording of the notes and of "additive" made exact.** |
| Accessibility, i18n | four catalog messages, English and Japanese; numbers as values | Stands; I read the Japanese. |
| Less is more, long-term | stored keys also on `org_roles` and `teams`, which no production path writes | **Stands, on purpose, and said:** the rebuild of two tables with no rows costs nothing now; leaving them would make the lifecycle of organizations (RFC 015) a second one-way migration for the same reason; and `handle_taken` loses its last engine-specific `lower()`. *The narrower alternative (only `repositories.owner_key`) is recorded as not chosen; the owner's acceptance of decision 1 includes this.* |
| Verified in the code | `handle_taken`/`handle_key`; `recent_events` applies a schema on every call (IS-125 f) | Both read in the code, true. |

## Amendment 3 (2026-12-28) — the first migration that cannot be undone, as it will be built (0.17.0)

**Status.** **Accepted 2026-12-28** (the owner: "Yes. Accepted.", with the four decisions as recommended; SCHEDULE D-254). Proposed 2026-12-28 by the architect (D-253). It builds what Amendment 1 R-4 and §8 and Amendment 2 M-9 left for "the release after the schema version": **stored handle keys, the append-only trigger of `account_events`, the sequence for ties, and the way an exclusive migration is run.** It is written **after reading the code again, and it takes two of the four things away** (below); **the verification the owner asked for after its acceptance (D-255) took a third away, the change of the ties, and corrected two statements.** Nothing here was compiled by me.
**Basis.** Amendment 1 R-4, I-3, I-6, §8; Amendment 2 §4 (M-1 to M-9), §7; STATUS IS-131; RFC 014 §D-2 and open point 5 (organizations have no lifecycle); RFC 004 D-7 (the process lock); the code as read on 2026-12-28: `auth.rs` (`handle_taken`, the two tie-break queries), `sqlite.rs` (`STORE_SCHEMA`, `create_team`, `set_org_role`), `events.rs`, `process_lock.rs`, `operator.rs`, `docs/accounts.md` ("They run beside a running server"), `docs/keys.md` ("Stop the server first").
**Touches.** `planeter-store-sqlite` (migration 2), `planeter` (one operator command, `database upgrade`; the start-up refusal), the catalog (two messages), `docs/RELEASING.md`, `docs/accounts.md`, the corpus (migration 2's golden). **No other crate; no page, route or `/api` field.**

### What the owner is asked
**Four decisions** (my recommendation first in each; the rest of the amendment follows from them):
1. **The scope of the one-way release: stored keys on the three tables that still fold by SQL `lower()` and the append-only trigger — and no sequence column.** (S-1, S-2; S-3 is the decision not to touch ties.)
2. **How the one-way migration is run: by an explicit act of the operator, `planeter operator database upgrade --yes`, not by the server's start.** (S-4.)
3. **The program makes no copy of the database.** (S-5.)
4. **A collision found across the four tables is counted and reported, never refused and never repaired** (as for accounts). (S-1.)

### What the code says (the reasons for what follows)
1. **`handle_taken` is the only reader of the folds, and it scans.** `lower(org)` on `org_roles` and `teams` and `lower(owner)` on `repositories` cannot use an index: **three full scans at every account creation** *(cheap today: the two organization tables are empty in production, finding 2; the scan of `repositories` grows with the number of repositories)*. They are also the last place the engine's own `lower()` decides a name (R-4: SQLite's is ASCII-only, PostgreSQL's is not).
2. **No production path writes `org_roles` or `teams`.** `create_team`, `set_org_role` and `add_team_member` are called by tests only; organizations "exist in the store with no lifecycle (no one can create one)" (RFC 014 open point 5, RFC 015 not written). **A repository with an organization owner can be made today only by a person who already holds a role in that organization, which nobody can be given.** So the cross-table check protects, in production, **accounts against repository owners of kind `user`** (an account's own handle). The columns for the organization tables are for **the lifecycle that is coming and for the second engine**, not for a case that exists.
3. **`account_events` is written by `INSERT` alone.** Nothing updates or deletes a row (grepped in every crate): a trigger refusing both costs no code. Its `CHECK` list of kinds cannot be widened by `ALTER`: **a new kind of event is a rebuild of the table**, and a rebuild is the one legitimate way past a trigger (S-2).
4. **The ties are stable on SQLite, and stay as they are *(verified, D-255: this finding was first written the other way and was wrong)*.** The queries that break a tie by `rowid` (a person's sessions and tokens, newest first; the eviction of the oldest sessions) read a column that `VACUUM` may *renumber* in a table without an `INTEGER PRIMARY KEY`, but it copies the rows in `rowid` order, so **the relative order of ties is kept** (tried on SQLite 3.55.0: 200 sessions of one second, a third deleted, `VACUUM`: the same order, the same `rowid`s). **A replacement by the row's own unique value would have been worse, not better**: `login_sessions.handle` and `tokens.id` are random, so two sessions of one second would be listed in an arbitrary order, and **the eviction of the oldest could pick the session that was just made** (a person signed out at the moment they signed in). The need is real only for a second engine without a `rowid` (PostgreSQL), and that engine's sequence is **its own stage's matter**, as Amendment 1 R-4 already says.
5. **The process lock is what makes a migration exclusive, for the programs that write these tables.** The server and `planeter operator key add` take `<database>.lock` (one server per store; `operator key add`: "Stop the server first"); **the account and token commands do not, by design (they run beside a server) — and they write none of the three tables** (`accounts`, `tokens`, `account_events`, `login_sessions` only). A migration that changes `repositories`, `teams` and `org_roles` is therefore **exclusive exactly against the programs that hold the lock**, and the programs that do not hold it write other tables. *(Advisory, as RFC 004 D-7 says: a person can delete the file; § S-4 says what that costs.)*

### S-1. Stored keys for the three folds (migration 2)
- **`org_roles.org_key`, `teams.org_key`, `repositories.owner_key`** — `TEXT NOT NULL`, **`handle_key(...)` (`to_ascii_lowercase`, `planeter-core/src/creation.rs`) computed in Rust at every write and at the migration** (one function; no SQL `lower()` anywhere after this). **Every column has a reader: `handle_taken`**, which becomes four indexed lookups (an index on each key; `accounts_handle_key` stays as it is).
- **The tables are rebuilt** (the standard rebuild: new table, rows copied with their key computed in Rust, old dropped, new renamed, indexes made) **so that a fresh file and a migrated one have the same fingerprint (the corpus rule, Amendment 2 §5) with `NOT NULL` and no `DEFAULT`** (a default would store a wrong key silently, which is worse than a refusal). Row order and rowids need not survive; no query depends on them (finding 4). **`UNIQUE (owner_kind, owner, name)` and every primary key stay.**
- **The rule written in the trait (I-3 widened):** *no two of the four tables hold the same key for different principals.* **Enforced where SQLite can and the contract says where it cannot:** `create_account` checks the four keys **in the one transaction that inserts** (as today, now indexed); **a store that writes an organization or an owner checks the account key and the others in its own transaction**; the conformance suite asserts both directions on every engine. *No constraint across tables is added to SQLite: it has no such constraint, and a trigger for it would be a second rule that an engine without triggers must copy.*
- **Collisions already in a file** (a role or a team or an owner whose key equals an account's, or two organizations that differ only by case): **counted, reported by the same start-up line and `operator account list --check` that report the account collisions, never refused and never repaired** (decision 4: refusing would stop a start for a state that nobody can have made through any path of ours, and repairing would rename someone's namespace). *No real file can show one (finding 2); the labelled variants of the corpus do.*

### S-2. `account_events` is append-only, by the engine (I-6 for accounts)
- Two triggers, **`account_events_no_update` and `account_events_no_delete`**, `BEFORE UPDATE` / `BEFORE DELETE` → `RAISE(ABORT, …)`. (Comments, the moderation log and the decision history have theirs: I-6 is then true for every record the interface calls append-only.)
- **The rebuild rule, written in the contract (M-10):** *a migration that rebuilds a table with a trigger drops and recreates the trigger in the same transaction, and a test lists every trigger of the fresh schema and fails if a migration leaves one out.* **A new kind of event is such a rebuild**, and it is **exclusive** (S-4) like this one: the owner of `account_events` is told that in the trait.
- **No row is ever removed from the log by a program of ours**, so **no retention** is built here (a limit on the log's growth is a feature of its own, not decided).

### S-3. No sequence column and no change of the ties (the section as first proposed is withdrawn, D-255)
- **Nothing is built for ties in this amendment.** The queries keep `rowid` and the trait keeps R-4's sentence (*"insertion order"*, asserted on SQLite by the suite, **as 0.15.0 has it**). A second engine's sequence column is added **by the stage that adds that engine**, as a migration of its own (an additive one: a column nobody older writes). *Less is more: no column and no changed order for a case that does not exist yet; and the order a person sees is the order that things were made.* IS-131's fourth item is **deferred to the second engine**, not closed.

### S-4. How an exclusive migration is run (M-9 completed)
- **M-9 stands:** a migration declares *additive* or *exclusive*; **migration 2 is exclusive** (it rebuilds three tables and adds triggers: an older program that writes them without the new columns would fail on every write, or write a wrong key).
- **A program opens a file in one of three ways:** (1) **a current file** — as today, writes nothing (M-7); (2) **a file with pending additive migrations** — as today (the program brings it up to date, says so once); (3) **a file with a pending exclusive migration** — **no program brings it up to date by itself: the server's start and every operator command refuse before any write** with one sentence (§6, new message `schema_needs_upgrade`: *"This database needs an upgrade that an older planeter cannot undo. Take a copy of it first, then run: planeter operator database upgrade --yes. Nothing was changed."*), exit 1 (the server) / 5 (a command), as for a newer file.
- **`planeter operator database upgrade`** (the only way): takes the **process lock** (`<db>.lock`; a running server: exit 3 and "The server is running. Stop it, run this command again, then start it", as `key add`), **checks the room (M-5)**, and **without `--yes` prints what it would do** — the migrations pending, each by number and name and in one line what it changes, **"an older planeter cannot undo this"**, the file's path and size and the room needed — **and changes nothing** (exit 0); **with `--yes` it runs them in order, each in one transaction (M-2 to M-4), and prints the migrated sentence** (the existing message: "brought up to date, to schema version {to}, in {seconds} s"). A second `--yes` on a current file says there is nothing to do and writes nothing (M-7). *One new message: the preview's heading is the command's own sentence (two catalog entries in all: this and `schema_needs_upgrade`).* *(Correction 2026-12-30, D-269, found when the owner asked for the check after accepting A: **the count of two is wrong**; the preview's migration line is a catalog message too, "nothing to do" is a sentence, and the command has a help line; the ceiling is five new messages, with `schema_migrated`, `schema_no_room`, `schema_busy` and `key add`'s "the server is running" reused; `scope-0-17-0-v1.md`, last section.)*
- **What the lock does not cover (said, not hidden):** the lock is advisory and an account or token command does not take it (they write other tables), so **two things are accepted: a deleted lock file with a server still running (RFC 004 D-7's own limit), and an older account or token command already open at the moment of the upgrade** (it writes tables the migration leaves alone; the migration's write lock waits for it as for any writer). **A server that was started before the upgrade and keeps running has its lock file and stops the command (exit 3).**
- **What 0.15.0 and 0.16.0 do with a file at version 2:** **refuse it** (M-3, before any write, naming the program that made it: this is why 0.16.0 is a release of its own). **What 0.14.0 and older do:** open it, and **are expected to** fail on the first write to `repositories` (`NOT NULL constraint failed`) — **to be shown on a real 0.14.0 binary before the release** (the notes must say what was seen, not what is expected). *Not confusing:* the way back from 0.17.0 is **a copy taken before the act**, and the refusal sentence and the notes say so in one place.

### S-5. The program makes no copy
- **Decision 3.** A copy of the database is a second file of password hashes, token hashes and sign-in provider links, **created beside the first by a program that nobody asked to**, in a directory whose backups, permissions and clean-up are the operator's; it needs room the check (M-5) does not count; and "never delete a user's data" means the program could not remove it either. **The operator's own backup is the right place**, and the preview says what to do and **how much room the migration itself needs**. *The alternative (a `VACUUM INTO` copy beside the file, `0600`, left for the operator to delete) is a real one and is recorded here as not chosen.*

### S-6. What this changes, and what it does not
- **For an operator:** the first start of 0.17.0 on a 0.14.0–0.16.0 file **is refused with the one sentence**; they take their copy and run the command; **nothing else changes** (the corpus must show every real file landing on the fresh fingerprint of version 2, and the equality look the replies equal, as for 0.15.0). **For a person on a page or in the API: nothing.**
- **Not here:** PostgreSQL and MariaDB, the second connection, the lifecycle of organizations (RFC 015), the case-insensitive uniqueness of repository *names*, a retention for the account log, a sequence column.

### Order of work (three packages, each read before the next)
1. **F — the contract and the golden (no file change):** the corpus gets version 2's golden **written from the amendment (the fingerprint of a fresh schema built by hand from S-1 and S-2, `fingerprint.py` first), the labelled variants for the collisions (an organization role whose key equals an account's; two organizations that differ by case; a repository owner that equals an account), each **with a reader** (the corpus script's self-test).** *Runs on 0.16.0's code; ships nothing.*
2. **G — migration 2 and the command:** the rebuilds and triggers, `handle_taken` on keys, the runner's third way (M-9 refusal made the real sentence), `database upgrade` with its preview, two messages (English and Japanese; I read the Japanese), the corpus run on every file (18 + 2 + the version-1 fresh file → version 2 fresh), a failpoint at every statement, a **real 0.14.0 on a version-2 file** (S-4), the collision count.
3. **H — the candidate:** the looks as for 0.15.0 (equality, upgrade from the released 0.16.0 **by the command**, the refusals by 0.15.0 and 0.16.0 binaries, the way back by the copy), the notes, the Japanese.

### Verification against the philosophy (2026-12-28; each decision, and what it changed)
| Principle | Decision | Result |
|---|---|---|
| Less is more | no sequence column; no retention; no cross-table constraint; **no change of ties** | **Taken away: IS-131's fourth item (deferred to the second engine) and the unique-check-as-constraint. *(verified, D-255:)* the replacement of `rowid` ties by a random unique value is withdrawn: it would have changed the order a person sees and could have signed out the session just made.** |
| Clean | one function makes every key; no SQL `lower()` left | Stands; **the last engine-specific fold is gone.** |
| Safe | the one-way migration is an act, with a preview, a lock and a room check | **Chosen over the automatic run (the alternative is the 0.15.0 way, and is the simpler one: recorded in decision 2).** |
| Safe, secure | the log cannot be changed by the engine | Stands; **the rebuild rule keeps it from being a trap for the next kind of event.** |
| Robust | every step one transaction, safe to run again; a failpoint at every statement | Stands (M-2 to M-4). |
| Not confusing | one refusal sentence, one command, one preview; a collision is counted as accounts' are | Stands; **the sentence names the way back as a copy, once.** |
| Long-term stability | a one-way door opened once, after a release that refuses it | Stands; **0.15.0 and 0.16.0 refuse version 2; 0.14.0 and older fail loudly (to be shown).** |
| Nothing new to attack | no input of a person reaches the command; the preview prints a path and numbers; `applied_by` stays validated | Stands. |
| Accessibility, i18n | two catalog messages, English and Japanese; numbers as values | Stands; I read the Japanese. |
| Verified in the code | `handle_taken` scans; no production writer of the organization tables; `account_events` is `INSERT`-only; `rowid` ties; the lock's coverage | **All five read in the code; the second and the fifth changed the scope; *(verified, D-255:)* the fourth was tried and was the other way round (a `VACUUM` keeps the relative order), so S-3 is withdrawn.** |
