# Release 0.14.0: the floor is 0.69.0 — a tag is a tag (the stop of the fix package), and the rest of the delta — Implementation Handoff (v1)

| | |
|---|---|
| Document | The fix package (`prikk-0-69-0-floor-review-request.md`, tip `f4af142`) **stopped at T2a on a stop condition, and was right to**: with the floor at 0.69.0, an archive that holds a tag now creates a repository, and **the creation's stage page, created page and landing list call the tag "a branch of the repository"** (and the `publishable`/`published` flags count it among the branches), because the creation has one kind of ref. Until 0.68.0 that case never reached the page (prikk refused it), so the fault is **new with this floor**, and a compatibility release that makes tags work and tells the person "tags/v1 becomes a branch" is not finished. This handoff **decides the stop, fixes it, and finishes T2 b to h, T3 and T4 of `prikk-0-69-0-floor-fix-handoff-v1.md`**, which stay in force for everything not changed below. |
| Status | Written 2026-12-20 (SCHEDULE D-229). The owner's authorization of 0.14.0 stands (D-227); no gate moves. |
| Basis | The fix package and its logs (`prikk-0-69-0-floor-logs/`: **keep adding to it**), review `.git-exclude/reviewed/prikk-0-69-0-floor-review-v1.md`; `prikk-0-69-0-floor-fix-handoff-v1.md` (T2 b to h, T3, T4, T5, the stop conditions, the non-change scope: **read them again**); ledger PK-113. |
| Audience | Dev team. Heat rules as before (one heavy job at a time through the runner, after `quiet.sh`, the long runs in windows; steps one at a time, not the commit tier whole). **You push nothing; `main` is not pushed red** (the admission test is green at the tip you return). Scratch under `.git-exclude/tmp`, deleted when done. |

## Decisions on the stops and the deviations
1. **Stop 1 (a tag called a branch): fix the words, not the data model.** The repository is right (a tag is listed under Tags; `branches` holds only `heads/main`). The names prikk gives are the kinds: **`heads/…` is a branch, `tags/…` is a tag**; the pages decide by that prefix, **the API gets no new field** (a client reads the same `ref_name`; document that in the OpenAPI text of the two lists and in `docs/creation.md`, one sentence). The `publishable` and `published` flags keep their meaning: *landed under its own name*, which is true of a tag. **Nothing else about creation changes.**
2. **Stop 2 (`fetch` says the server "did not say how many updates a branch has had" for any repository that holds a tag): fix it in the client.** A ref the server advertises as `kind: "tag"` has no number by nature and cannot move (you showed there is no way to move one), so it **does not set `without_number`**; it is compared by its block as now. **No message changes.** Tests: a repository with a tag prints no such sentence on any `fetch` (nothing changed; after the server advanced); **a server that really omits the number for a branch still gets the sentence** (the existing test stays and passes); a tag whose tip on the server differs from the recorded one is still judged (say how you made that case, or that you could not).
3. **Deviation 4 (the RELEASING partial-restore sentence "measured again on 0.69.0"):** it becomes true when you run T2g below; keep the sentence and make it true. **Deviation 3 (the fetch count says "branches and tags"):** fine as it is.
4. **The `0.68.0` row of `docs/dependency-policy.md`: delete it** (a version never adopted; its checksums are in the first package's log). The 0.69.0 row stays.
5. **IS-132 and IS-133 stay where they are** (designed after 0.14.0). **Row 12 (a tag cannot be moved):** accepted; no more to build.

## W1. Stop 1: the five messages (English and Japanese are mine; apply exactly)
Where a tag is shown, use these; **every existing message is unchanged** (so nothing already signed off becomes "changed"). The kept-as-received-copy lines of the **created** page (`created.branch.kept`, `created.branch.kept_plain`) already name no kind and **serve tags as they are**.

| Key | English | Japanese |
|---|---|---|
| `stage.refs.heading_with_tags` | Branches and tags in the archive | アーカイブ内のブランチとタグ |
| `stage.tag.published` | {ref}: becomes a tag of the new repository if you trust the key that signed it | {ref}：署名した鍵を信頼すれば、新しいリポジトリのタグになります |
| `stage.tag.kept` | {ref}: would be kept as a received copy, not as a tag ({reason}) | {ref}：タグにはならず、受信したコピーとして保持されます（{reason}） |
| `stage.ref.more_mixed` (plural on `{count}`) | one: and {count} more branch or tag · other: and {count} more branches or tags | ほか {count} 件のブランチまたはタグ |
| `created.tag.published` | {ref}: a tag of the repository | {ref}：リポジトリのタグです |

- **When to use them:** the heading `stage.refs.heading_with_tags` and the "more" line `stage.ref.more_mixed` when **the archive has at least one `tags/…` ref** (decide from **all** the refs, not only the ones shown: if the page's list is cut, the hidden part counts; **if that needs a number in the stage summary, keep it internal, not in the JSON**); a `tags/…` ref gets `stage.tag.published` or `stage.tag.kept` where a branch gets `stage.ref.published` or `stage.ref.kept`; on the created page a published tag gets `created.tag.published`. A `remotes/…` ref is shown as before, whatever its kind.
- **An archive with no tag is shown exactly as before, byte for byte** (test it: page and JSON, en and ja). An archive with tags only is possible: the heading still says "Branches and tags".
- Tests (en and ja, a real archive made by 0.69.0): one tag; two tags; a tag that lands as a received copy (a key not adopted: the stage says "not as a tag", the created page says kept); the list cut (a small cap in the test) with a tag only in the hidden part; none: unchanged. Saved pages in the logs.
- Documents: **`docs/creation.md` (and any document that says "branch" where a tag can now be)**: read, change only what is untrue, list what you read. **No CHANGELOG, no version bump.**

## W2. Stop 2 (the client): as in decision 2. One commit.

## W3. The delta measured (T2 b, c, d, e, f, g, h of the previous handoff)
Run them as that handoff says, on the published 0.69.0, **after W1 and W2** so that the one real look and the saved pages are of the finished pages; where a row needs a repository with a tag (b, c, d), use one **with** a tag as well as one without. T2a is done and accepted: **do not repeat it**, except the creation rows (6) and the `fetch` row (10), which you re-show on the fixed pages. Same stop conditions.

## W4. T3: the cost table on 0.69.0, the admission test green
As the previous handoff's T3 (the 77-row `t5` run whole; three `extract` shapes; carry the other 39 and say so; apply the 0.68.0 patch with 0.69.0 in its place; the RELEASING and `extract.md` sentences). **A row above its ceiling: stop and tell me.**

## W5. T4: the Japanese, now seven messages
- The two set-aside messages with the one-word change the previous handoff gave (**取り除かれた鍵…**; do the change if it is not yet in), **and the five above**. `planeter-i18n-sheet --status` after commit A must say **exactly 7 new, 0 changed** for the server; if it says anything else, **stop and tell me**.
- **Two commits, as before: A the wording, B the sign-off record** (`reviewers` as the seventh record's pattern; **the architect read these seven on 2026-12-20**); the seven entries in `tools/i18n-sheet/data/ja/notes.tsv` (a context line each, in English; terms: 取り除く = remove a key, 信頼 = trust, 閉じる = close a branch, タグ = tag). After B: `--status` says **0 changed, 0 new**; the sheet check passes.

## W6. The end state
- Commits (hash → what) on top of `f4af142`: W1 (code and messages and tests), W2, W4, W5 A, W5 B; the documents with the ones they belong to.
- The tables of W3 and W4 whole, with commands and logs; the `--status` lines; the saved pages (en, ja) of the **stage and the created page for an archive with a tag**; **one real look on a server at the floor with a repository that holds a tag** (create by import, propose, deliver once, `fetch` twice, the Verification page, the repository page; a start with prikk 0.68.0 first on `PATH` refuses and says 0.69.0).
- Steps one at a time with the published 0.69.0 first on `PATH`: fmt, floor-check, pin-check, clippy `-D warnings`, `cargo test` of `planeter-prikk`, `planeter-core`, `planeter-web`, `planeter-transport`, `planeter-client`, `planeter`, and `planeter-i18n-sheet --status`; **the admission test green**; heat lines for each long run.
- **Non-change scope as before** (no schema, no setting, no route, no new API field, `Cargo.lock` does not move, no change of the cost figures, no `seal`/`merge`/`commit`/`branch close`/`format upgrade` by planeter, STATUS/SCHEDULE/ledgers/RFCs/threat model/security reviews are mine, no tag, no publish, nothing sent upstream, nothing pushed). **Stop conditions as before, and also:** the sheet's status not 7 and 0, or not 0 and 0; an archive with no tag whose page or JSON differs by a byte. **Final reply: the review-request path only.**
