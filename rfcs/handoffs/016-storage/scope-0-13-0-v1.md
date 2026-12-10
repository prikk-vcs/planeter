# 0.13.0: the storage behind one interface — scope, schedule and design order (v1)

| | |
|---|---|
| Document | The careful scope of 0.13.0 (RFC 016 stage 1), the order of the work, and what is designed before any handoff. **For the owner's decision, not a handoff.** It replaces the 0.13.0 part of `rfcs/handoffs/010-upstream-and-supply-chain-maintenance/scope-after-0-12-0-v1.md` once the owner decides. |
| Status | Written 2026-12-10 (SCHEDULE D-197), on the owner's word: *"Schedule first and design first. Scope 0.13 carefully with my fundamental philosophy kept in mind."* **Decided by the owner on 2026-12-10 (D-198): *"Yes on both."*** The schema version goes to the release after 0.13.0, and Amendment 1 is the owner's to accept before the first handoff. |
| Basis | RFC 016 (accepted 2026-12-04, D-168, D-169); the scope of 2026-12-07 (D-186, D-187); **the code as read on 2026-12-10** (below; reading only, nothing compiled or run). |

## The philosophy, as it decides here
*Finally clean, safe, secure, robust and sophisticated; an interface must not confuse; less is more; long-term stability; the development machine is not overheated by us.*

1. **The storage is what every request stands on.** A mistake here is a mistake everywhere, and it is silent: a race shows up as a lost write months later, not as a failed test. So **design comes before code, and every step can be stopped and shown.**
2. **One risk per release.** The scope of 2026-12-07 put four things in 0.13.0: the interface, the engine crate, the conformance suite and versioned migrations. Two of them are different kinds of risk:
   - **moving code behind an interface** risks *behaviour* (a race, a changed answer), and is undone by going back to the old binary;
   - **giving the file a schema version** risks *every installation's data*, and is undone only by restoring a backup.

   Shipping them together loses the cheap way back for the first. **This scope separates them (question 1).**
3. **"No change of behaviour" is shown, not said.** It is a tool in the tree that compares a seeded installation's pages and API before and after, built and proven on 0.12.1 *before* the refactor starts.
4. **Less is more.** 0.13.0 adds no setting, no page, no dependency, no table and no column. Nothing a person can see changes.

## What the code is today (read 2026-12-10)
- **One `rusqlite::Connection` behind one `Mutex`** (`planeter-store/src/sqlite.rs`, `SqliteDb`), shared by the server's every store; `SqliteDb::lock` is public.
- **14 store traits, 108 methods** (10 traits in `planeter-store`, 4 in `planeter-auth`), each with a SQLite and an in-memory implementation (**14 in-memory implementations**; about 90 source and test files name them).
- **31 `CREATE TABLE` and 9 `CREATE TRIGGER` statements** in two crates (RFC 016 counted 27 and 8 on 2026-12-04; 0.12.x added to them). **No schema version**; 11 one-off schema steps (`ensure_column`, the 0.12.x rewrite and its `pending_rewrite` marker, others).
- **Transactions in three styles:** deferred `transaction()` (`change.rs` ×4, `review.rs` ×3, `key_events.rs`), `Immediate` (`delivery.rs` ×2, `stage.rs` ×2), and a hand-written `BEGIN IMMEDIATE` helper (`planeter-auth/src/sqlite.rs`, used by the account service and the operator commands).
- **SQLite named above the store:** `AccountService` holds `SqliteDb` and runs cross-table transactions itself; `planeter/src/main.rs`, `operator.rs`, `operator_account.rs` and `operator_token.rs` open `SqliteDb` and build the SQLite stores by name; the operator commands run **beside a running server** (another process, relying on `BEGIN IMMEDIATE` and the busy timeout).
- **Database calls on request threads** *(corrected 2026-12-10 by the audit, D-200; the first version of this line was wrong)*: **almost none.** The signed-in person, the header name and the read gate already run on the blocking pool (`planeter-web/src/authn.rs` `principal` goes through `blocking`). While serving, exactly **two** database calls run on an async worker: the proposal titles of a delivery's report (`deliveries.rs` about 254 → `DeliveryService::titles`) and the drop of a cut-off delivery upload (`DeliveryGuard::drop` → `advance`). Also the lease records cleared at shutdown, and start-up's work before the bind.
- **Two kinds of hidden atomicity**, and the audit must tell them apart:
  - **inside one store method:** several statements are atomic only because the one lock is held (for example a read and then an update in a deferred transaction). These become races when there is more than one connection;
  - **across store calls:** a caller checks with one call and writes with a second. The lock is released between the calls, so **these can race already today**, unless a repository lease or something else serializes them. The audit says which applies to each, and whether any is a defect in a released version (it then gets an IS row of its own and is fixed or told).

## The schedule (an order of steps and stops; no dates)
The order is fixed; how long each step takes is not promised. **Each step ends with something shown, and the next starts only after my read.**

**A. The audit (the architect; reading only, no compile, no heat).** Output `rfcs/handoffs/016-storage/audit-v1.md`. It lists:
- every store method, with its statements and what makes it atomic now;
- every caller sequence of more than one store call, with what serializes it today (a lease, the one lock, nothing);
- every use of SQLite above the store;
- every in-memory implementation and its users;
- the schema's history: each release's database shape, which a later release must adopt;
- **the call inventory of D-6**: each store call and the thread it runs on.

Anything found that is wrong in a released version is reported to the owner at once, not held for the release.

**B. The design (the architect): RFC 016 Amendment 1, "stage 1 as it will be built".** Written from the audit and **shown to the owner before any handoff**:
- the catalogue of whole operations, trait by trait (each with its contract: what is atomic, what two racing callers get, how values are compared, how ties are ordered);
- the crate layout (`planeter-store`: records and interfaces; `planeter-store-sqlite`: the engine);
- one error type;
- how the server and the operator commands open the store without naming the engine;
- which in-memory implementations go and which stay (and why);
- the conformance suite's shape, including racing callers and a planted race that must turn it red.

**C. Handoff 1 (dev team): the equality look, the layering test, and the move.**
1. **`tools/equality-look/` first, proven on 0.12.1:** seed an installation (accounts, tokens, sessions, repositories, proposals with reviews, a delivery, key events), replay a fixed list of page and API requests, and compare bodies byte for byte, apart from the named clock and random-id fields. Run it twice on 0.12.1, where it must report equal, and once with a planted one-word change, where it must report the difference.
2. **A layering test that is red**: no crate but the engine names `rusqlite`.
3. **The move** of the SQLite code into `planeter-store-sqlite` and of the account records and interfaces into `planeter-store`, **with no change of logic**, so the diff is a move.

   The layering test turns green; the equality look reports equal against 0.12.1. **Stop for my read.**

**D. Handoff 2 (dev team): the whole operations and the conformance suite.**
1. **Each sequence from the audit becomes one operation of the catalogue**, with the same answers.
2. **The conformance suite runs on SQLite in CI**, including two callers racing on each atomic operation, and is shown red with the planted race and green without it.
3. **The in-memory implementations are retired** where Amendment 1 says so.
4. The operator commands go through the interface.

   **Stop for my read.**

**E. The candidate**, as RELEASING says, with the evidence below. The release date is written as the last step of preparation (D-194).

## In 0.13.0
Steps A to E. **The database file is not changed:** no table, column, index, trigger or marker is added or removed. **A database that 0.13.0 has used opens in 0.12.1**, and the candidate's look shows it in both directions, on real data.

## Out of 0.13.0, and where each goes (the order of intent; release numbers not promised)
1. **The schema version and the migrations (RFC 016 D-5): the release after 0.13.0, alone** (if question 1 is answered yes).
   - It is the one release in this line that changes every installation's file.
   - Its first migration adopts every shape that the audit (step A) lists.
   - A server refuses a database newer than it knows, in a sentence.
   - The upgrade look runs on real data from 0.12.1 and from 0.13.0, and the notes' first line is the backup.
2. **More than one connection.** One release after that, measured before and after, and shipped only if the measurement says it is worth it. *(Corrected, D-200: D-6 itself, no database call on a request thread, is two call sites, so it moves into 0.13.0, step D. Moving them changes no answer.)*
3. **PostgreSQL (RFC 016 stage 2)**, its dependency tree reported first; then MariaDB; then RFC 014 step 3. The owner's order of D-169 stands: all of stage 1 and stage 2 before step 3.
4. **What a person sees:** IS-112 (tables at 320 px and 200 %), IS-114 (the byte-limit sentences), IS-115 (a) (prikk 0.66.0's set-aside branches on the verify page, which needs the floor at 0.66.0). They go to a small release of their own after 0.13.0, not into a storage release. **IS-115 (b)** is one sentence in `docs/keys.md` and may go in 0.13.0's documents.
5. **prikk's floor stays 0.63.0.** The CI-only trial of 0.66.0 (IS-108) runs beside the work and moves nothing. The floor moves when planeter needs something of prikk, in a release with no other prerequisite moving.
6. **The sui-id 0.98.1 run (IS-109)** is a measurement with no code. It runs beside 0.13.0 when the machine is quiet, and is not part of 0.13.0's candidate.

## Required evidence at the candidate
- **The equality look:** 0.12.1 against the candidate, equal.
- **The way back:** a database used by the candidate, opened by 0.12.1, then by the candidate again, both on real data:
  - `PRAGMA integrity_check` is `ok`;
  - the pages and the API answer as before;
  - the file's schema, read by `sqlite_master`, is identical before and after.
- **The conformance suite in CI**, with its red run on the planted race kept as a log.
- **The layering test.**
- **The release tier once** (capped, D-182, D-189).
- **The rehearsal is not needed** unless the release chain changes (it should not).
- **Japanese:** probably no new message. If any appears, I read it as usual.

## What it costs
- **Machine:** one release tier for 0.13.0, and one for the migrations release, as for every release; my audit costs nothing (reading).
- **Time:** the audit and the amendment are mine and come first. They are the step to watch. Handoffs C and D are the dev team's: C is mostly a move, and D is the real work.
- **Splitting off the migrations** costs one more release and one more upgrade look. In return 0.13.0 can be undone by going back to 0.12.1's binary, and the release that touches every file does only that.

## Questions for the owner
1. **Separate the schema version (D-5) from 0.13.0?**
   - **Yes (recommended):** 0.13.0 moves the code behind the interface and leaves the file untouched, so going back to 0.12.1 is a binary swap. The next release gives the file its version and does nothing else.
   - **No:** the scope of 2026-12-07 as authorized: both in 0.13.0, one release and one look fewer. Going back then needs a backup.
2. **Do you want to see RFC 016 Amendment 1 (step B) before the first handoff, and accept it as you accepted RFC 016?**
   - **Yes (recommended):** it fixes the interface that PostgreSQL and MariaDB will be held to for years.
   - **No:** I accept it myself and you read it when you like.

**The audit (step A) does not depend on either answer**, and I start it on your word.
