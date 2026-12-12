# Security review of the 0.12.2 work

| | |
|---|---|
| Document | The security pass before a patch release, for what changed since 0.12.1 (the earlier reviews stay as the records of those releases). A **review by the architect of the design, the code paths and the evidence**, not an external audit. 0.12.2 is a patch: no feature, no table, no setting, no new `/api` field or code, the prikk floor stays 0.63.0. |
| Date | 2026-12-12. Basis: threat model v0.12.2 (C-20k, C-22e, C-23k, RR-26), the 0.13.0 audit (`rfcs/handoffs/016-storage/audit-v1.md`), the two review requests and their reviews (`release-0-12-2-review-v1.md`, `release-0-12-2-candidate-review-v1.md`), SCHEDULE D-199, D-201, D-202, D-203, STATUS IS-116, IS-117, IS-120. Evidence: candidate `f72c63c`, CI runs `48957302358` and `48957312861` (all jobs; the second with the publish dry run of the crates), the dry run of `release.yml` `48957310732` (gates, both builds, both image builds; nothing published). |
| Verdict | **No open finding blocks 0.12.2.** **Released 2026-12-12** (tag `0.12.2` on `f0c1a3a`; Release run `48960357416`; checksums and attestations verified; eleven crates on crates.io). Where this review says "shown", it is a logged run (the team's or CI's); where it says "reading", it is mine. |

**What this patch corrects, all in released versions.** (1) A delivery's kept previous generation, or after a failed put-back the only copy of
the repository, could be removed (since 0.8.0). (2) A password sign-in in progress survived a password change or a disable, and a person's own
password change could write over an operator's reset. (3) A failed `COMMIT` could leave the server's one database connection inside a
transaction, after which writes could be accepted and lost.

**How they were found.** By an audit of every store method and caller made for the 0.13.0 storage work, not by a report from outside. No use of
any of them is known.

## Surfaces

| Surface | What it defends against | Controls and evidence |
|---|---|---|
| **A delivery's directory** (C-20k; IS-116) | a second request, an expiry, a failed rename or an unreadable database removing the repository as it was | one function removes a delivery directory and refuses one that holds `previous`, or of which it cannot tell; the completed install is the one exception, with one caller; a directory goes only after the caller's own change of state; the row is read again under the write lease; a failed put-back changes nothing and flags; an error is not an absence (*test*, each shown failing on 0.12.1's code, run `48946497788`: five in `delivery_stale.rs`, real prikk, no thread race; the permissions case is a unit test) |
| **A sign-in and a password change** (C-23k, C-22e; IS-117) | someone who knows the old password keeping a session across the change that was meant to end it | verification returns a proof only `planeter-auth` can make; the session is inserted in the transaction that checks the account is still as verified; the holder's password change writes only over the hash verified; `enable` ends any session left (*test*: a password hasher that performs the other act inside `verify`, so the order is forced; a source test that the server never opens a session without a proof). **A session made in the gap before the upgrade stays**: the notes say to end the other sign-ins once more |
| **A store that cannot be read at sign-in** | a failure of the server counted as a wrong password, locking out a person who typed it right | the server-error page, not counted by either throttle (*test*) |
| **A failed `COMMIT`** (IS-120 a) | writes accepted inside a transaction that never commits | `rusqlite`'s transaction type, rolled back on every way out (*test*: a `COMMIT` that fails by a deferred foreign key, shown failing on 0.12.1's code) |
| **Upgrade and the way back** | a patch that changes what an older binary can read | no table, column or row changed; 0.12.1 runs on the data 0.12.2 used, `integrity_check` ok, the schema the same 82 objects in all three states (*look*) |
| **Dependencies and the chain** | an advisory on the lock, the image or the release tools | the lock moved the 18 `planeter-*` versions and three `serde` crates (yanked for a misdeclared minimum compiler, not for security; `docs/dependency-policy.md`); no pin moved, the workflows, `Dockerfile` and `tools/` are unchanged since 0.12.1. **BuildKit v0.34.2 has nine advisories of 2026-12-10: reading, none has a path here** (our own `Dockerfile` and context, no git source, no foreign frontend, a throwaway runner); IS-121 |

## What I did not see, and what I claim

- **Open, known and told in the notes:** the proposal races (IS-118), limits exceeded by one per simultaneous request (IS-119), and IS-120 (b) to (d).
- **The browser pass used a `planeter-client` built on 2026-12-07** (it reports 0.12.0), because the release artifacts carry no client; the client's
  delivery source has not changed since 0.12.0. The server and `prikk` were the candidate's artifacts.
- **Not run for this patch:** the release tier on the development machine (it was not quiet; CI ran the same commit, D-189). So: not the tier's
  stripped `PATH` without prikk (the release workflow's gates run without prikk and without bubblewrap), not the sandbox tests on a system other
  than CI's Ubuntu (the patch touches no sandbox code), no loaded repeats. The aarch64 tarball was not opened. `cargo install` from the registry
  was not tried after publication either (the machine was busy at the one check).
- **Firefox and Safari**, and a real sign-in provider: not run; the provider path is shown with the test provider.
