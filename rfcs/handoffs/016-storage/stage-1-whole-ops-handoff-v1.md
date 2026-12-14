# RFC 016 stage 1, handoff 3 (0.13.0 step D2a): the conformance suite, and the whole operations of proposals and reviews — Implementation Handoff (v1)

| | |
|---|---|
| Document | **Step D2a of 0.13.0.** The first half of D2: **the conformance suite** (racing callers, a planted race that must turn it red) and **the operations of the proposal and review stores made whole** (Amendment 1 §2.2, §2.3, §3). The accounts, repositories, stages, deliveries, key events and recovery are **D2b (handoff 4)**, after my read of this one: this handoff fixes the pattern, and the pattern should be read before it is repeated eleven times. |
| Status | Written 2026-12-14 (SCHEDULE D-216). D1 is accepted: CI run `49182510496` green on every job (the publish dry run runs at step E). Tag and publication are not part of it. |
| Basis | RFC 016 Amendment 1 (`rfcs/accepted/016-storage.md`): §1 (R-1 to R-4, the invariants I-1 to I-6), §2.2, §2.3, §3 (the order of a close and an accept), §6 (the suite), §7 (what changes only in a race); audit `audit-v1.md` §2 and §3 (IS-118 a to c). |
| Audience | Dev team. **One review-request package at the end, then stop.** Stop earlier only at a stop condition below. |

**The rules of this package.** **In a sequence of requests every answer is as it is today**: the equality look, 0.12.2 against this build, is **equal** (its script already makes comments, hides, decisions, closes and pushes), and every existing test passes with at most a signature change. **Answers change only when two callers race**, and each such change is a row of Amendment 1 §7 that this handoff closes (a push racing a close; a second push racing the first; a decision racing a close; two moderators racing). No schema, no file change, no new dependency, no new message (**an answer a person already gets is used; if a race needs a new sentence, stop**). **Each race is shown red on today's operations before it is shown green.** Where the work shows something wrong that this handoff does not close, list it.

## T1. The conformance suite (RFC 016 D-4)

**Where it lives.** In `planeter-store`, behind a `conformance` feature (it names no engine); the engine's tests run it. Account traits live in `planeter-auth`: **the account part of the suite is D2b's**; the harness you build here must be usable for it.

**What it must be:**
1. **A fresh world per test**: a closure the engine supplies, returning the stores under test (over one database, so that foreign keys hold). Two ways to race, **both required**:
   - **threads on one handle** (what the server does: one connection, one lock), and
   - **two handles on one file** (`Stores::open(path)` twice on a temporary file: what an operator command beside the server does, and what a second connection will do later). **This is the test that matters:** one handle serialises everything behind its mutex and proves little.
2. **Racing means:** N threads (start with 8) released together on a barrier, each calling the operation under test, **repeated for a fixed number of rounds** (start with 50), each round on fresh data. A round passes only if the contract's postcondition holds; the first failing round fails the test and prints which. **Finite and capped**: the whole suite for this handoff runs in under a minute on one core, and says so. It must also be meaningful on **one core** (threads still interleave on `yield_now` and on the database's lock); do not rely on parallel speed-up.
3. **A planted race that must turn it red** (the proof that the suite sees what it is for): a decorator, in the suite's own tests, that implements one operation as two calls with a yield between them (for example `leave_open` as a read, a yield, then an unconditional update). **A test runs the suite on the decorated store and asserts that it fails** (`catch_unwind`, and the failing message names the postcondition); **keep that failure message as a log.** A suite that cannot fail is not a suite.
4. **The invariants of Amendment 1 §1 that already hold**, each tested **as they are**, before anything changes (if one is red, **stop**: it is a finding, not a task): **I-1** one delivery in flight per repository (racing `start`); **I-2** one open intent per (repository, artifact) (racing `open_or_resume_intent`); **I-3** one account per handle key (the account part: **D2b**, note it); **I-4** an identical artifact is one revision per repository, and a proposal's revisions are numbered 1, 2, … once each; **I-6** comments, the moderation log and the decision history are refused by the engine when updated or deleted (a direct `UPDATE` and `DELETE` through the test-support connection fail). I-5 is the accounts' (D2b).

## T2. The operations (each: red first on today's code, then whole)

For each, the contract is binding; **names and exact signatures are yours, shown in the package** (R-1: an enum named for the operation, `Conflict` and never `Backend` for a racing loser; no nested `Result<Result<…>>`).

| # | Operation (Amendment 1) | Contract; and the race the suite must show red on today's code |
|---|---|---|
| 1 | **`leave_open`**, one operation replacing `leave_open` and `leave_open_observed` (callers: `proposals.rs` about 557 and 829): `(change, to, reason, now, retain_until, expect_revisions: Option<u32>) -> Left \| NotOpen(state) \| NotFound \| RevisionsChanged` | Moves a proposal **from open** only, and, when `expect_revisions` is given, only if it has exactly that many revisions. **Race:** a close and a landing together: exactly one `Left`, the other `NotOpen(state)` naming the state it found. **Race, two handles:** `leave_open` on a deferred transaction today. |
| 2 | **`open_or_resume_intent`** | At most one open intent per (repository, artifact digest) (I-2). **Race:** N callers for one artifact all get **the same** intent id, and the attempts add up to N. |
| 3 | **`record_revision`** replacing `complete_intent_with_revision` (caller: `propose.rs` about 1078): `(intent, target: a new proposal or an existing one, revision, now) -> Recorded{seq} \| IntentNotOpen \| ProposalNotOpen(state) \| NotFound` | **In one transaction:** the intent is open; the target proposal is **open**; **the `seq` is assigned here, as the next number**; the revision is written; the intent closes. The `seq` the caller computed earlier (`plan.next_seq`) **is used for the quota and nothing else**: **read the caller and say in the package where else it was used; if it was used to name or order anything before the accept, stop.** **Races:** (a) two pushes to one proposal at once: both `Recorded`, `seq` 1 and 2, **no `Duplicate`** (today the loser fails after its accept and the repository is flagged: IS-118 b); (b) a push racing a close that expects 0 revisions: exactly one wins, `(Recorded, RevisionsChanged)` or `(ProposalNotOpen, Left)`, never a revision on a closed proposal (IS-118 a). |
| 4 | **`abandon_intent`** `-> bool` | Only an open intent; repeating it changes nothing. |
| 5 | **`usage`** | **One snapshot**: a reader racing a writer that adds a proposal with its revisions sees all of it or none, never part. (Two handles.) |
| 6 | **`record_decision`** `-> Recorded \| ProposalNotOpen(state) \| NoSuchRevision` (caller: `reviews.rs` about 526) | One immediate transaction: the proposal is open and the revision exists; the old decision is copied to the history; the new one is written. **Race:** a decision racing a close: never a decision recorded after the close (IS-118 c). |
| 7 | **`hide_comment` / `unhide_comment`** `-> Done \| AlreadyInThatState \| NotFound` | The state changes only if it is not already so, and **the log entry is written only then, in the same transaction.** **Race:** two moderators hiding one comment: one `Done`, one `AlreadyInThatState`, **one** log entry. |
| 8 | **`decisions_on(pairs)`** and the comment and moderation reads | **One snapshot; one answer per distinct pair, in the order (proposal, revision)**. **Read every caller and say whether any relied on a repeated pair's duplicates or on the unspecified order; if one did, stop.** |

**The services keep their answers.** For each operation the caller maps the outcome to **the answer it gives today**: `NotOpen(state)` and `ProposalNotOpen(state)` to the existing `ProposeError::ProposalNotOpen(state)` and the proposals service's existing refusal; `NoSuchRevision` to the existing unknown-revision answer. **The early checks stay** (`propose.rs` about 700, `reviews.rs` `own`): they give the same refusals in the same order in a sequence; the new conditional operation is the guard that closes the race behind them.

## T3. The order of a close and an accept (Amendment 1 §3), in `propose.rs`

1. **Before the accept, under W**, the proposal is read again; closed or landed, the push is refused at once with `ProposalNotOpen(state)`, and **nothing reaches prikk**.
2. **A close or landing during the accept is not held up** and takes no lease. When the accept finishes and `record_revision` answers `ProposalNotOpen(state)`: **the intent is abandoned; the artifact's bytes are kept under the normal retention** (as an incomplete accept's); **no recovery flag is set**; the pusher gets `ProposalNotOpen(state)`. `IntentNotOpen` is treated as today's failed record (`Incomplete` with cause `Recording`, the repository flagged).
3. **Shown by a test** (Amendment 1 §9, item 3): after such a refusal, the patches prikk accepted are pending in the repository **and recovery and the pages read them as they read an incomplete accept's** (name the two readers you checked). **If they do not, stop: the amendment is reopened.**
4. The race is made deterministic as the 0.12.2 tests were: **a test seam that performs the close at the exact instant** (between the accept and the record), not threads and luck. No seam that production code can reach beyond what the services already have; say what you used.

## Evidence
1. Commits by task; **the red run of each race on today's operations and its green run** (T2 table), the suite's planted-race failure message (T1.3), and the invariant tests' green runs (T1.4). 2. **The equality look 0.12.2 against this build: equal** (same script, same normalization table), and **the way back** (0.12.2 opens the database this build used; `integrity_check` ok; `sqlite_master` identical; `user_version` 0) **and the configurations table of the first D1 fix still equal** (the schema steps are not touched: say so, and run the cheap subset). 3. **Every existing test passes with at most a signature change**; list the tests you changed and why. 4. The T3.3 test. 5. Layering green; fmt, clippy `-D warnings`, doc `-D warnings`. 6. The public items removed or changed in published crates (for the candidate's "For crate users"). 7. **Heat:** a run that compiles waits **one** window of at most 60 minutes, then CI compiles (D-189); the suite's racing runs are finite and capped, **one at a time**, niced, one core, stop at 95 °C; no whole-suite run here; own images and containers by name, never `prune`.

## Stop conditions (stop, say which, do not redesign)
- an invariant test of T1.4 is red on today's code;
- the `seq` computed before the accept was used for something other than the quota (T2.3);
- a caller relied on `decisions_on`'s duplicates or order (T2.8);
- the leftover patches of a refused push are not read as an incomplete accept's (T3.3);
- a race needs a new sentence for a person;
- a race the suite cannot make red on today's code (say why: then the operation was already safe, and that is a finding too).

## Non-change scope
D2b (accounts, repositories and the rest: handoff 4), the schema version, a second connection, IS-122 to IS-127, the CHANGELOG, the version bump and the date (step E). **No edit of STATUS, SCHEDULE, ledgers, RFCs, the threat model or the security review** (mine). Nothing sent upstream. **No tag, no publication, no push.**

**Final reply: the review-request path only.**
