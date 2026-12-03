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
