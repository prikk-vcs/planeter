# corpus-v2: the input of migration 2, the golden it must reproduce, and the collision variants (RFC 016 Amendment 3, package F)

**A directory of its own** (not `../corpus/`): the Rust corpus test lists `../corpus/GOLDENS.txt` and runs every line of it as the dump of a release; version 2 has
no release yet, so its golden has no dump. **Nothing here is read by a Rust test yet** (G's tests will read it). It is read by
`tools/schema-corpus/version2.py --self-test`.

| file | what | made by |
|---|---|---|
| `fresh-0.15.0.sql` | a database the **released 0.15.0** made and nobody used (schema version 1): the input of migration 2 | `tools/schema-corpus/seed.py --fresh` with the 0.15.0 binary |
| `fingerprints/schema-0.15.0.json` | its fingerprint (`fingerprint.py`): version 1 | `version2.py write` |
| `fingerprints/schema-version-2.json` | **version 2's golden, written from Amendment 3 (S-1, S-2), not from code: migration 2 must reproduce it** | `version2.py write` |
| `variants/*.sql` | three hand-made files: version 1 plus rows that make a collision (no release can make them; finding 2 of the amendment) | `version2.py write` |
| `collisions.txt` | the keys that collide in each variant and in which tables; G's Rust test reads it | `version2.py write` |
| `GOLDENS.txt` | the sha256 of each golden, in the columns of `../corpus/GOLDENS.txt` | `version2.py write` |

`python3 -I tools/schema-corpus/version2.py check crates/planeter-store-sqlite/tests/fixtures/corpus-v2` says which committed file differs from what the script writes.
