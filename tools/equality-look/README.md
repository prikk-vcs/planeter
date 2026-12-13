# The equality look

**What it shows:** that a build answers **exactly** as a released one did. The older planeter (with its prikk) seeds one installation: three
accounts, two tokens, a signed-in session, three repositories (one public), three proposals (one with a pushed second revision, one with a visible
and a hidden comment and a decision that was changed, one closed), two grants, a delivery confirmed by `planeter-client`, and the key events of the
imports. The data is **copied twice**; the older binary starts on one copy and the newer on the other. One fixed script of requests is replayed
against both, **request by request**: the pages and the `/api` reads of everything seeded (as a signed-in person, by two tokens and as nobody),
the writes (a repository made; a proposal pushed twice; a comment, hidden, shown; a decision; a close; two grants by the operator; a token made on
its page and revoked; a password changed; the other sign-ins ended; an operator's `set-password`; sign-ins right and wrong) and the operator's
reads (`account list`, `account show`, `token list`). Each status, header and body is compared **byte for byte**. Then, with both servers
stopped, **every table's rows and `sqlite_master`** of the two copies are compared.

It prints every difference and exits 1 if there is one; prints `equal` and exits 0 otherwise; exits 2 when the look could not be carried out
(including a replay that crossed a minute, because pages print the time to the minute: run it again).

```sh
python3 -I tools/upgrade-look/fetch.py prikk-vcs/planeter 0.12.2 planeter-x86_64-unknown-linux-gnu.tar.gz SCRATCH/old --extract
python3 -I tools/upgrade-look/fetch.py prikk-vcs/prikk 0.63.0 prikk-x86_64-unknown-linux-gnu.tar.gz SCRATCH/prikk --extract --expect HEX
sh tools/capped.sh 900 equality python3 -I tools/equality-look/equality_look.py SCRATCH/run \
   --old SCRATCH/old/planeter --old-prikk SCRATCH/prikk --new target/release/planeter --new-prikk SCRATCH/prikk \
   --client target/debug/planeter-client --tls-terminator target/debug/examples/tls_terminator
python3 -I tools/equality-look/equality_look.py --self-test
```

**What differs by nature is named, never guessed.** `NORMALIZATIONS` in the script is the one table of what is replaced before comparing, each
entry with its reason; every run prints it. A rule names a place (a header, a JSON key, a form field, a column) or one exact value that is known to
the look; never a pattern over bodies. **A field not in the table that differs is a difference**, and a column whose name looks like a clock and is not
in the table stops the look.

**Its proof** (a look is evidence only if it is shown to work): the older release against itself, twice, is `equal`; `--plant body` alters one word
in one body of the newer side's replies and `--plant row` one cell of one row of its database, and each run reports that difference and no other.

**What it cannot reach:** a repository **rename** has no page, API or command in 0.12.2 (`RepositoryStore::rename` has no caller outside tests),
so the script cannot make one. Passwords, tokens and cookies are never printed. Nothing is downloaded by the look or added to any trust store.
Standard library Python.
