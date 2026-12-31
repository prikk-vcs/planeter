# The rewrite look

**What it shows (IS-111, adapted in Amendment 3, package A3):** what happens to the database file of 0.11.0 on the way to this version, on the real
programs, in a small tmpfs made in a user namespace (nothing is mounted on your machine; it all goes with the process). The old `sessions` table holds a
recognisable value; a ballast table makes the file big; afterwards the file, its `-wal` and the server's log are searched for the value.

**The premise since 0.17.0:** a file of the old shape is pending migration 1 (additive) **and** migration 2 (exclusive), so the open of every program
refuses it with one sentence, and the person runs `planeter operator database upgrade --yes` (the act). The act drops `sessions`, makes the new tables
and **leaves the marker `pending_rewrite`**; **its room is its own migrations' plus, while the old sign-in values are in the file, the rewrite's after them** (A4: a short disk is refused by the act, before the old table is dropped, as IS-111 had it). **The rewrite itself
(`VACUUM`, a truncating checkpoint) is still the server's first start**: it finds the marker, checks its room, says so in two lines, and clears the marker.

| scene | what is done | what must be seen |
|---|---|---|
| `needs-upgrade` | the server started on the old file, before the act | one sentence (English, then Japanese) with the command, exit 1, every row and table as they were, no `schema_migrations` |
| `refused` | a file of 200 MiB on a tmpfs 100 MiB larger: the act | **the act refuses** (A4, IS-158: it asks for the migrations' own room and, while the old sign-in values are in the file, for the rewrite's after it; the preview names that figure, at least twice the file): exit 5, one sentence (English, then Japanese), nothing dropped or migrated, the bytes of the file and its log unchanged, the old values still in it; the server's start still says the act is needed |
| `roomy` | the same file with room: the act, then the start | the act within what its preview asked for; the two lines (begin, end) with sizes and seconds, the tmpfs's used space sampled every 50 ms (the peak), **the whole peak (the act, then the rewrite) within the figure the act's preview asked for**, no old value, no marker |
| `killed` | the act; `PLANETER_FAILPOINT=rewrite_begin=FILE`, then SIGKILL inside the rewrite | the marker in the file, the old values still in it; a second `--yes` has nothing to do; the next start rewrites again, says so, clears the marker |
| `failed` | the act; `PLANETER_FAILPOINT=rewrite_vacuum_error=FILE` | the start exits non-zero, the marker stays; the next start retries |
| `short` | the act, a marker and no room for the retry | exit 1, nothing changed, the marker stays |

```sh
tools/capped.sh 1200 planeter-rewrite-look python3 -I tools/rewrite-look/rewrite_look.py SCRATCH --binary target/debug/planeter
```

It needs a **debug** build (the fault points are compiled into debug builds only; ENF-2 fails the release binary if it contains `PLANETER_FAILPOINT`),
`prikk` on `PATH`, `unshare` (util-linux) and user namespaces (CI mounts a tmpfs with `sudo` and passes `--small-fs`). Exit 0 when every expectation is
met, 1 when one is not. Standard library Python. The commit tier of `tools/gates.sh` adds this look to its plan when a diff touches the migrations, the
act's command or this directory (see `docs/RELEASING.md`), and says so when it cannot run it.
