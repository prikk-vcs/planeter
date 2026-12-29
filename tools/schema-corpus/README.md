# The schema corpus (0.15.0, package A)

**What it is:** the databases that the **published releases themselves made** (0.1.0 … 0.14.0, each by its own released binary, with the prikk it needs),
kept as **text dumps** in `crates/planeter-store-sqlite/tests/fixtures/corpus/<release>.sql`, a **fresh 0.14.0 database that was never used**
(`fresh-0.14.0.sql`, the reference), the **fingerprint** form that says what a database *is*, and the measurements of what today's code does with each.
**Nothing here changes the program**: no crate source, no dependency, no message. No old tag is compiled; no binary database file is in git.

| file | what |
|---|---|
| `fingerprint.py` | the schema fingerprint (the form is in its docstring and in `rfcs/handoffs/016-storage/schema-corpus-handoff-v1.md` §2); `--diff A B`; `--self-test` |
| `variants.py` | makes the two hand-made variants (`corpus/variants/`, package A2): a real dump plus rows added by SQL, labelled so in the header first; the second is opened by the released 0.14.0 so its flags are the program's own; `--self-test` |
| `seed.py` | seeds one release with its own binary and writes the dump with its provenance header; `--self-test` |
| `seed-all.sh`, `releases.tsv` | the loop over the releases, each through `tools/run-capped.sh` (the prikk each release needs, and its date) |
| `version2.py` | **version 2's golden** (written from RFC 016 Amendment 3, S-1 and S-2: the three rebuilt tables, their key indexes, the two triggers, the second row of `schema_migrations`) and the **three collision variants** with `collisions.txt`, all in `corpus-v2/`; `write DIR`, `check DIR`, `--self-test` (its readers: the golden byte for byte, the difference from version 1, each variant's fingerprint, the collisions by ASCII lower case) |
| `inventory.py` | `open` (what 0.14.0 does with each dump: three opens, the fingerprint, the rows, the log's growth), `operators` (what each operator command does to a current file and to the oldest file), `statements` (which statement of the account step writes), `large` (the start on a file of N accounts); `--self-test` |

Fetch the released files first (each is checked against its published `.sha256`; this is **not** a pin, `prikk.sha256` is the pin):

```sh
python3 -I tools/upgrade-look/fetch.py prikk-vcs/planeter 0.12.0 planeter-x86_64-unknown-linux-gnu.tar.gz SCRATCH/rel/0.12.0 --extract
python3 -I tools/upgrade-look/fetch.py prikk-vcs/prikk 0.63.0 prikk-x86_64-unknown-linux-gnu.tar.gz SCRATCH/prikk/0.63.0 --extract
```

`seed-all.sh` wants `SCRATCH/fetch.log` (what `fetch.py` printed, one `[RELEASE] …` line per planeter file) and `SCRATCH/rel/RELEASE.build-info.txt` (the
release's own `…build-info.txt`). Then, one at a time (the scripts are meant to run through `tools/run-capped.sh`, after a quiet check):

```sh
tools/schema-corpus/seed-all.sh SCRATCH SCRATCH/work                    # <release>.sql and data-<release>/ (scratch, never committed)
python3 -I tools/schema-corpus/seed.py --fresh …                        # fresh-0.14.0.sql (see seed.py)
tools/run-capped.sh -- python3 -I tools/schema-corpus/inventory.py open SCRATCH/inv --binary SCRATCH/rel/0.14.0/planeter \
    --prikk SCRATCH/prikk/0.70.0 --corpus SCRATCH/work --fresh SCRATCH/work/fresh-0.14.0.sql --real SCRATCH/work
```

**What a dump does not hold:** the file's pages (free pages, the write-ahead log, the page layout). What `VACUUM` removes from a real file is the **rewrite
look's** (`tools/rewrite-look`), which stays the evidence for it. A dump holds the schema and the rows.

**The data in a dump is throw-away.** Passwords, tokens and sign-in cookies were made for the run and are kept nowhere else; the one value written over is the
run's directory in `repositories.path` (it reads `/corpus`), so that no path of a machine is in a fixture.

**Before 0.10.0 no command makes an account** and a sign-in needs a sign-in provider at a public https address, which this machine cannot be. Those releases
(0.1.0 … 0.9.0) were started and stopped: **what the release made at its start is its database** (no account, token or session). The header of each dump says
what was done.
