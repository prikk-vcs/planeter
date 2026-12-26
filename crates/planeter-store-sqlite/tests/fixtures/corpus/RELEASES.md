# The corpus: which releases, and what was made of each

One row per published release (`gh release list`: 0.1.0 … 0.14.0, **seventeen**). Every row has **a planeter asset and the prikk it needs, both fetched and
equal to their published `.sha256`** (`tools/upgrade-look/fetch.py`; this is **not a pin**: `prikk.sha256` is the pin). **No release is missing a binary or a
prikk, and every release creates a database** (`PLANETER_DB`), so no row says "cannot be made". **No old tag was compiled.**

The prikk a release needs is its `MIN_PRIKK_VERSION` at its tag (`git show <tag>:crates/planeter-prikk/src/cli.rs`); the prikk that runs with it here is
exactly that version (the release's floor). The asset is the x86_64 Linux build
(`planeter-x86_64-unknown-linux-gnu.tar.gz`, `prikk-x86_64-unknown-linux-gnu.tar.gz`); the checksums are the first sixteen hexadecimal characters (the whole
value is in each dump's header for planeter, and `L/fetch.log` of the review request for both).

| release | published (UTC) | prikk it needs | planeter asset sha256 | prikk asset sha256 | build commit | what the seeding could do | dump | the schema it made (golden) |
|---|---|---|---|---|---|---|---|---|
| 0.1.0 | 2026-09-23 | 0.46.0 | `557e9ee4fbe8550f…` | `2f5d62e2b969569e…` | `01bbb1c6e3c8` | started and stopped only (no account can be made) | 3515 B / 76 | `0.1.0` |
| 0.1.1 | 2026-09-23 | 0.46.0 | `3315706bed409d12…` | `2f5d62e2b969569e…` | `ec92cce1c199` | started and stopped only (no account can be made) | 3670 B / 82 | `0.1.1` |
| 0.2.0 | 2026-09-23 | 0.46.0 | `3364e71a2ff3c4ca…` | `2f5d62e2b969569e…` | `989a55e8c2d1` | started and stopped only (no account can be made) | 3814 B / 88 | `0.2.0` |
| 0.3.0 | 2026-10-18 | 0.52.0 | `3ae7883fdab26426…` | `c402190e1c9c12f9…` | `1ffb33782819` | started and stopped only (no account can be made) | 4028 B / 88 | `0.2.0` |
| 0.4.0 | 2026-10-19 | 0.52.0 | `683a0e8db9537d1e…` | `c402190e1c9c12f9…` | `e13102b104ef` | started and stopped only (no account can be made) | 4144 B / 88 | `0.2.0` |
| 0.5.0 | 2026-10-30 | 0.54.0 | `922557168dc65176…` | `e998909328e4d121…` | `1213f7124c2e` | started and stopped only (no account can be made) | 12856 B / 266 | `0.5.0` |
| 0.6.0 | 2026-11-14 | 0.57.0 | `5a35b5adad993984…` | `4e621147c3064c1f…` | `51dcc9efda73` | started and stopped only (no account can be made) | 12856 B / 266 | `0.5.0` |
| 0.7.0 | 2026-11-17 | 0.57.0 | `28b331dc61d83cbc…` | `4e621147c3064c1f…` | `4402999c67bd` | started and stopped only (no account can be made) | 12856 B / 266 | `0.5.0` |
| 0.8.0 | 2026-11-21 | 0.58.0 | `d14ea2ca928a7a73…` | `0462b9a590d0b945…` | `0dd187abb8ed` | started and stopped only (no account can be made) | 13678 B / 285 | `0.8.0` |
| 0.9.0 | 2026-11-24 | 0.58.0 | `9ae1385580622690…` | `0462b9a590d0b945…` | `082a5aae5d3f` | started and stopped only (no account can be made) | 14098 B / 296 | `0.9.0` |
| 0.10.0 | 2026-11-28 | 0.58.0 | `d0ba65c0a572feeb…` | `0462b9a590d0b945…` | `f865bfe0e0bc` | accounts, token, sign-in, 2 repositories, 1 proposal | 18337 B / 335 | `0.10.0` |
| 0.11.0 | 2026-12-01 | 0.60.0 | `c74c874bab9135fb…` | `60228b79b3546875…` | `8dea7b5ec17d` | accounts, token, sign-in, 2 repositories, 1 proposal | 18337 B / 335 | `0.10.0` |
| 0.12.0 | 2026-12-07 | 0.63.0 | `f02ff307a073b514…` | `dd2cdee0df10db4d…` | `97318e510809` | accounts, token, sign-in, 2 repositories, 1 proposal | 18627 B / 339 | `0.12.0` |
| 0.12.1 | 2026-12-08 | 0.63.0 | `05d7e8b311d95930…` | `dd2cdee0df10db4d…` | `5943f1858ae8` | accounts, token, sign-in, 2 repositories, 1 proposal | 18627 B / 339 | `0.12.0` |
| 0.12.2 | 2026-12-12 | 0.63.0 | `0a50977ae71c45a6…` | `dd2cdee0df10db4d…` | `f0c1a3ab80c6` | accounts, token, sign-in, 2 repositories, 1 proposal | 18627 B / 339 | `0.12.0` |
| 0.13.0 | 2026-12-16 | 0.63.0 | `58083236e98b58c6…` | `dd2cdee0df10db4d…` | `6fe961e9f33e` | accounts, token, sign-in, 2 repositories, 1 proposal | 18627 B / 339 | `0.12.0` |
| 0.14.0 | 2026-12-26 | 0.70.0 | `4aa73f5538e04332…` | `bb7b2b7d326514ac…` | `f7da1aa8e0a5` | accounts, token, sign-in, 2 repositories, 1 proposal | 18627 B / 339 | `0.12.0` |

**Reading it.**

- *What the seeding could do* is what **that release's own binary** allowed (the upgrade look's seeding, as far as the release goes). Before 0.10.0 no
  command makes an account (`planeter operator account …` and `token …` arrive in 0.10.0), and a sign-in needs an OpenID Connect provider at a public https
  address, which this machine cannot be: so those releases were **started once and stopped**, and what each made at its start is its database. **No row was added by
  SQL to any dump.** The consequence is in the report: **no file of 0.1.0 … 0.9.0 holds a row in `accounts`, `tokens` or `sessions`**, so the data steps of today's
  account step (a key for a handle without one, an id for an old token, the drop of `sessions`) run on rows in the corpus only for 0.10.0 and 0.11.0 (which made
  those columns themselves) and **not on a row that lacks them**.
- *The schema it made* names the first release whose schema is the same, by the fingerprint (`GOLDENS.txt`; `fingerprints/schema-<release>.json`). There are
  **eight distinct schemas**: 0.1.0, 0.1.1, 0.2.0 (= 0.3.0, 0.4.0), 0.5.0 (= 0.6.0, 0.7.0), 0.8.0, 0.9.0, 0.10.0 (= 0.11.0), 0.12.0 (= 0.13.0, 0.14.0, and the fresh file).
- `fresh-0.14.0.sql` is a database made by the 0.14.0 binary and **never used**: the reference every other file is held to.

## The two hand-made variants (`variants/`) — NOT a release's files

Added by package A2 so that the data steps of today's account step have rows to work on (no release can make them: see "Reading it" above). Each header says first *"hand-made: a real dump with rows
added by SQL; no release made this file"* and gives the real dump it starts from (checksum of the dump file, the asset's checksum, the build commit) and the SQL that was added.
Made by `tools/schema-corpus/variants.py build`.

| file | starts from | what was added | what the released 0.14.0 does with it |
|---|---|---|---|
| `0.9.0-accounts-without-keys.sql` | `0.9.0.sql` | four accounts (`Alice`, `Bob`, `bob`, `Zed`) with no `handle_key` (the column does not exist yet) and two tokens with no id and no name, by SQL | opens; gives keys, ids and names; `Bob` and `bob` flagged as colliding and kept; fingerprint equal to fresh |
| `0.14.0-collision-flagged.sql` | `0.14.0.sql` | one pair `Carol` / `carol`, keyless, put in by SQL (the index `accounts_handle_key` dropped first), then **opened by the released 0.14.0 and dumped**, so that the keys and the flags are the program's own | the state a baseline must leave alone: opens, changes no row, second open changes nothing |
