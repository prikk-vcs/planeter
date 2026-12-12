# Release 0.12.2: nothing is removed or granted on a stale answer — Implementation Handoff (v1)

| | |
|---|---|
| Document | A **patch** of three faults in released versions, found by the 0.13.0 audit (`../016-storage/audit-v1.md`) and by reading for this handoff. |
| Status | Written 2026-12-12. The owner authorized this handoff on 2026-12-12 (SCHEDULE D-201). **Tag and publication are not authorized**: they are asked for after the candidate is reviewed. |
| Basis | STATUS IS-116, IS-117, IS-120 (a); SCHEDULE D-199, D-201; `docs/RELEASING.md`. |
| Audience | Dev team. **One review-request package at the end.** Stop earlier only if a design point below turns out wrong: say which and why. |

**The rules of this package.** No feature, no database schema change (**0.12.1 must open a 0.12.2 database**), no floor or pin move, no new setting, no new dependency, no new message expected, no change of what `/api` answers. **Each fault is shown red on the 0.12.1 code before it is shown green.** No test seam that production code can reach, beyond the failpoint the delivery service already has.

**The one idea under all three.** A check and the act that relies on it were two steps, and the act did not ask again. Each fix makes the act itself conditional, so that no caller has to be careful.

## 1. Deliveries: a previous generation is removed only by a completed install (IS-116)

A delivery directory can hold `previous`, the repository as it was. Today four paths can remove it (all in `crates/planeter-transport/src/delivery/mod.rs`):

| Path | How |
|---|---|
| `confirm`, expiry (about line 1343) and failed re-check (about line 1425) | the state change fails because another confirm got there first; `discard` runs anyway. **A double submit is enough**, after a first confirm that stopped or failed `verify`. |
| `confirm`, exchange failure (about line 1465) | `exchange` ignores a failed put-back (`let _ = fs::rename(previous, live)`). Then `previous` **is the only copy of the live repository**, and it is removed. |
| `reconcile_at_start` (about line 1705) | a **database error** reading the repository's record is treated as *repository gone*. After a kill inside the exchange window this removes `previous` and the stage both. |
| `sweep_directories` (about line 1899) | a failure to list the rows is read as *no row owns anything*. It does not remove `previous`, but it fails open. |

The last three were found while writing this handoff; they are far narrower than the double submit, and as bad.

**Design.**
- **D-1. One rule, in one place.** Only the completed install (`done`) may remove a directory that holds `previous`. Every other removal, `DeliveryGuard::drop` included, goes through one function that **refuses** when `previous` exists, or when it cannot tell, and logs that it did. The function that removes unconditionally has one caller.
- **D-2. Whoever changes the state removes the stage.** A caller removes a delivery's directory only if **its own** state change succeeded. If it did not, the caller returns that answer (`NotConfirmable(actual)`), not `Expired` or `Failed`, and counts no metric.
- **D-3. `confirm` reads the row again once it holds the write lease**, and stops with `NotConfirmable(state)` if it is no longer `reported`. D-2 stays the guarantee: cancel and expiry take no lease.
- **D-4. `exchange` tells two failures apart**: *nothing moved* (as today: `failed`, the stage removed) and *stopped in the window* (the put-back failed). The second changes no state, removes nothing, flags the repository and answers `Incomplete`; the next start's existing in-window recovery finishes it.
- **D-5. An error is not an absence.** At start, `record()` returning an error leaves the row and its directory, logs, and flags the repository by its id if an install had begun. Only `Ok(None)` is *gone*. `sweep_directories` removes nothing when it cannot list the rows.

**Tests** (each red on 0.12.1's code first; a seam after the row is read in `confirm` is enough for the first two):
1. A second confirm that read `reported` before a first one stopped after its exchange: `previous` is still there, the answer is `NotConfirmable`.
2. The same with the clock past the stage's life: the expiry path.
3. Both renames fail (at `between_renames`, put a non-empty directory where the repository was): `previous` is intact, the repository is flagged; with the obstacle gone, the next start completes the delivery.
4. At start, a repository store that errors: the row and the directory are unchanged.
5. At start, a delivery store that cannot list: nothing is swept.

Paste what the second submit's page says.

## 2. Sign-in and password change: the account must still be as it was verified (IS-117)

A password sign-in verifies (tens of milliseconds) and then, in a separate call, opens a session with no check. A password change or a disable made in between does not stop it. The self-service password change has the same gap, and can overwrite an operator's reset.

**Design.**
- **D-6. Verification yields a proof.** In `planeter-auth`: `PasswordProof` (the account and the stored hash the password was verified against) and `SignInProof` (`Password(PasswordProof)` or `Provider` for a verified, linked, active account). Their fields are private: only `planeter-auth` makes them. `verify_password` returns the proof; `authenticate_password` stays, on top of it.
- **D-7. A session is opened for a proof, in one transaction.** `SessionStore::create_for(&SignInProof, now, expires_at) -> Result<Option<Session>>`: `None` if the account is now disabled or gone, or, for a password proof, its hash is no longer that one. The SQLite store checks and inserts in one `immediate` transaction. The in-memory store holds no accounts and says so in its documentation.
- **D-8. A sign-in is one call.** `Authenticator::sign_in_password` and `sign_in_provider` verify and open the session; `planeter-web` calls these and nothing else. When the password sign-in gets `None`, it **verifies once more** and tries once more (so a concurrent rehash does not refuse a right password), then answers as a wrong password. The provider path answers `Disabled` as today. A wrong password answers as today; **any other error is the server-error page and is not counted against the throttle** (today a store error during verification reads as a wrong password).
- **D-9. `create` without a proof stays for tests only**, documented as such; a source test fails if `planeter-web` or the binary calls it. (0.13.0 removes it with the in-memory stores.)
- **D-10. A person changes a password with a proof; an operator sets one without.** `AccountService::change_password(&PasswordProof, new, now, keep)` updates only while the hash is still the proof's and the account is active. It **replaces `set_password_keeping`**. When the account has changed, the page answers as for a wrong current password, which is what it now is: no new message.
- **D-11. The rehash writes only over the hash it verified** (`set_password_hash(user, old, new)`); the proof carries whichever hash is stored.
- **D-12. `enable` ends the account's sign-ins** in its transaction, on both write paths. The documentation already promises that ended sign-ins do not return; this also removes one that slipped in before the upgrade. The `enabled` event is unchanged.

**Tests** (red first where 0.12.1 has the path). Do not use threads and luck: **a test `PasswordHasher` whose `verify` performs the other act** (the operator's `set_password`, a `disable`) puts it exactly in the gap.
1. A password set during a sign-in: no session exists afterwards.
2. A disable during a sign-in: none, also after `enable`.
3. A disable between a provider's answer and the session: none.
4. An operator's reset during the self-service change: the operator's password stands.
5. A rehash-needing hash, two sign-ins interleaved: both end signed in.
6. A disabled account holding a session row (written directly, as 0.12.1 could): `enable` removes it.

## 3. A failed `COMMIT` must not leave a transaction open (IS-120 a)

`immediate()` (`crates/planeter-auth/src/sqlite.rs`, line 98) returns on a failed `COMMIT` without a `ROLLBACK`; every later write on the shared connection then fails. **D-13:** use `rusqlite`'s own transaction type (`Transaction::new_unchecked` with `Immediate`), which rolls back on every way out. `planeter-store`'s transactions already do. **Test:** make `COMMIT` fail with a deferred foreign key on the test's own connection; the next `immediate` works.

## 4. Documents

- `CHANGELOG.md`, `## [0.12.2] — unreleased until tagged — …`, plain sentences. It must say: **this fixes a fault that can destroy the kept or only copy of a repository after a delivery, and one that lets a sign-in survive a password change or a disable; upgrade.** Before you upgrade: nothing you must do. After: **if you changed a password because someone else may have known it, end the other sign-ins once more** (the person on their sign-ins page, or the operator by setting the password again), because a session made in the gap before the upgrade is still live. For crate users: the changed signatures. What is not done: IS-118, IS-119, IS-120 (b) to (d).
- `docs/deliveries.md`, Recovery: the previous generation is removed only by a completed delivery; the stopped-in-the-window case and that the next start completes it.
- `docs/accounts.md`: a password change or a disable also stops a sign-in in progress; `enable` leaves no sign-in.

## 5. The candidate

Version **0.12.2**; `Cargo.lock` moves by the version lines only, unless an advisory forces more (then stop and say). **The release tier once** on the candidate commit; CI green on every job. **The upgrade look from the released 0.12.1** (`tools/upgrade-look`), and **the way back**: 0.12.1 opens the database the candidate used, `integrity_check` is ok, the schema is identical, a sign-in works. `pages-look` on the candidate image. **One real-browser pass**: sign in, change the password, sign in again; deliver and confirm once. No rehearsal. Pins table as for 0.12.1, and say if upstream has a newer release or an advisory. The date is written only at RELEASING's step 6, after my review.

**Heat:** as for 0.12.1 (a run that compiles nothing needs no quiet window, niced, one core, time-boxed, 95 °C stop; a run that compiles waits **one** window of at most 60 minutes, then CI compiles: D-189). Own images and containers by name, never `prune`.

## Non-change scope

IS-118, IS-119, IS-120 (b) to (d), any RFC 016 work, any refactoring these fixes do not need. No edit of STATUS, SCHEDULE, ledgers, RFCs, the threat model or the security review (mine). Nothing sent upstream. **No tag, no publication.**

## Required evidence

Commits by section; each new test's red run on the 0.12.1 code and its green run; the second submit's page text; the tier table with versions and the advisory database; CI run ids; the upgrade look and the way back; the browser pass; heat lines; deviations and anything you could not show. Final reply: the review-request path only.
