# 0.15.0, package A2: the fingerprint extended and the two labelled variants — Implementation Handoff (v1)

| | |
|---|---|
| Document | **Package A2 of 0.15.0**: the small follow-up of package A (`schema-corpus-handoff-v1.md`; its review: `.git-exclude/reviewed/schema-corpus-review-v1.md`). **Tools and fixtures only; no change of the program.** Scope `scope-0-15-0-v1.md`; contract: RFC 016 Amendment 2 §5 (proposed; the owner accepts it before package C). |
| Status | Written 2026-12-26 (SCHEDULE D-241). No tag or publication is authorized for 0.15.0. |
| Audience | Dev team. **One review-request package at the end**, short. You do not edit STATUS, SCHEDULE, the ledgers, the RFCs, the threat model or the scope. |

## 1. The fingerprint, extended (`tools/schema-corpus/fingerprint.py`)
Package A showed what the form cannot see. Add **per table**: `autoincrement` (bool: the table's SQL has `AUTOINCREMENT`, found with the same tokenizer; **three tables use it**: `account_events` and two in `review.rs`), `strict` and `without_rowid` (from `PRAGMA table_list`), and, **per foreign key, `deferrable` (and its `initially`) read from the SQL if the schema uses any** (today none does: say so, and keep the key out if none is used). Keep the refusal of expression indexes and views.
- **The self-test gains** a pair for each new key (a table with and without `AUTOINCREMENT`; `STRICT`; `WITHOUT ROWID`) that must differ.
- **Regenerate the goldens** (`fingerprints/schema-*.json`, `GOLDENS.txt`): **show that the only difference to the old goldens is the new keys** (a `diff` that prints nothing else), and that the three tables with `AUTOINCREMENT` say so in `schema-0.12.0.json`.
- **Re-run the one claim that rests on it**: after the released 0.14.0 opens each of the eighteen dumps, its fingerprint is still equal to `fresh-0.14.0`'s (the inventory's first table, once more, all eighteen; one run at a time under the cap).

## 2. The two labelled variants (`crates/planeter-store-sqlite/tests/fixtures/corpus/variants/`)
**These are not a release's files** and the header of each says so first: *"hand-made: a real dump with rows added by SQL; no release made this file"*, with the real dump they start from (release, checksum) and exactly what was added (the SQL, in the header).
1. **`0.9.0-accounts-without-keys.sql`**: the real 0.9.0 dump **plus** four accounts (`Alice`, `Bob`, `bob`, `Zed`) **with no `handle_key`** and **two tokens with no id and no name** (as package A's experiment, `L/experiment-rows-without-keys.py`), so that the baseline's data steps have rows. The labelled fact: `Bob` and `bob` collide.
2. **`0.14.0-collision-flagged.sql`**: the real 0.14.0 dump **plus** one pair that differs only by case, **as 0.14.0's own steps leave it** (both rows with their `handle_key` and `handle_collides = 1`, and the state the start-up line counts). **Obtain it from the real thing**: add the two rows by SQL to a copy of the *0.9.0*-style file (no keys), let the released 0.14.0 open it, stop it, dump it, so that the flags are the program's own, and say so in the header. It is the state the baseline must **leave alone**.
For each variant: **let the released 0.14.0 open it** (as in package A: lines, exit, fingerprint equal to fresh, rows: what the steps gave) and **record the start-up lines and a second open's log growth**; add the golden fingerprint and a line to `GOLDENS.txt`. **Never a binary file.**

## 3. How, and what you do not do
- Released binaries only (the fetched ones; `tools/schema-corpus/seed.py` / `inventory.py` as built); one run at a time through `tools/run-capped.sh` after `quiet.sh`; **stop at 95 °C**, not after it. No old tag is compiled. No `crates/*/src` change, no dependency, no message. Scratch deleted by name.
- **Not here:** any change to a store, the open, the steps, `handle_collides`; the baseline (package C); the corpus tests in Rust (package C).

## 4. The report
The extended form (the keys added, anything SQLite made impossible); the proof that only the new keys differ; the eighteen-dump re-run; the two variants with provenance, what the released 0.14.0 did with each (lines and exit) and their goldens. **Short.**

## Stop conditions
- a new key changes an existing golden in more than the new key;
- a dump that was equal to fresh is not any more;
- the released 0.14.0 refuses or changes a variant in a way a step does not explain;
- anything that seems to need a change in a crate.

**Final reply: the review-request path only.**
