# The rewrite look

**What it shows (IS-111):** what the first start of 0.12 does to the database file, on the real server, in a small tmpfs made in a user namespace
(nothing is mounted on your machine; it all goes with the process). The old `sessions` table holds a recognisable value; a ballast table makes the
file big; afterwards the file, its `-wal` and the server's log are searched for the value.

| scene | what is done | what must be seen |
|---|---|---|
| `refused` | a file of 300 MiB on a tmpfs 100 MiB larger | one sentence (English, then Japanese), exit 1, the SHA-256 of the file, its `-wal` and `-shm` unchanged, `sessions` still there |
| `roomy` | the same file with room | the two lines (begin, end) with sizes and seconds, the tmpfs's used space sampled every 50 ms (the peak), no old value, no marker |
| `killed` | `PLANETER_FAILPOINT=rewrite_begin=FILE`, then SIGKILL inside the rewrite | the marker in the file, the old values still in it; the next start rewrites again, says so, clears the marker |
| `failed` | `PLANETER_FAILPOINT=rewrite_vacuum_error=FILE` | the start exits non-zero, the marker stays; the next start retries |
| `short` | a marker and no room for the retry | exit 1, nothing changed, the marker stays |

```sh
tools/capped.sh 1200 planeter-rewrite-look python3 -I tools/rewrite-look/rewrite_look.py SCRATCH --binary target/debug/planeter
```

It needs a **debug** build (the fault points are compiled into debug builds only; ENF-2 fails the release binary if it contains `PLANETER_FAILPOINT`),
`prikk` on `PATH`, `unshare` (util-linux) and user namespaces. Exit 0 when every expectation is met, 1 when one is not. Standard library Python.
