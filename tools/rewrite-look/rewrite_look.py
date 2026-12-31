#!/usr/bin/env python3
"""THE REWRITE LOOK (IS-111): what happens to the database file of 0.11.0 on the way to this version, shown on the real programs (a debug build, for the
fault points) in a small tmpfs of its own, made in a user namespace (no root, nothing mounted on this machine).

    tools/rewrite-look/rewrite_look.py WORK --binary PATH [--big-mib 300] [--small-mib 40] [--small-fs DIR]

**The premise since Amendment 3 (0.17.0).** A file of the old shape (the `sessions` table, no `schema_migrations`) is pending migration 1 (the baseline)
**and** migration 2, which is exclusive: the open of every program refuses it with one sentence, and the person brings it up with
`planeter operator database upgrade --yes` (the act: it drops `sessions`, makes the new tables, leaves the marker `pending_rewrite`; its room is its own
migrations' and does **not** include the rewrite's). **The rewrite itself (`VACUUM`, then a truncating checkpoint) is still the server's first start**: it
is what finds the marker, checks its room, and says so in two lines. In each scene the database is made as 0.11.0 left it: the old `sessions` table holds
a recognisable value (the "secret"), and a ballast table makes the file big. After each scene the file, its `-wal` and the server's log are searched.

  needs-upgrade  the server started on the old file: one sentence (English, then Japanese), exit 1, **nothing changed** (every row, no new table).
  refused        the tmpfs is 100 MiB larger than the file: not the twice the rewrite needs. **The act refuses** (A4, IS-158: it asks for the migrations'
                 own room and, while the old sign-in values are in the file, for the rewrite's after it, and its preview names that figure): exit 5, one
                 sentence (English, then Japanese), **nothing dropped or migrated, the bytes of the file and its log unchanged**, the old values still in it.
  roomy          room for twice the file and more. The act runs, then the start prints the two lines (begin, end), with sizes and seconds; the tmpfs's
                 used space is sampled every 50 ms, so that the peak is a measurement, for the act and for the start; no secret is left; no marker is left.
  killed         the act, then `PLANETER_FAILPOINT=rewrite_begin=FILE` stops the server inside the rewrite, it is killed there (SIGKILL): the marker is in
                 the file, the old values are still in it; **a second `--yes` has nothing to do** (the rewrite is not the act's); the next start
                 finishes the rewrite, says so, and clears the marker.
  failed         the act, then `PLANETER_FAILPOINT=rewrite_vacuum_error=FILE` makes the rewrite fail: the start exits 1; the marker is in the file; the
                 next start retries.
  short          the room is short at the retry too (a marker, a full disk): one sentence, exit 1, nothing changed.

The small filesystem comes one of two ways. By default each scene mounts a tmpfs of its own in a user namespace (`unshare --user --map-root-user
--mount`; works on a machine that allows user namespaces, no root, nothing is mounted on the machine). With `--small-fs DIR` DIR must already be a
tmpfs at least as large as the largest scene needs (4 x `--big-mib`, and a little more; CI mounts it with `sudo`, where AppArmor blocks the user
namespace): each scene then takes a directory in it and a filler file that leaves exactly the room the scene says it has, and removes both at the end.

Exit 0 when every expectation is met, 1 when one is not. Standard library Python; needs `unshare` (util-linux), `prikk` on PATH for the server.
Run it niced, capped and boxed (`tools/capped.sh`)."""
import argparse
import hashlib
import os
import re
import shutil
import signal
import sqlite3
import subprocess
import sys
import threading
import time

SECRET = "plain-cookie-value-0123456789abcdef-must-not-survive"
LISTENING = "planeter listening on "
failures = []
SMALL_FS = None  # a directory that is already a small tmpfs (--small-fs), or None: mount one per scene in a user namespace


def check(ok, what):
    print(f"   {'ok  ' if ok else 'FAIL'} {what}")
    if not ok:
        failures.append(what)


def sha(path):
    try:
        with open(path, "rb") as f:
            return hashlib.sha256(f.read()).hexdigest()[:16]
    except FileNotFoundError:
        return "(absent)"


def make_database(path, mib):
    """A database as 0.11.0 left it, `mib` MiB big."""
    c = sqlite3.connect(path)
    c.execute("CREATE TABLE sessions (id TEXT PRIMARY KEY, user TEXT NOT NULL, created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL)")
    c.execute("CREATE TABLE ballast (b BLOB)")
    for i in range(50):
        c.execute("INSERT INTO sessions VALUES (?, 'alice', 10, 4000000000)", (f"{SECRET}-{i}",))
    c.commit()
    for i in range(mib):
        c.execute("INSERT INTO ballast VALUES (?)", (os.urandom(1 << 20),))
        if i % 8 == 7:
            c.commit()  # a small tmpfs must not hold the file twice while it is being made
    c.commit()
    c.execute("PRAGMA journal_mode = WAL")  # as 0.11.0 left it
    c.execute("PRAGMA wal_checkpoint(TRUNCATE)")
    c.close()


def holds_secret(db, log):
    needle = SECRET.encode()
    for p in (db, db + "-wal", log):
        try:
            with open(p, "rb") as f:
                while chunk := f.read(1 << 24):
                    if needle in chunk:
                        return p
        except FileNotFoundError:
            pass
    return None


def content(db):
    """What a refused start must not touch, as a hash of **content** (opening a WAL database may rewrite the file's bytes without changing a
    row): every row of the old `sessions` table and every ballast blob, and which of the tables the start would create exist."""
    c = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    h = hashlib.sha256()
    for row in c.execute("SELECT id, user, created_at, expires_at FROM sessions ORDER BY id"):
        h.update(repr(row).encode())
    for (blob,) in c.execute("SELECT b FROM ballast ORDER BY rowid"):
        h.update(hashlib.sha256(blob).digest())
    names = {n for (n,) in c.execute("SELECT name FROM sqlite_master WHERE type = 'table'")}
    c.close()
    return h.hexdigest()[:16], "sessions" in names, "login_sessions" in names, "pending_rewrite" in names


def content_after_marker(db):
    """The same for a database whose old table is already gone: the ballast, and the tables that stand."""
    c = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    h = hashlib.sha256()
    for (blob,) in c.execute("SELECT b FROM ballast ORDER BY rowid"):
        h.update(hashlib.sha256(blob).digest())
    names = sorted(n for (n,) in c.execute("SELECT name FROM sqlite_master WHERE type = 'table'"))
    c.close()
    return h.hexdigest()[:16], names


def marker(db):
    try:
        c = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
        n = c.execute("SELECT COUNT(*) FROM sqlite_master WHERE name = 'pending_rewrite'").fetchone()[0]
        c.close()
        return n > 0
    except sqlite3.Error:
        return None


class Scene:
    def __init__(self, work, binary, name, tmpfs_mib):
        self.dir = os.path.join(work, name)
        shutil.rmtree(self.dir, ignore_errors=True)
        os.makedirs(self.dir)
        self.filler = None
        self.filler_bytes = 0
        if SMALL_FS:
            # an existing tmpfs: a directory of its own, and a filler that leaves exactly `tmpfs_mib` of free room (what a tmpfs of that size has)
            self.mnt = os.path.join(SMALL_FS, name)
            shutil.rmtree(self.mnt, ignore_errors=True)
            os.makedirs(self.mnt)
            free = os.statvfs(SMALL_FS)
            have = free.f_bavail * free.f_frsize
            if have < tmpfs_mib << 20:
                raise SystemExit(f"{SMALL_FS} has {have >> 20} MiB free; the scene `{name}` needs {tmpfs_mib} MiB")
            self.filler = os.path.join(SMALL_FS, f".filler-{name}")
            self.filler_bytes = have - (tmpfs_mib << 20)
            if self.filler_bytes:
                with open(self.filler, "wb") as f:
                    os.posix_fallocate(f.fileno(), 0, self.filler_bytes)
        else:
            self.mnt = os.path.join(self.dir, "mnt")
            os.makedirs(self.mnt)
            subprocess.run(["mount", "-t", "tmpfs", "-o", f"size={tmpfs_mib}m", "tmpfs", self.mnt], check=True)
        self.binary = os.path.abspath(binary)
        for d in ("repos", "artifacts", "spool", "tmp", "home"):
            os.makedirs(os.path.join(self.mnt, d))
        self.db = os.path.join(self.mnt, "state.db")
        self.log = os.path.join(self.dir, "server.log")
        self.peak = 0
        self.sampling = False

    def used(self):
        s = os.statvfs(self.mnt)
        return (s.f_blocks - s.f_bfree) * s.f_frsize - self.filler_bytes

    def env(self, lang="en_US.UTF-8", failpoint=None):
        env = {k: v for k, v in os.environ.items() if not k.startswith(("PLANETER_", "LC_", "LANG"))}
        env.update(PLANETER_ADDR="127.0.0.1:0", PLANETER_CONTENT_ORIGIN="https://raw.invalid", PLANETER_REPOS_ROOT=f"{self.mnt}/repos",
                   PLANETER_DB=self.db, PLANETER_ARTIFACT_DIR=f"{self.mnt}/artifacts", PLANETER_SPOOL_DIR=f"{self.mnt}/spool",
                   HOME=f"{self.mnt}/home", TMPDIR=f"{self.mnt}/tmp", SQLITE_TMPDIR=f"{self.mnt}/tmp", LC_ALL=lang)
        if failpoint:
            env["PLANETER_FAILPOINT"] = failpoint
        return env

    def sample(self):
        while self.sampling:
            self.peak = max(self.peak, self.used())
            time.sleep(0.05)

    def start(self, lang="en_US.UTF-8", failpoint=None, wait_for=None, within=300):
        """Run the server until it listens, exits, or `wait_for` (a file) appears. Returns (exit status or None, its stderr lines, seconds)."""
        with open(self.log, "ab") as out:
            began = time.monotonic()
            self.process = subprocess.Popen([self.binary], cwd=self.mnt, env=self.env(lang, failpoint), stdin=subprocess.DEVNULL, stdout=out, stderr=out)
            self.sampling = True
            sampler = threading.Thread(target=self.sample, daemon=True)
            sampler.start()
            status = None
            while time.monotonic() - began < within:
                status = self.process.poll()
                said = open(self.log, errors="replace").read()
                if status is not None or LISTENING in said or (wait_for and os.path.exists(wait_for)):
                    break
                time.sleep(0.1)
            seconds = time.monotonic() - began
            self.sampling = False
            sampler.join()
        return status, open(self.log, errors="replace").read().splitlines(), seconds

    def act(self, lang="en_US.UTF-8"):
        """Run `planeter operator database upgrade --yes` (the act) on the scene's database, sampling the used space as `start` does.
        Returns (exit status, stdout, stderr, the most the tmpfs grew while it ran)."""
        before = self.used()
        self.peak = before
        self.sampling = True
        sampler = threading.Thread(target=self.sample, daemon=True)
        sampler.start()
        try:
            done = subprocess.run([self.binary, "operator", "database", "upgrade", "--yes"], cwd=self.mnt, env=self.env(lang), stdin=subprocess.DEVNULL,
                                  capture_output=True, text=True, timeout=600)
        finally:
            self.sampling = False
            sampler.join()
        return done.returncode, done.stdout.strip(), done.stderr.strip(), self.peak - before

    def preview(self):
        """`planeter operator database upgrade` (no `--yes`): what it says it would do, and writes nothing."""
        done = subprocess.run([self.binary, "operator", "database", "upgrade"], cwd=self.mnt, env=self.env(), stdin=subprocess.DEVNULL, capture_output=True,
                              text=True, timeout=600)
        return done.returncode, done.stdout.strip(), done.stderr.strip()

    def stop(self, kill=False):
        if self.process.poll() is None:
            self.process.send_signal(signal.SIGKILL if kill else signal.SIGTERM)
            try:
                self.process.wait(timeout=30)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait()

    def lines_of(self, said, *words):
        return [line for line in said if any(w in line for w in words)]

    def forget_log(self):
        open(self.log, "w").close()

    def close(self):
        process = getattr(self, "process", None)
        if process is not None and process.poll() is None:
            process.kill()
            process.wait()
        if SMALL_FS:
            shutil.rmtree(self.mnt, ignore_errors=True)
            if self.filler:
                try:
                    os.unlink(self.filler)
                except FileNotFoundError:
                    pass
        else:
            subprocess.run(["umount", self.mnt], capture_output=True)


def mib(n):
    return f"{n / (1 << 20):.0f} MiB"


UNITS = {"B": 1, "KiB": 1 << 10, "MiB": 1 << 20, "GiB": 1 << 30}


def asked_by_the_preview(text):
    """The room the act's preview says the upgrade needs ("the upgrade needs 2 MiB of free room in ..."), in bytes (the printed figure is rounded), or None."""
    m = re.search(r"needs ([0-9.]+) (B|KiB|MiB|GiB) of free room", text)
    return int(float(m.group(1)) * UNITS[m.group(2)]) if m else None


def the_act(s, what="the act"):
    """Run the act on the scene's database, print what it said, and check that it brought the file up. Returns its growth of the tmpfs, in bytes."""
    status, out, err, growth = s.act()
    print(f"   {what}: exit {status}; said: {out or err}")
    check(status == 0 and "brought up to date" in out, f"{what} brings the file up to date (exit 0)")
    check(marker(s.db) is True, f"{what} leaves the marker of the rewrite in the file (the rewrite is the server's first start)")
    return growth


def the_refusals_of(s, word_en, word_ja, what):
    """Start the server twice (English, then Japanese): each time one sentence with its word, exit 1, no line of a rewrite that began. Returns the
    sentences by language."""
    sentences = {}
    for lang in ("en_US.UTF-8", "ja_JP.UTF-8"):
        s.forget_log()
        status, said, _ = s.start(lang)
        word = word_en if lang.startswith("en") else word_ja
        lines = s.lines_of(said, word)
        sentences[lang] = lines
        print(f"   [{lang}] exit {status}; the refusal: {' | '.join(lines)}")
        check(status == 1, f"{lang}: the start exits 1")
        check(len(lines) == 1 and lines[0].startswith("planeter: "), f"{lang}: one sentence, in the language asked for ({what})")
        check(not s.lines_of(said, "Rewriting", "rewritten", "取り除くため", "秒で書き直しました"), f"{lang}: no line of a rewrite that began")
    return sentences


def scene_needs_upgrade(work, binary, small):
    print(f"\n== needs-upgrade: the server started on the file of 0.11.0 ({small} MiB), before the act")
    s = Scene(work, binary, "needs-upgrade", small * 6)
    try:
        make_database(s.db, small)
        before = content(s.db)
        print(f"   file {mib(os.path.getsize(s.db))}; content before (hash, sessions, login_sessions, marker): {before}")
        # the same one sentence the operator commands say: the amendment's words, with the command to run
        sentences = the_refusals_of(s, "database upgrade --yes", "database upgrade --yes", "needs an upgrade / アップグレード")
        check(any("needs an upgrade that an older planeter cannot undo" in line for line in sentences["en_US.UTF-8"]), "English: the sentence says an older planeter cannot undo it")
        check(any("アップグレード" in line for line in sentences["ja_JP.UTF-8"]), "Japanese: the sentence is in Japanese and names the command")
        after = content(s.db)
        print(f"   content after:  {after}")
        check(before == after, "every row of `sessions` and of the ballast is what it was")
        check(after[1] and not after[2] and not after[3], "`sessions` is still there; no `login_sessions`, no marker: nothing was dropped or migrated")
        check(holds_secret(s.db, os.devnull) is not None, "the old values are still in the file (nothing was rewritten)")
        names = sqlite3.connect(f"file:{s.db}?mode=ro", uri=True).execute("SELECT COUNT(*) FROM sqlite_master WHERE name = 'schema_migrations'").fetchone()[0]
        check(names == 0, "no `schema_migrations`: the open wrote nothing")
    finally:
        s.close()


def scene_refused(work, binary, big):
    print(f"\n== refused: a {big} MiB file on a tmpfs of {big + 100} MiB (the rewrite needs twice the file): the ACT refuses (A4, IS-158)")
    s = Scene(work, binary, "refused", big + 100)
    try:
        make_database(s.db, big)
        before = content(s.db)
        files_before = {p[-6:]: sha(p) for p in (s.db, s.db + "-wal")}
        print(f"   file {mib(os.path.getsize(s.db))}, tmpfs used {mib(s.used())} of {big + 100} MiB; content before (hash, sessions, login_sessions, marker): {before}")
        code, preview, _ = s.preview()
        asked = asked_by_the_preview(preview)
        print(f"   the act's preview (exit {code}): the upgrade needs {mib(asked) if asked is not None else '?'} of free room (the migrations' own, and the rewrite's after them)")
        check(asked is not None and asked >= 2 * os.path.getsize(s.db), "the preview names the larger figure: at least twice the file (the rewrite's room is in it)")
        for lang in ("en_US.UTF-8", "ja_JP.UTF-8"):
            status, out, err, _ = s.act(lang)
            word = "free room" if lang.startswith("en") else "空き容量"
            print(f"   [{lang}] act exit {status}; said: {err or out}")
            check(status == 5, f"{lang}: the act exits 5")
            check(out == "" and err.count("\n") == 0 and word in err and err.startswith("planeter operator: "), f"{lang}: one sentence, in the language asked for, nothing on stdout")
        after = content(s.db)
        files_after = {p[-6:]: sha(p) for p in (s.db, s.db + "-wal")}
        print(f"   content after:  {after}")
        print(f"   bytes of the file and its log: before {files_before}, after {files_after}")
        check(files_before == files_after, "the bytes of the file and of its log are what they were")
        check(before == after, "every row of `sessions` and of the ballast is what it was")
        check(after[1] and not after[2] and not after[3], "`sessions` is still there; no `login_sessions`, no marker: the act dropped and migrated nothing")
        check(holds_secret(s.db, os.devnull) is not None, "the old values are still in the file (nothing was rewritten)")
        # and the server's start, on the file the act refused, is still the one sentence of the old-file refusal
        s.forget_log()
        status, said, _ = s.start()
        check(status == 1 and any("database upgrade --yes" in line for line in said), "the server's start says what it said: the act is needed")
        check(content(s.db) == before, "and changes nothing")
    finally:
        s.close()


def scene_roomy(work, binary, big):
    room = big * 4
    print(f"\n== roomy: a {big} MiB file on a tmpfs of {room} MiB")
    s = Scene(work, binary, "roomy", room)
    try:
        make_database(s.db, big)
        code, preview, _ = s.preview()
        asked = asked_by_the_preview(preview)
        used_before_the_act = s.used()
        growth_act = the_act(s)
        print(f"   the act took {mib(growth_act)} more of the tmpfs; its preview asked for {mib(asked) if asked is not None else '?'}")
        check(asked is not None and growth_act <= asked, "the extra room the act took is within what its preview asked for")
        before_used = s.used()
        base = os.path.getsize(s.db) + (os.path.getsize(s.db + "-wal") if os.path.exists(s.db + "-wal") else 0)
        needed = 2 * base + base // 16  # what the server's check asks for (planeter-store-sqlite `rewrite_need`)
        s.peak = before_used
        print(f"   file {mib(os.path.getsize(s.db))}, tmpfs used before the start {mib(before_used)}; the check asks for {mib(needed)} (2 x (file + log) + a sixteenth)")
        status, said, seconds = s.start()
        for line in s.lines_of(said, "Rewriting", "rewritten", "書き直"):
            print(f"   server: {line}")
        growth = s.peak - before_used
        print(f"   listening after {seconds:.1f} s; tmpfs peak used {mib(s.peak)}: {mib(growth)} more than before (the file is {mib(before_used)}: the rewrite took {growth / before_used:.2f} times the file as extra room); after: file {mib(os.path.getsize(s.db))}")
        check(status is None and LISTENING in "\n".join(said), "the server started")
        check(len(s.lines_of(said, "Rewriting")) == 1 and len(s.lines_of(said, "was rewritten in")) == 1, "one line at the begin and one at the end")
        check(marker(s.db) is False, "no marker is left")
        check(holds_secret(s.db, s.log) is None, "no old value in the file, its log or the server's log")
        s.stop()
        check(growth <= needed, f"the extra room taken ({mib(growth)}) is within what the server's check asked for ({mib(needed)}), with no slack")
        total = s.peak - used_before_the_act
        print(f"   the act and the start together took at most {mib(total)} ({total} B) beyond the file as it was; the act's preview asked for {mib(asked)} ({asked} B)")
        check(asked is not None and total <= asked, "the whole peak (the act, then the rewrite) is within the figure the act's preview asked for")
    finally:
        s.close()


def scene_killed(work, binary, small):
    print(f"\n== killed: the server is killed inside the rewrite ({small} MiB file)")
    s = Scene(work, binary, "killed", small * 6)
    try:
        make_database(s.db, small)
        the_act(s)
        flag = os.path.join(s.dir, "at-rewrite-begin")
        status, said, _ = s.start(failpoint=f"rewrite_begin={flag}", wait_for=flag)
        check(os.path.exists(flag), "the server reached the rewrite (the failpoint wrote its file)")
        s.stop(kill=True)
        print(f"   killed (SIGKILL); marker in the file: {marker(s.db)}; the old values are in: {holds_secret(s.db, s.log)}")
        check(marker(s.db) is True, "the marker is in the file")
        check(holds_secret(s.db, os.devnull) is not None, "the old values are still in the file (that is what the marker is for)")
        status, out, err, _ = s.act()
        print(f"   a second `--yes`: exit {status}; said: {out or err}")
        check(status == 0 and "up to date" in out, "a second `--yes` has nothing to do: the rewrite is the server's start, not the act's")
        check(marker(s.db) is True and holds_secret(s.db, os.devnull) is not None, "and it leaves the marker and the old values as they were")
        s.forget_log()
        status, said, seconds = s.start()
        for line in s.lines_of(said, "Rewriting", "rewritten"):
            print(f"   server (next start): {line}")
        check(status is None and LISTENING in "\n".join(said), "the next start listens")
        check(len(s.lines_of(said, "Rewriting")) == 1, "the next start rewrites again and says so")
        check(marker(s.db) is False, "the marker is cleared")
        check(holds_secret(s.db, s.log) is None, "no old value in the file, its log or the server's log")
        s.stop()
    finally:
        s.close()


def scene_failed(work, binary, small):
    print(f"\n== failed: the rewrite fails ({small} MiB file)")
    s = Scene(work, binary, "failed", small * 6)
    try:
        make_database(s.db, small)
        the_act(s)
        flag = os.path.join(s.dir, "at-vacuum-error")
        status, said, _ = s.start(failpoint=f"rewrite_vacuum_error={flag}")
        print(f"   exit {status}; marker in the file: {marker(s.db)}")
        check(status not in (None, 0), "the start fails")
        check(marker(s.db) is True, "the marker is in the file")
        s.forget_log()
        status, said, _ = s.start()
        for line in s.lines_of(said, "Rewriting", "rewritten"):
            print(f"   server (next start): {line}")
        check(status is None and LISTENING in "\n".join(said), "the next start listens")
        check(marker(s.db) is False, "the marker is cleared")
        check(holds_secret(s.db, s.log) is None, "no old value in the file, its log or the server's log")
        s.stop()
    finally:
        s.close()


def scene_short(work, binary, small):
    print(f"\n== short: a marker and a disk with no room for the retry ({small} MiB file)")
    s = Scene(work, binary, "short", small * 6)
    try:
        make_database(s.db, small)
        the_act(s)
        flag = os.path.join(s.dir, "at-vacuum-error")
        s.start(failpoint=f"rewrite_vacuum_error={flag}")
        # take the room away: a file that leaves less than twice the database
        filler = os.path.join(s.mnt, "filler")
        with open(filler, "wb") as f:
            free = os.statvfs(s.mnt)
            want = free.f_bavail * free.f_frsize - (small << 20)
            os.posix_fallocate(f.fileno(), 0, max(want, 1))  # a sparse file takes no room on a tmpfs
        before = content_after_marker(s.db)
        s.forget_log()
        status, said, _ = s.start()
        refusal = s.lines_of(said, "free room")
        print(f"   exit {status}; the refusal: {' | '.join(refusal)}")
        after = content_after_marker(s.db)
        check(status == 1, "the retry is refused with exit 1")
        check(len(refusal) == 1, "one sentence")
        check(not s.lines_of(said, "Rewriting", "rewritten"), "no line of a rewrite that began")
        check(before == after, "nothing changed (every row of the ballast and of `login_sessions` is what it was)")
        check(marker(s.db) is True, "the marker stays")
    finally:
        s.close()


def inner(arguments):
    global SMALL_FS
    SMALL_FS = os.path.abspath(arguments.small_fs) if arguments.small_fs else None
    work = os.path.abspath(arguments.work)
    scenes = {"needs-upgrade": scene_needs_upgrade, "refused": scene_refused, "roomy": scene_roomy, "killed": scene_killed, "failed": scene_failed, "short": scene_short}
    for name in arguments.scene or scenes:
        scenes[name](work, arguments.binary, arguments.big_mib if name in ("refused", "roomy") else arguments.small_mib)
    print("\nrewrite look: " + ("every expectation met" if not failures else f"{len(failures)} expectation(s) NOT met: " + "; ".join(failures)))
    return 0 if not failures else 1


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("work")
    parser.add_argument("--binary", required=True)
    parser.add_argument("--big-mib", type=int, default=300)
    parser.add_argument("--small-mib", type=int, default=40)
    parser.add_argument("--scene", action="append", choices=["needs-upgrade", "refused", "roomy", "killed", "failed", "short"])
    parser.add_argument("--small-fs", help="a directory that is already a tmpfs (CI mounts one with sudo); without it each scene mounts its own in a user namespace")
    parser.add_argument("--inner", action="store_true", help=argparse.SUPPRESS)
    arguments = parser.parse_args()
    if arguments.inner or arguments.small_fs:
        os.makedirs(arguments.work, exist_ok=True)
        return inner(arguments)
    os.makedirs(arguments.work, exist_ok=True)
    again = [sys.executable, "-I", os.path.abspath(__file__), arguments.work, "--binary", arguments.binary, "--big-mib", str(arguments.big_mib),
             "--small-mib", str(arguments.small_mib), "--inner"]
    for scene in arguments.scene or []:
        again += ["--scene", scene]
    # the tmpfs of each scene is mounted in a user namespace of its own: nothing is mounted on this machine, and it all goes with the process
    return subprocess.run(["unshare", "--user", "--map-root-user", "--mount", *again]).returncode


if __name__ == "__main__":
    sys.exit(main())
