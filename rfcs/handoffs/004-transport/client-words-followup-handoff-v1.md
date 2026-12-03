# Two sentences that are not true, server text on the terminal, "1 seconds", one timing test — Implementation Handoff (v1)

| | |
|---|---|
| Document | **A small follow-up to the client's words, before the 0.12.0 candidate.** Review result: `.git-exclude/reviewed/client-words-review-v1.md`. Four fixes and one sentence of process; each its own commit. |
| Status | Assigned 2026-12-03. **The 0.12.0 candidate waits for it.** |
| Basis | The client-words review request and review; `planeter-client` (`catalog.rs` `Msg`, `lib.rs::report` and `Ctx::say`, `commands/deliver.rs::visible`, `http.rs` `failure` and `refusal`, `commands/{propose,clone,deliver}.rs`); `planeter-transport` (`propose.rs` `DECLARATION_MAX_IDS`, `creation.rs` `cost_model::{verify,import}_ceiling`); `planeter-web/tests/recovery.rs`; `planeter-transport/src/recovery.rs` (the plan's `lease_held`, ≈ line 1080). |
| Audience | Dev team. **Heat: commit tier per commit through the runner; no whole-suite run; no loop of more than 10 repetitions of one test, through the runner.** |

## 1. Two sentences that send a person to ask for what nobody can do
- **`propose.reason.too_many_patches`** says *"Ask the person who runs the server to raise the limit."* The limit is `DECLARATION_MAX_IDS = 20_000`, **a constant**: no setting raises it (`PRIKK_EXCHANGE_MAX_OBJECTS` is a different bound, which the client checks first). Say what is true, for example: *"Your work has more new patches than one proposal can carry, and no setting of the server raises this limit. Tell the person who runs the server."* Japanese, for example: 「新しいパッチが、一つの提案で送れる数を超えています。この上限はサーバーの設定では引き上げられません。このサーバーを運用している人に伝えてください。」
- **`delivery.reason.ceiling.hint`** says *"Ask the person who runs this server to raise the memory it allows."* The ceiling is computed from the archive's size (`cost_model::verify_ceiling`, `import_ceiling`); **no setting raises it.** Say: *"Tell the person who runs this server."* / 「このサーバーを運用している人に伝えてください。」 **My handoff asked for "who can change it"; for this one nobody can, and I did not check.**
- **Then check the others:** list in the review request **every sentence of both programs that says someone can raise or change a limit**, and beside each **the setting that does it** (the variable's name). A sentence with none is corrected the same way. (Do not touch the "send smaller pieces" sentences: IS-85, after 0.12.0.)

## 2. A server's text must not drive the person's terminal (IS-83)
- **Found by reading, not yet shown by a run:** `Msg::text` puts an argument in as it is and `report` writes it; `propose.reason.unknown` now prints the server's `reason` **without `--verbose`**, and `http.rs` already prints a server's `message` and `hint`, and `accept_refused` its `detail`, the same way. An escape sequence in any of them is obeyed by the terminal. (A server a person chose is not given a new power by this, but the client already holds the rule, *"control characters are made visible, not obeyed"* (`deliver.rs::visible`), and keeps it only in places.)
- **The rule:** **no value the client did not write itself puts a control character (`char::is_control`: C0, DEL, C1) on stdout or stderr.** A newline is kept only in the program's own sentences and in a value shown **as a block** (prikk's refusal text, the `--verbose` detail); in a value that is one word or one line (reason, message, hint, id, title, name, a redirect's address) it is made visible too, so that a server cannot write a line of its own.
- **Few places, not many:** one function, applied where such values **enter** (or at the one place everything leaves, if you can still tell the cases apart); say which you chose and **list every path** by which outside text reaches the two streams (`say`, `report`, the `writeln!` of `clone.rs` and `deliver.rs`). **A `reason` word is shown at most 64 characters.**
- **Tests, shown failing before the fix:** the stand-in server answers with `ESC` sequences and newlines in `reason`, `code`, `message`, `hint` and `detail`; with and without `--verbose`, no `0x1b` and no injected line reaches either stream; a normal multi-line prikk refusal still reads as lines.

## 3. "Wait 1 seconds"
`server.rate_limited`, `server.busy` (`{seconds}`), `deliver.still_working` (`{seconds}`) and `deliver.wait_over` (`{minutes}`) get a singular. **No placeholder is renamed:** pick the form with the count and keep the name (`.n(x).with("seconds", x)`); the English `other` form does not change, so the Japanese baselines do not (show `--status`). Add them to the test that lists the counted messages, and let it find counted messages by these names too.

## 4. One timing test (IS-84)
`recovery_run_twice_at_once_is_serialized_and_recovers_once` failed once with the second caller `NotNow`. **That is a legitimate order, not a product defect:** if the second run reads its plan while the first holds the write lease, the plan has the blocker `lease_held` and the answer is *not now*, without waiting (`recovery.rs`, "a live holder … is 'not now'"). **Fix the test only:** exactly one run is `Recovered`, the other is `NothingToDo` **or** `NotNow`, the flag is cleared, the locks were cleared once; check what is recorded for a `NotNow` run before asserting the number of records. If no test shows the `NotNow` order deterministically (a held write lease, then `recover`), add one. This test runs only where the sandbox does, so CI never ran it: run its file once through the runner.

## 5. Process (one sentence in `docs/RELEASING.md`, under the commit tier)
**The commit follows the tier's exit in one command** (`tools/gates.sh --tier commit && git commit …`). Twice in this package, and in two packages before it, a commit was made on a red or unread exit.

## Non-change scope
No server behaviour or route; no limit's value; no recovery code; no dependency, pin, version or floor; no edit of STATUS, SCHEDULE, ledgers, threat model, security reviews; no tag, no publish.

## Required evidence
Commits (hash → what); the list of §1; the paths of §2 and its failing-then-passing run; the counted-message test; `--status` of both baselines; the recovery file's run; the commit tiers' exits; CI green on the last commit, all jobs; deviations and open questions. Final reply: the review-request path only.
