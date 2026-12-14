# RFC 016 stage 1, handoff 4b (0.13.0 step D2b, the rest): the authorization read again under the lease; the comment cursor; one test convenience — Implementation Handoff (v1)

| | |
|---|---|
| Document | **What D2b left open**, decided: **T3 (R-3) with option A**, the **comment cursor with option (a)**, and **`RepositoryStore::create` off the trait's required methods**. Small and local; **no new design is left to you except the signature of the re-check**, and its constraints are below. |
| Status | Written 2026-12-14 (SCHEDULE D-218). D2b is read and approved (`.git-exclude/reviewed/stage-1-whole-ops-2-review-v1.md`); tip `59ddfa1`. Tag and publication are not part of it. |
| Basis | RFC 016 Amendment 1 R-3 and §9 item 2; the D2b package §3.3, §5, §6, §10; threat model RR-26 and C-23k. |
| Audience | Dev team. **One review-request package at the end, then stop.** |

**Rules as before.** In a sequence of requests every answer is as today (the equality look, 0.12.2 against this build: equal). No schema, no file change, no dependency, no setting, **no new sentence for a person** (a refusal after the lease is **the answer the same refusal gets at the door**). Red first, then green; the D2a and D2b method; capped, one at a time, one core; one window for a run that compiles, then CI. Nothing pushed by you.

## F1. The comment cursor: (a)

`?after=<time>.<id>` is a person's value. **A time above `i64::MAX` is a malformed cursor: `parse_cursor` (in `planeter-transport/src/reviews.rs`) refuses it as `BadCursor`, the answer a malformed cursor gets today.** The store never sees such a time, and **`comment_threads` loses its last cast** (`t as i64` becomes `to_db(t)?`; a time that does not fit is `Invalid`, like everywhere). This changes the answer to **one request no client of ours makes** (the server builds every cursor it hands out from a stored time); it is the one deliberate change of an answer in a sequence in this release, and **the package says so in a sentence**. Tests: a cursor with a time of `u64::MAX` and one of `i64::MAX as u64 + 1` are `BadCursor` over HTTP (the existing answer, status and code, compared with a cursor of letters); a cursor with `i64::MAX as u64` and a real one are as before; the engine refuses a bound above `i64::MAX` as `Invalid` (the integers test grows by that site). **The equality look is unchanged** (no cursor that is not ours is in it).

## F2. R-3, option A: the grant is read again after the lease is held

**The rule (Amendment 1 R-3, unchanged): no act begins after a revocation is committed.** The finding of D2b: the grant is read in `planeter-web` at the door, **before the body is uploaded and before the lease is waited for**, and never again; the window is the upload and the waits, not only `lease_wait`. **Four paths:** propose (`ProposeService::accept`), export (`ExportService::fetch`), delivery confirm (`DeliveryService::confirm`), recovery (`RecoveryService::run`, the administrator's, not the unattended one). **Unchanged, said once:** creation's import (it re-asks before its lease, on a repository nobody else knows), `resume`, the start-up completion, the operator's commands (the shell is the authority), the reads, and the lease-free writes (comments, decisions, close, hide).

**What each path does.** **Right after the lease is held, and before anything is journalled, derived, sent or run**, the service calls **a re-check handed in by the web layer**; if the re-check refuses, the lease is released and the request ends with **the web layer's own refusal value, answered exactly as the door answers it**. Where it stands:

| path | the re-check stands | what a refusal leaves |
|---|---|---|
| propose | **at the spot of D2a's re-read of the proposal** (after the lease, before the driver and the intent) | nothing: no intent, no accept, no flag; the uploaded artifact is removed as for any refused push |
| export | after the lease and **before the first byte or any object is made** | nothing sent |
| delivery confirm | after the lease and before its re-read of the delivery's row | the delivery stays as a refused request leaves it (staged: say what that is) |
| recovery (administrator's) | after the lease, before the witnesses are re-read | no recovery record is begun (**say so, or say what begins before it and why that is harmless**) |

**Constraints on the signature (the rest is yours):**
1. **The same function as the first check**, called again **with the same principal** (the handler builds a closure over `ReadService` and the principal it already holds). **No second rule, no copy of the rule in the transport**; the transport holds no principal, credential or grant.
2. **`planeter-transport` names no web type.** The re-check's refusal is **the caller's own value**, carried through the service's error (a generic parameter, or a variant that holds it; your choice, shown in the package) and answered by the handler as at the door. **No new variant that carries a sentence.**
3. **Called every time, not only when the wait was long**: the window includes the upload. **Exactly once per act, after the lease.** An unattended recovery (after an incomplete accept; at start-up) and the start-up completion pass **no** re-check (there is no person); that is a type, not a flag (an `Option`, or a different method).
4. **Where a path takes more than one lease in one act, the re-check is after the first**; say if there is such a path.
5. The check at the door **stays** (it refuses early and cheaply, before the body is read).

**Tests (deterministic, as D2a's: a stand-in that holds the lease; no luck):** for **each of the four paths**: a second caller waits for the lease; **the grant is revoked while it waits** (through the real store); the first caller releases; **the second is refused with the answer the door gives a revoked person, and nothing reaches prikk** (propose: the pending set and the intents are as before; export: no byte; confirm: the delivery is unchanged; recovery: no run). **A control for each**: the grant is not revoked, and the act is as always. **A revoked grant that was revoked before the door** is refused at the door as today (unchanged test). **Red first**: the four tests are shown **red on the current build** (the act goes through), then green.

**If a path needs more than the re-check** (a new argument through layers beyond the service and its handler; a rule in the store), **stop and say which.**

## F3. `RepositoryStore::create` leaves the required methods

It has no caller outside tests, and a third-party store would have to implement a method only tests use. **It becomes a provided method of the trait** (`reserve` with no limit, then `mark_ready` with no events; the error a taken id or name gives is `Conflict(Rule::RepositoryId / RepositoryName)` as today), **documented "for tests: a ready record in one call"**, and **the engine's own `create` is deleted** (with its `unreachable!`). The ~180 test call sites **do not change.** `RecoveryStore::get` and `DeliveryStore::all` stay as D2b kept them.

## Evidence
1. Commits by task (F1, F2 per path, F3); **red then green** for F1 (the cursor tests) and for each path of F2.
2. **The equality look, 0.12.2 against this build: equal; the way back; the configurations subset** (as D2b: same scripts). **Add one request to the look's script for F2's door** (a revoked person refused at the door is the same as before)? **Not required**; say if the existing script already has one.
3. Every existing test passes with at most a signature change; the tests changed, and why (the handlers' and services' tests that call `accept`, `fetch`, `confirm`, `run` change by one argument).
4. Layering, pin-check, package keys, fmt, clippy `-D warnings`, doc `-D warnings`.
5. The public items changed (for "For crate users"): the four service methods' signatures, `create`'s new status, `parse_cursor` if public.
6. Heat as before.

## Stop conditions
- a path needs a design beyond the re-check (F2 last paragraph);
- a refusal after the lease would need a sentence the door does not have;
- a path takes a lease where no principal is known and an act of a person follows (say which).

## Non-change scope
The accounts (handoff 5), the schema version, a second connection, the threat model (**mine: I move the residue**), STATUS, SCHEDULE, ledgers, RFCs, the CHANGELOG, version, date. **No tag, no publication, no push.**

**Final reply: the review-request path only.**
