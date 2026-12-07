# The upgrade look

**What it shows:** what an upgrade does to real data, as facts a person reads. The older release (with its prikk) makes two accounts (password
only), a token, a signed-in session, two repositories (one with history, one with an open proposal); the data is **copied**; the candidate
(with its prikk) starts on the copy. It prints the start's lines; the database files' sizes before and after; every table's rows before and after
(old columns identical or `DIFFER`); the repository files removed, added or changed; the old cookie; sign-in with the old password; the old
token; each repository's format, history and `verify`; the proposal before and after; a delivery by `planeter-client`; a new repository's format;
and, once, **the older binary started on a second copy of what the candidate touched** (going back). It judges nothing: the output is read.

It exists because two faults of 0.12.0's cycle (IS-87, IS-95) were missed by every test and found by one real look, and the upgrade of 0.12.0
itself was looked at once by hand. Now the look is a tool (RFC 010 Amendment 2's lesson: a look that is not repeatable is not evidence).

```sh
# the caller names the files; fetch.py checks each against its published .sha256 (this is not a pin: `prikk.sha256` is the pin)
python3 -I tools/upgrade-look/fetch.py prikk-vcs/planeter 0.12.0 planeter-x86_64-unknown-linux-gnu.tar.gz .git-exclude/tmp/look/old --extract
python3 -I tools/upgrade-look/fetch.py prikk-vcs/prikk 0.63.0 prikk-x86_64-unknown-linux-gnu.tar.gz .git-exclude/tmp/look/prikk063 --extract --expect HEX
sh tools/capped.sh 1800 look-upgrade python3 -I tools/upgrade-look/upgrade_look.py .git-exclude/tmp/look/run \
   --old .git-exclude/tmp/look/old/planeter --old-prikk .git-exclude/tmp/look/prikk063 \
   --new target/debug/planeter --new-prikk .git-exclude/tmp/look/prikk063 \
   --client target/debug/planeter-client --tls-terminator target/debug/examples/tls_terminator
```

The scratch directory is new and deleted by the caller (it holds throw-away keys and data). Nothing is downloaded by `upgrade_look.py`; nothing is
added to any trust store (the delivery uses the client's own test authority from `crates/planeter-client/tests/fixtures/tls`, for its one call).
Passwords, tokens and cookies are never printed. `--no-going-back` leaves out the last part. Both programs run `--self-test` (the tests of their own
parsing, no more). Standard library Python and a `prikk` for each side.
