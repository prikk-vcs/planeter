# 0.12.2: §1 to §4 approved; what to do before and in §5 (answer v1, 2026-12-12)

Answers `release-0-12-2-review-request.md`. The three fixes are approved as built. Stopping on the lock file was right.

## 1. Three commits, in this order

1. **The lock move, approved as proposed**: `serde`, `serde_core`, `serde_derive` 1.0.229 → 1.0.230, lock only, with its row in
   `docs/dependency-policy.md`. For the row: yanked by its maintainer on 2026-12-08 because `serde_core` declared an older Rust than the
   `serde_derive` it pins can build with (serde-rs/serde#3088, #3141); not a security yank; 1.0.230 also drops `#[automatically_derived]` on
   inherent impls; these three are run-time or build-time dependencies of much of the tree. Say what `cargo tree` shows unchanged, and the
   database commit, as the rows above do.
2. **§7.1, do change it** (my design left it out): `DeliveryService::view` answers `needs_recovery` for `Confirmed` too, under the same flag
   condition. Add the assertion to the put-back test and show it red first.
3. **The CHANGELOG**, three corrections:
   - First bullet: the deletion needed a second confirmation **sent while the first was still running** (a later one is refused). Say so.
   - The `COMMIT` bullet: *A `COMMIT` that failed could leave the database connection inside a transaction, and the server has one
     connection for everything it stores: changes to accounts then failed until a restart, and other changes could be accepted and then
     lost at that restart. It is rolled back. If account changes ever began to fail until a restart, check that what was changed after that
     is still there.*
   - *no change … of what `/api` answers* becomes: *no new field, code or message of `/api`; a delivery stopped in the middle of its
     exchange now says that it needs recovery.*

## 2. BuildKit

Not in this patch. It is recorded (IS-121) for the next change of the release chain.

## 3. §5: CI is the machine

As `release-0-12-1-steps-6-8-answer-v1.md` §3 and §4: a run that compiles goes to CI unless **one** no-wait check finds the machine quiet;
no second wait, no whole-suite local run.

1. Push `main` (it carries my records commit too), then delete `origin/ci-0-12-2`. **All CI jobs green.**
2. `release.yml` **dry run** by dispatch, and `publish-dry-run` by dispatch of `ci.yml`.
3. On the dry run's tarball (verified against its `.sha256`), nothing compiled: **the upgrade look from the released 0.12.1**, **the way
   back** (0.12.1 opens the database the candidate used: `integrity_check` ok, the schema identical, a sign-in works), `pages-look`.
4. In a real browser: sign in, change the password, sign in with the new one. A confirmation has no web page: do the delivery and its
   confirmation with `planeter-client` from the same artifacts.
5. The Japanese sheet's counts (I expect none new). Say which of the old release tier's checks has no CI equivalent.

**Stop at the candidate.** No tag, no publication, no rehearsal. Report the commit, the run ids, the artifact names, the looks' output and
heat lines. Final reply: the review-request path only.
