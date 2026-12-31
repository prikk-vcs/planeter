# RFC 016 Amendment 3, package G2: addendum 1 (v1) — one fault found in reading, two wordings

| | |
|---|---|
| Document | I read G2 (`c2d3f46`, `6019c79`, `37f34cd`). **It is not approved yet: one fault (A1) must be fixed first.** Everything else I read is right, and I name it in the review (`.git-exclude/reviewed/amendment-3-g2-review-v1.md`). **You push nothing; commit locally; I read the tip, push after `git log origin/main..HEAD`.** Heat rules as before. |
| Status | Written 2026-12-31 (D-274). |

## A1. A repository owner of kind `user` **is** the account of that spelling (a fault: the writer's check refuses a legacy account's own repository)
**What I found by reading `key_held_by_another` and `key_collisions`, and checked with the `sqlite3` command line on the query's own text.** The rule you wrote (a principal is `(kind, spelling)`) is right; the **accounts clause of `key_held_by_another` does not apply it to the account's own repositories when the account has a case-sibling.** The corpus has such files (`variants/0.14.0-collision-flagged`: `Carol` and `carol`, flagged, "they keep working and are not renamed", `docs/accounts.md`). For the account `Carol`, **placing a repository whose owner is `('user','Carol')` runs `accounts WHERE handle_key = 'carol' AND NOT ('user'='user' AND user = 'Carol')`, which finds the account `carol` and refuses with `NameTaken`.** Before G2 the placement never looked at accounts. After the act, **a person whose account has a legacy case-sibling can no longer create a repository under their own name**, and the page says the name is taken. (`handle_taken`, for a new account, is right and unchanged: any account of the key is a taking.)

**The one concept, to be stated once, in the doc of the rule (`AccountOps`) and held by tests: a repository owner `('user', X)` *is* the principal of the account whose handle is exactly `X`** (the owner of a repository of kind `user` is always an account). It follows:
1. **`key_held_by_another` (the placement's check):** for `kind = 'user'`, the accounts clause does not count when **an account with exactly this spelling exists** (that is the principal itself, whatever case-siblings it has); it counts when none does (the owner `Alice` beside only the account `alice` is still a different principal: **the existing conformance test, `User(Alice)` is `NameTaken` beside `alice`, must keep passing**). For `kind = 'org'` nothing changes.
2. **`key_collisions` (the report):** a repository row of kind `user` whose owner is the spelling of an existing account is **not a separate entry**: it is that account. Otherwise a legacy pair `Alice`/`alice` with a repository owned by `alice` is reported **twice** (once as the accounts' own group, once as a "cross-table" group with the repository in it), and the start line would say a collision exists across tables when there is none. The three labelled variants of `collisions.txt` keep their counts (`Bob` owning a repository beside the account `bob` has **no** account `Bob`, so it stays a collision).
3. **Tests, by name:** (a) **a store test on `0.14.0-collision-flagged` after the act: `Carol` and `carol` can each place a repository** (and the corpus table's `rows equal` is unchanged); (b) the conformance case: with accounts `Alice` **and** `alice`, `User(Alice)` and `User(alice)` are each placed, and `Org(alice)` is `NameTaken`; with only `alice`, `User(Alice)` is `NameTaken` (as today); (c) `key_collisions` on the legacy pair with a repository owned by one of them: **empty** (and `account list --check` prints the accounts' group only); (d) a repository owner of kind `user` with **no** account of that spelling still reports (`collisions.txt`'s variant stays at its count).
**If the fix reaches the golden, the migration or the corpus, stop and tell me: it should not; it is two queries, the doc of the rule and tests.**

## A2. Two Japanese wordings (mine; English stays)
Agreement with the signed sentences (`operator.account.check.explain` says **ユーザー名** for a handle):
1. `operator.account.check.explain_keys`: **「次のユーザー名や組織名は、複数のアカウント、組織、リポジトリの所有者に使われていて、大文字と小文字を区別しないと同じになります。これまでどおり使え、名前は変えていません:」** (was: 次の名前は、…).
2. `operator.database.migration_2`: **「組織名とリポジトリの所有者名を小文字にした形を保存し、アカウントの記録を追記のみにします」** (was: 組織とリポジトリの所有者の名前を…). English as you wrote it ("stores the lower-case form of every organization and owner handle, and makes the account log append-only"): **accepted.**
Do not record a sign-off.

## A3. Your questions, answered (so that nothing waits on me)
- **§6.1** `StoreError::Invalid(…)` for the two organization writers: **accepted** (no `Rule` variant invented).
- **§6.2** three of four questions indexed: **accepted**; the accounts' question is a scan of a small table once per account creation, as before G2; **a fourth index is not worth a change of the golden.**
- **§6.4** the `journal_mode` retry bounded by the busy wait: **accepted**; keep its test (16 rounds).
- **§6.5** the act does not print what the account steps counted: **accepted**; **H's notes say it** (*"the act reports that the database was brought up to date, and not the counts the first start of 0.16.0 and before used to print"*).
- **§6.7** `AccountOps::key_collisions` on the trait: **accepted** (a second engine implements it; the doc says it is a state).
- The tree's version `0.16.0` in `applied_by` and in the older programs' sentence: **right until H's bump.**

## A4. Report
Add to the G2 request (or a short addendum request): the fix (the two queries and the doc), the four tests and what they printed, the corpus table unchanged, the two wordings, and the gates **for what the fix touches** (store, auth, web catalog, `planeter` whole, fmt, clippy, doc); heat lines as before.
