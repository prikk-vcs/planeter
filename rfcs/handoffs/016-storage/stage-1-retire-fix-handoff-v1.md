# RFC 016 stage 1, handoff 2 (0.13.0 step D1): the file must be as it was in every configuration — Fix Handoff (v1)

| | |
|---|---|
| Document | **A fix to D1, not a new step.** Your package found it (§8.1); this decides it and asks for the evidence. |
| Status | Written 2026-12-14 (SCHEDULE D-214). Everything else of D1 is approved for CI (`.git-exclude/reviewed/stage-1-retire-review-v1.md`). |
| Audience | Dev team. **A short review-request package, then stop.** Handoff 3 (D2) is written after CI is green on D1 and on this fix. |

## The fault
`Stores::open` builds **every** store, and every store's constructor makes its tables. So a server started without a spool now makes 28 tables instead of 20, and an operator command runs every schema step where it ran only some. **That is a change of the database file in two configurations**, against the rule of 0.13.0: *no table, column, index, trigger or marker is added*, so that the binary of 0.12.2 can be put back and nothing is different. 0.12.2 would open such a file, but "the file is as it was" is a rule I can show and "it probably opens" is not. **Also an operator command, run beside a live server, now takes the write lock for more steps than before.**

## What to do
1. **Make each caller run exactly the schema steps it ran at `fed27d3`:** the server with a spool (the full configuration, 66 steps: unchanged), **the server without a spool, and each operator command** (`account`, `token`, `key add` and any other that opens the database). The shape is yours (for example a parameter of `Stores::open` that names what is opened, or a constructor that attaches a store without making its tables); **the rule is: a store whose tables the old caller did not make is not made now, and nothing may use it** (a field the caller cannot use is `None`, or the access fails loudly, not silently). Keep the `Stores` type: do not make it two types.
2. **Show it per configuration, from an empty file and from the seeded file:** the **table and index set (`sqlite_master`: type and name) after the first start, and after the second**, at `fed27d3` and at the new tip, for: the full server; the server without a spool; every operator command, each run alone on an empty file and on the seeded file. A table of equal / differs, with the logs. (The schema step *trace* of the full configuration stays identical, as you showed.)
3. **The first-start rewrite now runs before the creation sweep** (§8.2): **say in one sentence what the two share** (I expect nothing: accounts and sessions on one side, repository stages on the other). If they share anything, keep the old order.
4. **Make the nested sign-in test independent of the machine's cores** (§8.10): `stale_sign_in::two_sign_ins_interleaved…` needs two gate slots because its hasher runs a second sign-in inside the first. **Give the test its own gate size** (two or more) instead of `available_parallelism()`, so a one-core run says what it means. It is a test change; the product's gate is not touched.

**One commit per item that needs one, local; I push and read CI.** Do not rewrite earlier commits. No edit of STATUS, SCHEDULE, ledgers, RFCs, the threat model or the security review. Heat as before: one window for what compiles; CI is the whole run.

**Final reply: the review-request path only.**
