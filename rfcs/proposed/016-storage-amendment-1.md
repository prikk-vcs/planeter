# RFC 016 — Amendment 1 (proposed): stage 1 as it will be built

**Status.** **Proposed 2026-12-13 by the architect, for the owner's acceptance** (SCHEDULE D-198: the owner accepts it before the first 0.13.0 handoff, as RFC 016 itself). Nothing in `crates/` changes until it is accepted. On acceptance this text is appended to `accepted/016-storage.md` as "Amendment 1" and this file is removed (the way RFC 013's amendments stand).
**Basis.** The accepted RFC 016; `rfcs/handoffs/016-storage/audit-v1.md` (step A; its §8 is the list this answers); `scope-0-13-0-v1.md`. **Everything here was read in the code on 2026-12-12 and 2026-12-13; nothing was compiled or run.** What the handoffs must still read before they build is listed in §9.
**Touches.** The same crates as RFC 016, and **one more**: `planeter-store-sqlite` is a published crate (§4).

## What the owner is asked

To accept, or to change, the decisions below. They are the ones that fix the interface that PostgreSQL and MariaDB will be held to. **The ones that decide what a person can see are few, and they are all about a race (§7): in a sequence of requests every answer is as it is today.** The rest is how the code is cut.

## 1. Four rules the whole catalogue follows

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

## 2. The catalogue: whole operations, store by store

**Names are proposals; the contract binds.** A handoff may change a name and no contract. Operations not listed (single reads, single statements that name one row) are **moved as they are**, with their contract written in the trait. **An operation with no caller outside tests is removed** by the handoff, and named in its package. The known one is the unconditional `SessionStore::create` (today only the base of `create_for` and of tests); **`create_for` becomes the only way to make a session.**

### 2.1 Repositories, membership, revision
| Operation | Replaces | Contract: what is atomic; what racing callers get |
|---|---|---|
| `reserve(record, owner_limit: Option<u64>) -> Reserved \| IdTaken \| NameTaken \| OwnerAtLimit` | `count_owned` then `reserve` (IS-119) | One transaction: the limit is checked **in** the reserve. Of several callers for the last place, one is `Reserved`. A loser of the id or the name is told which. |
| `mark_ready(repo, key_events)` | `mark_ready`, then the key events in another call (`creation.rs` 1139/1150; the backfill at `keys.rs` 300-355) | Ready and its first key events together, once. A repository is never ready and unlabelled at a moment the backfill can see. |
| `rename(repo, owner, name) -> Renamed \| NotFound \| NotReady \| NameTaken` | `rename` (row count unchecked) | Renames a ready repository only; the loser of a name is `NameTaken`. |
| `grant_at_least(user, repo, role)` | `grant_user` (no transaction; already raced by the operator process) | One statement: the stored role becomes the greater of old and new by `Role`'s order, never lower. |
| `bump(repo) -> u64` | `bump` (write, then read) | Returns the value **this** call produced; two callers never get the same value. |

### 2.2 Proposals (`ChangeStore`)
| Operation | Replaces | Contract |
|---|---|---|
| `leave_open(change, to, reason, now, retain_until, expect_revisions: Option<u32>) -> Left \| NotOpen(state) \| NotFound \| RevisionsChanged` | `leave_open` and `leave_open_observed` (one operation, not two) | Moves a proposal **from open** to landed or closed, only if it is open and, when asked, has exactly *k* revisions. Of a close and a landing racing, one wins and the other is told the state it found. |
| `open_or_resume_intent(…) -> Intent` | the same, deferred read then write | At most one open intent per (repository, artifact) (I-2). Callers racing for one artifact all get **the same** intent; each adds one attempt to it. |
| `record_revision(intent, target, revision, now) -> Recorded{number} \| IntentNotOpen \| ProposalNotOpen \| NotFound` | `complete_intent_with_revision` (the intent's UPDATE had no `state='open'`, the proposal's openness was not checked, the **number was chosen by the caller**) | In one transaction: the intent is open, the target proposal (new, or an existing one) is **open**, **the number is assigned here** as the next one, the revision is written, the intent closes. The number the caller derives earlier is for the quota only (IS-118 a, b). |
| `abandon_intent(intent, now) -> bool` | the same | Only an open intent; repeating it is harmless. |
| `usage(repo, principal, now)` | the same, several reads | **One snapshot**; the propose quotas rest on it. |

### 2.3 Reviews (`ReviewStore`)
| Operation | Replaces | Contract |
|---|---|---|
| `record_decision(d) -> Recorded \| ProposalNotOpen \| NoSuchRevision` | `record_decision` (open was checked in the caller's `own`, not here; IS-118 c) | One immediate transaction: the proposal is open and the revision exists, the old decision is copied to the history, the new one is written. |
| `hide_comment` / `unhide_comment -> Done \| AlreadyInThatState \| NotFound` | the same (the UPDATE had no state condition) | The state changes only if it is not already so, and the log entry is written **only then**, in the same transaction. Two moderators racing: one entry. |
| `decisions_on(pairs)`, comment and moderation reads | the same | **One snapshot; one answer per distinct pair, in the order (proposal, revision)**; the handoff reads that no caller relies on a repeated pair's duplicates. |

### 2.4 Key events, stages, deliveries, recovery, leases
| Operation | Contract |
|---|---|
| `KeyEventStore::record_if_none(repo, events) -> bool` (was `record_all_if_none`) | All the rows or none, in one immediate transaction; `false` if the repository had any. |
| `StageStore::put(limits)`, `claim` | **Whole operations with the contract stated** (today safe only by `IMMEDIATE`): the limits are checked in the same transaction as the insert; of several claimers of a stage, one wins. |
| `StageStore::remove_if_expired(stage, now) -> bool` | Replaces the sweep's `expired` then unconditional `remove` (`creation.rs` 1180/1191): removed only if it is still staged and expired. |
| `DeliveryStore::start(limits)`, `advance(from, to)` | Contracts stated; **`advance`'s UPDATE gains `AND state = from`**, so that it is safe by itself on any engine and not only under `IMMEDIATE`. I-1 holds under racing starts. |
| `RecoveryStore::get`, `recent` | One snapshot each (the N+1 reads become one). |
| `LeaseRecordStore` | Unchanged. **At shutdown the records are cleared last** (§5). |

### 2.5 Accounts, sign-ins, tokens (moved from `planeter-auth`, RFC 016 D-2)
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

## 3. The order of a close and an accept (IS-118 a; audit §8.2)

**Decision: no new lease. The record is conditional; the push is told.**
- **Before the accept**, under W, the proposal is read again; closed or landed, the push is refused at once, and nothing reaches prikk.
- **A close or a landing that comes in during the accept** is not held up (a moderator never waits for an accept's deadline). It wins its own conditional operation. The accept then finishes, and **`record_revision` answers `ProposalNotOpen`.**
- **Then:** the intent is **abandoned**; the artifact's bytes are kept under the normal retention, as for an incomplete accept; **no recovery flag is set**; the pusher is told *the proposal was closed while the push was received* (the answer of the closed-proposal refusal, no new text unless the wording does not fit; if it does not, the Japanese line is read by me as usual).
- **What stays:** the patches prikk accepted are pending in the repository and cannot be taken back. They are what an incomplete accept leaves, and **the handoff shows that recovery and the pages read them as such** (§9, item 3). **This is the one decision of the amendment with a visible consequence**, and it is only visible in a race.
- *Why not a lease on close:* a lease on every close couples a quick act to the longest operation in the system, for a rare case that the conditional record already makes safe.

## 4. Crates, the error, and how the binary opens the store

- **`planeter-store`:** records, interfaces, `StoreError`, and **the conformance suite** (§6) behind a `conformance` feature. **Nothing about an engine.** The account, token, session and event **records and interfaces** move here; algorithms and rules stay in `planeter-auth`.
- **`planeter-store-sqlite`** (new): the engine: `SqliteDb`, every SQL statement, the schema steps as they are today. **Only this crate names `rusqlite`**; a layering test says so and is **red before the move** (scope step C). `SqliteDb::lock` is not public.
- **How it is opened:** the engine exposes **one function that returns every store at once** (`Stores`: the 14 interfaces over one database). `main.rs` and **every operator command call that one function**; no one names a SQLite type. When PostgreSQL comes, the **binary** chooses by configuration in one place (RFC 016 D-7); it names the engine's crate, never a driver.
- **A twelfth published crate is a change to the release chain.** It touches `docs/RELEASING.md` (the publish order: after `planeter-store`, before `planeter-core`), `tools/boundary-check/tests/layering.rs`, `tools/package-keys/check.sh`, `tools/tests/gates.sh`, and the CI publish dry run. **The handoff lists each; the candidate runs the dry run on CI, and I decide then whether the release rehearsal is needed** (the scope assumed it was not).

## 5. The door for blocking work (D-6), and how it is kept true

- **One door:** `blocking(f)`, the one function that moves a store call off an async worker. `api.rs:585` and `authn.rs` each have their own today; they become one, in one place.
- **The two calls found on a worker move through it:**
  - `DeliveryService::titles` becomes a blocking call that the handler reaches through the door;
  - `DeliveryGuard::drop` hands its `advance` to the door (`spawn_blocking`, from the runtime that is dropping it). If the process dies first, **the start-up sweep of non-final deliveries already finishes it.**
- **Shutdown:** `clear_own_records` runs **last**: after the signal, after in-flight work has drained or its grace has ended, and **through the door**. It is the answer to the audit's unsure item (a write running while its lease record is already gone).
- **The test that keeps it true:** the web tests' stores are wrapped by a **guard that fails when a store method is called on a runtime thread outside the door** (the door sets a thread-local; a thread with no runtime is allowed). **A planted call from a handler turns it red, and the red run is kept as a log.**

## 6. The in-memory implementations, and the conformance suite

- **All 14 in-memory implementations are retired.** None is used in production, none gives a test anything SQLite cannot, and **they already differ from SQLite in what they answer** (audit §5: no foreign keys, no append-only triggers, another order of checks, unordered listings). Tests use one shared in-memory SQLite (the wiring of `review_store.rs:56-75`, as one helper in the engine crate); **a test with racing callers uses a temporary file.**
- **`inject_failure` stays on the traits for 0.13.0.** Moving the seams into a decorator in test support is right and is **not** done here: one risk per release. It becomes its own small step (an IS row when this is accepted).
- **The suite** (RFC 016 D-4) runs **every operation of §2 and every invariant of §1**, and **racing callers**:
  - threads on one handle (what the server does);
  - **and two handles on one file** (what an operator command beside the server does), which tests atomicity across connections **today**, on SQLite, before any pool exists;
  - the racers start together on a barrier; a round is repeated a fixed small number of times; **finite and capped** (D-189).
- **The planted race:** a decorator that makes one operation two calls with a yield between **must turn the suite red**; the red run is kept as a log, as the 0.12.2 rows were.

## 7. What changes, and only in a race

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

## 8. What this does not do

- **No change of the file:** no table, column, index, trigger or marker (the schema version is the release after 0.13.0, D-198).
- **No second connection** (its own release, measured); **no PostgreSQL**; no new dependency, setting, page or message.
- **Not here:** the sequence column for ties, `account_events`'s trigger, the seams' move (§6), prikk's floor (IS-122 and IS-108 are separate).

## 9. What the handoffs must read before they build (not read yet)

1. **`AccountService`'s transactions one by one** against §2.5: the audit lists them; the catalogue is drawn from the list and the methods, not from every line of SQL.
2. **Each lease-taking path's order** of authorization and lease (R-3): which already re-read, which must move.
3. **That recovery and the pages read a closed proposal's leftover pending patches** as they read an incomplete accept's (§3): shown by a test, or the amendment is reopened.
4. **Which operations have no production caller** (`SessionStore::create` is known; `RepositoryStore::create` and others are not yet read) and go.
5. **That no caller relies on** `decisions_on`'s duplicates or on today's tie order beyond what the trait will state.

## 10. Order of work (unchanged from the scope)

C: the equality look proven on **0.12.2**'s baseline (the scope said 0.12.1; 0.12.2 is released), the red layering test, and the **move** into the two crates with no change of logic; stop. D: §2 to §6, with the suite, the retirement and the door; stop. E: the candidate.
