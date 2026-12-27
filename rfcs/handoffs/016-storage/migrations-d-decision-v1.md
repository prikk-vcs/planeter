# 0.15.0, package D: the decision on the room cap (addendum to `migrations-d-handoff-v1.md`)

| | |
|---|---|
| Document | Answer to `.git-exclude/review-requests/migrations-d-review-request.md` (the stop at fix 1). Written 2026-12-27 (SCHEDULE D-245). **Continue package D; this changes only §0.1 of its handoff.** |

**You were right to stop, and your reading of the numbers is right.** A migration that gives every row of a table a longer value splits pages; the log can hold more than the file did, and the file grows by the new pages the log does not count. The 3 pages per row are right; the cap that followed them was too small.

## Decisions
1. **The cap is (a): `2 × (db + log)`.** The row part is `rows × 3 × page_size`; **the room asked is `2 MiB + min(row part, 2 × (db + log))`.** One constant, an over-count, easy to state in a comment: *a page rewritten into the log is at most twice what the file and its log hold, and the file's own growth at most as much again*. It leaves the common case alone (a 0.14.0 file asks 2 MiB) and makes the hand-made keyless case ask 1.5 times what it wrote (15.4 MB for 10.3 MB written, on your numbers). **A file of keyless accounts can only be made by hand** (no release before 0.10.0 makes an account; from 0.10.0 every account has its key), so the cost of the cap falls on a file that no release makes; it is chosen for being simple and safe, not tight.
2. **Keep the test of the keyless 100,000-row file and make it say the margin:** assert that **asked ≥ written** *and print `asked / written`* in the report (I expect about 1.5). If a later change to the baseline makes the ratio fall below 1.2, that is a failure of the test, not of the constant: add the assertion `asked ≥ 1.2 × written`, so that drift is caught before it becomes an under-count.
3. **Your working tree work stands**: commit it **with the package** (not on its own; do not push), including the new signature `needed(&Connection, &Footprint) -> rusqlite::Result<Need>` and `Footprint.page_size`. The rule of counting no other row's flag (a keyless row that shares a key with a keyed one is refused whole by the index) **is right and stays**; keep the comment that says why.
4. **Everything else of package D goes on as written**: fix 2 (the public surface), fix 3 (named test files only), the four messages (English from the handoff, Japanese drafted by you for my reading), the binary's printing, the end-to-end tests, IS-125 e, the documents. The report states the ratio, the numbers of both 100,000-row cases again, and the heat.

**Final reply: the review-request path only.**
