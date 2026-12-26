-- planeter corpus dump: the database of one release, made by that release's own binary (a text dump, never a binary file)
-- release: 0.1.0 (published 2026-09-23T13:08:31Z)
-- planeter asset: planeter-x86_64-unknown-linux-gnu.tar.gz, sha256 557e9ee4fbe8550f4553c5bc496cf3e4397ac7bdbd8919e353bd7885d660a22a (equal to the published .sha256)
-- build commit: 01bbb1c6e3c88631c7944e779ddcd77899b9b1b4
-- prikk: 0.46.0 (the prikk this release needs; its asset was checked against its published .sha256)
-- made: 2026-12-26; the server was stopped with SIGTERM (exit status -15) and the file was read after the stop
-- the file as it was: PRAGMA user_version = 0; journal_mode = wal
-- seeded by tools/schema-corpus/seed.py (the upgrade look's seeding, as far as the release can):
--   started the release's own binary on a fresh data directory, its prikk first on PATH
--   no account, token or session: before 0.10.0 no command makes an account and a sign-in needs a provider at a public https address (not possible here); the release was started and stopped, and what it made at the start is its database
--   stopped the server with SIGTERM: exit status -15
--   what the server printed (1 lines): planeter listening on http://127.0.0.1:37703 (db: <run>/data/state.db)
-- passwords, tokens and sign-in cookies are throw-away (made for this run, kept nowhere else); no row was added by SQL;
-- the one thing written over is the run's directory in `repositories.path`, which reads /corpus here (no path of a machine is kept)
-- load it:  sqlite3 FILE < this-file   (or Python's executescript); the file's own pages (free pages, the log) are not in a dump
BEGIN TRANSACTION;
CREATE TABLE accounts (
    user          TEXT PRIMARY KEY,
    display_name  TEXT NOT NULL,
    email         TEXT,
    password_hash TEXT
);
CREATE TABLE deploy_keys (
    fingerprint TEXT PRIMARY KEY,
    registrant  TEXT NOT NULL,
    repo_id     TEXT NOT NULL,
    write       INTEGER NOT NULL
);
CREATE TABLE org_roles (
    user TEXT NOT NULL,
    org  TEXT NOT NULL,
    role TEXT NOT NULL,                      -- 'member' | 'admin'
    PRIMARY KEY (user, org)
);
CREATE TABLE repo_grants (
    subject_kind TEXT NOT NULL,              -- 'user' | 'team'
    subject      TEXT NOT NULL,
    repo_id      TEXT NOT NULL,
    role         TEXT NOT NULL,              -- 'read' | 'write' | 'maintain' | 'admin'
    PRIMARY KEY (subject_kind, subject, repo_id)
);
CREATE TABLE repositories (
    repo_id              TEXT PRIMARY KEY,
    owner_kind           TEXT NOT NULL,      -- 'user' | 'org'
    owner                TEXT NOT NULL,
    name                 TEXT NOT NULL,
    visibility           TEXT NOT NULL,      -- 'public' | 'internal' | 'private'
    created_at           INTEGER NOT NULL,
    prikk_format_version TEXT,
    path                 TEXT NOT NULL,
    UNIQUE (owner_kind, owner, name)
);
CREATE TABLE ssh_keys (
    fingerprint TEXT PRIMARY KEY,
    user        TEXT NOT NULL,
    access      TEXT NOT NULL,
    repos       TEXT,
    expires_at  INTEGER
);
CREATE TABLE team_members (
    user TEXT NOT NULL,
    team TEXT NOT NULL,
    PRIMARY KEY (user, team)
);
CREATE TABLE teams (
    team TEXT PRIMARY KEY,
    org  TEXT NOT NULL
);
CREATE TABLE tokens (
    hash       TEXT PRIMARY KEY,
    user       TEXT NOT NULL,
    access     TEXT NOT NULL,          -- 'read-only' | 'write' | 'full'
    repos      TEXT,                   -- NULL = all; else newline-joined repo ids
    expires_at INTEGER
);
COMMIT;
