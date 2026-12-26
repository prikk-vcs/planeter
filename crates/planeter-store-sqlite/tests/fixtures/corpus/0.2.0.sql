-- planeter corpus dump: the database of one release, made by that release's own binary (a text dump, never a binary file)
-- release: 0.2.0 (published 2026-09-23T20:59:38Z)
-- planeter asset: planeter-x86_64-unknown-linux-gnu.tar.gz, sha256 3364e71a2ff3c4cad021d2da47f1f504362a4a96b1278ea058e1d08b71ca0aa1 (equal to the published .sha256)
-- build commit: 989a55e8c2d13693b074a074f2bbe5137f0ffccd
-- prikk: 0.46.0 (the prikk this release needs; its asset was checked against its published .sha256)
-- made: 2026-12-26; the server was stopped with SIGTERM (exit status -15) and the file was read after the stop
-- the file as it was: PRAGMA user_version = 0; journal_mode = wal
-- seeded by tools/schema-corpus/seed.py (the upgrade look's seeding, as far as the release can):
--   started the release's own binary on a fresh data directory, its prikk first on PATH
--   no account, token or session: before 0.10.0 no command makes an account and a sign-in needs a provider at a public https address (not possible here); the release was started and stopped, and what it made at the start is its database
--   stopped the server with SIGTERM: exit status -15
--   what the server printed (1 lines): planeter listening on http://127.0.0.1:47947 (db: <run>/data/state.db)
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
CREATE TABLE oidc_links (
    issuer  TEXT NOT NULL,
    subject TEXT NOT NULL,
    user    TEXT NOT NULL,
    PRIMARY KEY (issuer, subject)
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
CREATE TABLE sessions (
    id         TEXT PRIMARY KEY,
    user       TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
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
