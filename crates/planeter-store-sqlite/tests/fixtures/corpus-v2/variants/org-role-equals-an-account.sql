-- hand-made: a real dump with rows added by SQL; no release made this file
-- (it is not a release's database: it is an INPUT of migration 2 of 0.17.0, made so that the collisions of RFC 016 Amendment 3 have rows to be found in;
--  finding 2 of the amendment: no path of ours can make these rows)
-- starts from the real 0.15.0 dump of this directory (fresh-0.15.0.sql, sha256 cbb6c2a5f01033f8c14377e4a3d25ef57b64d4d6088141cb2a84b65fc85f77c5)
--   release: 0.15.0 (published 2026-12-28T04:09:52Z)
--   planeter asset: planeter-x86_64-unknown-linux-gnu.tar.gz, sha256 5fa5f3660c21e107bebf17965b7179197c494dda3525ff968872ef01eba54aba (equal to the published .sha256)
--   build commit: f331297b0780f77e57082e2b99eb4ba7a887c9cb
-- how: the SQL below was run on the real dump, nothing else; the added rows sit before the COMMIT of the dump itself
-- what was added (the SQL, exactly):
--   INSERT INTO accounts (user, display_name, email, password_hash, created_at, handle_key, handle_collides) VALUES ('alice', 'Alice', NULL, NULL, 1798500001, 'alice', 0);
--   INSERT INTO accounts (user, display_name, email, password_hash, created_at, handle_key, handle_collides) VALUES ('bob', 'Bob', NULL, NULL, 1798500002, 'bob', 0);
--   INSERT INTO org_roles (user, org, role) VALUES ('bob', 'Alice', 'admin');
--   INSERT INTO repositories (repo_id, owner_kind, owner, name, visibility, created_at, prikk_format_version, path, proposals, state) VALUES ('hand-made-repo-1', 'org', 'ALICE', 'tools', 'private', 1798500010, NULL, '/corpus/repos/ALICE/tools', 'members', 'ready');
-- an account `alice`; a role in an organization `Alice` held by the account `bob`; a repository of kind `org` owned by `ALICE`.
-- the labelled fact: the key `alice` is held by three principals (the account, the organization `Alice`, the organization `ALICE`).
-- load it:  sqlite3 FILE < this-file   (or Python's executescript); a dump does not carry the file's own pages or log
BEGIN TRANSACTION;
CREATE TABLE account_events (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    account TEXT NOT NULL,
    kind    TEXT NOT NULL CHECK (kind IN ('created', 'password_set', 'password_changed', 'identity_linked', 'identity_unlinked',
                                          'token_created', 'token_revoked', 'session_ended', 'role_granted', 'role_revoked',
                                          'disabled', 'enabled', 'signed_in_new_method')),
    "by"    TEXT NOT NULL CHECK ("by" IN ('self', 'operator', 'provider')),
    detail  TEXT NOT NULL DEFAULT '',
    at      INTEGER NOT NULL
);
CREATE TABLE accounts (
    user          TEXT PRIMARY KEY,
    display_name  TEXT NOT NULL,
    email         TEXT,
    password_hash TEXT
, created_at INTEGER, disabled_at INTEGER, disabled_reason TEXT, password_changed_at INTEGER, handle_key TEXT, handle_collides INTEGER NOT NULL DEFAULT 0);
CREATE TABLE changes (
    change_id     TEXT PRIMARY KEY,
    repo_id       TEXT NOT NULL,
    title         TEXT NOT NULL,
    description   TEXT NOT NULL,
    target_ref    TEXT,
    state         TEXT NOT NULL CHECK (state IN ('open', 'landed', 'closed')),
    closed_reason TEXT,
    opened_by     TEXT NOT NULL,
    opened_at     INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL,
    retain_until  INTEGER
);
CREATE TABLE comment_moderation (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    comment_id TEXT NOT NULL REFERENCES comments (comment_id),
    action     TEXT NOT NULL CHECK (action IN ('hide', 'unhide')),
    by_user    TEXT NOT NULL,
    reason     TEXT,
    at         INTEGER NOT NULL,
    CHECK ((action = 'hide') = (reason IS NOT NULL))
);
CREATE TABLE comments (
    comment_id    TEXT PRIMARY KEY,
    change_id     TEXT NOT NULL REFERENCES changes (change_id),
    revision_seq  INTEGER NOT NULL CHECK (revision_seq >= 1),
    patch_id      TEXT CHECK (patch_id IS NULL OR length(patch_id) = 64),
    path          TEXT CHECK (path IS NULL OR (length(path) >= 1 AND length(path) <= 1024)),
    line_from     INTEGER CHECK (line_from IS NULL OR line_from >= 1),
    line_to       INTEGER CHECK (line_to IS NULL OR line_to >= 1),
    parent_id     TEXT REFERENCES comments (comment_id),
    author        TEXT NOT NULL CHECK (length(author) >= 1),
    body          TEXT NOT NULL CHECK (length(trim(body, ' ' || char(9, 10, 13))) >= 1 AND length(CAST(body AS BLOB)) <= 16384),
    created_at    INTEGER NOT NULL,
    hidden_by     TEXT,
    hidden_reason TEXT,
    hidden_at     INTEGER,
    CHECK ((line_from IS NULL) = (line_to IS NULL)),
    CHECK (line_from IS NULL OR line_from <= line_to),
    CHECK (line_from IS NULL OR path IS NOT NULL),
    CHECK ((hidden_by IS NULL AND hidden_reason IS NULL AND hidden_at IS NULL)
        OR (hidden_by IS NOT NULL AND hidden_reason IS NOT NULL AND hidden_at IS NOT NULL
            AND length(trim(hidden_reason, ' ' || char(9, 10, 13))) >= 1))
);
CREATE TABLE decision_history (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    change_id    TEXT NOT NULL REFERENCES changes (change_id),
    revision_seq INTEGER NOT NULL CHECK (revision_seq >= 1),
    reviewer     TEXT NOT NULL,
    verdict      TEXT NOT NULL CHECK (verdict IN ('approve', 'request-changes')),
    note         TEXT,
    created_at   INTEGER NOT NULL,
    superseded_at INTEGER NOT NULL
);
CREATE TABLE decisions (
    change_id    TEXT NOT NULL REFERENCES changes (change_id),
    revision_seq INTEGER NOT NULL CHECK (revision_seq >= 1),
    reviewer     TEXT NOT NULL CHECK (length(reviewer) >= 1),
    verdict      TEXT NOT NULL CHECK (verdict IN ('approve', 'request-changes')),
    note         TEXT CHECK (note IS NULL OR length(CAST(note AS BLOB)) <= 2048),
    created_at   INTEGER NOT NULL,
    PRIMARY KEY (change_id, revision_seq, reviewer)
);
CREATE TABLE deliveries (
    delivery_id    TEXT PRIMARY KEY,
    repo_id        TEXT NOT NULL,
    principal      TEXT NOT NULL,
    state          TEXT NOT NULL CHECK (state IN ('staged','reported','confirmed','exchanged','reaccepting','done','failed','abandoned','expired')),
    archive_digest TEXT NOT NULL,
    archive_bytes  INTEGER NOT NULL CHECK (archive_bytes >= 0),
    stage_dir      TEXT NOT NULL,
    old_tip        TEXT,
    new_tip        TEXT,
    report_json    TEXT,
    reason         TEXT,
    created_at     INTEGER NOT NULL,
    updated_at     INTEGER NOT NULL,
    finished_at    INTEGER
);
CREATE TABLE deploy_keys (
    fingerprint TEXT PRIMARY KEY,
    registrant  TEXT NOT NULL,
    repo_id     TEXT NOT NULL,
    write       INTEGER NOT NULL
);
CREATE TABLE intents (
    intent_id       TEXT PRIMARY KEY,
    repo_id         TEXT NOT NULL,
    artifact_digest TEXT NOT NULL,
    pending_before  BLOB NOT NULL,         -- 32 raw bytes per id; written once, by the first attempt
    principal       TEXT NOT NULL,
    started_at      INTEGER NOT NULL,
    attempts        INTEGER NOT NULL CHECK (attempts >= 1),
    state           TEXT NOT NULL CHECK (state IN ('open', 'complete', 'abandoned')),
    completed_at    INTEGER,
    revision_id     TEXT REFERENCES revisions (revision_id),
    artifact_bytes  INTEGER NOT NULL DEFAULT 0   -- owed while the intent is open (IS-50); 0 for rows made before
);
CREATE TABLE lease_holders (
    holder_id  TEXT PRIMARY KEY,
    repo_id    TEXT NOT NULL,
    class      TEXT NOT NULL,        -- 'X' | 'W'
    operation  TEXT NOT NULL,
    boot_id    TEXT NOT NULL,
    since_unix INTEGER NOT NULL
);
CREATE TABLE login_sessions (
    id_hash      TEXT PRIMARY KEY,
    handle       TEXT NOT NULL UNIQUE,
    user         TEXT NOT NULL,
    created_at   INTEGER NOT NULL,
    expires_at   INTEGER NOT NULL,
    last_used_at INTEGER NOT NULL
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
CREATE TABLE recoveries (
    recovery_id TEXT PRIMARY KEY,
    repo_id     TEXT NOT NULL,
    actor       TEXT NOT NULL,
    started_at  INTEGER NOT NULL,
    ended_at    INTEGER,
    outcome     TEXT
);
CREATE TABLE recovery_steps (
    recovery_id TEXT NOT NULL REFERENCES recoveries (recovery_id),
    seq         INTEGER NOT NULL CHECK (seq >= 1),
    name        TEXT NOT NULL,
    started_at  INTEGER NOT NULL,
    ended_at    INTEGER,
    outcome     TEXT,
    detail      TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (recovery_id, seq)
);
CREATE TABLE repo_flags (
    repo_id        TEXT PRIMARY KEY,
    needs_recovery INTEGER NOT NULL CHECK (needs_recovery IN (0, 1)),
    reason         TEXT,
    since          INTEGER
);
CREATE TABLE repo_grants (
    subject_kind TEXT NOT NULL,              -- 'user' | 'team'
    subject      TEXT NOT NULL,
    repo_id      TEXT NOT NULL,
    role         TEXT NOT NULL,              -- 'read' | 'write' | 'maintain' | 'admin'
    PRIMARY KEY (subject_kind, subject, repo_id)
);
CREATE TABLE repo_key_events (
    repo_id     TEXT NOT NULL,
    key_id      TEXT NOT NULL,
    public_key  TEXT NOT NULL,
    source      TEXT NOT NULL CHECK (source IN ('creation','delivery','operator')),
    detail      TEXT NOT NULL DEFAULT '',
    delivery_id TEXT,
    recorded_at INTEGER NOT NULL,
    backfilled  INTEGER NOT NULL DEFAULT 0 CHECK (backfilled IN (0, 1)),
    PRIMARY KEY (repo_id, public_key)
);
CREATE TABLE repo_revisions (
    repo_id  TEXT PRIMARY KEY,
    revision INTEGER NOT NULL
);
CREATE TABLE repo_stages (
    stage_id       TEXT PRIMARY KEY,
    principal      TEXT NOT NULL,
    owner_kind     TEXT NOT NULL CHECK (owner_kind IN ('user', 'org')),
    owner          TEXT NOT NULL,
    name           TEXT NOT NULL,
    visibility     TEXT NOT NULL CHECK (visibility IN ('public', 'internal', 'private')),
    proposals      TEXT NOT NULL CHECK (proposals IN ('members', 'any-authenticated')),
    archive_digest TEXT NOT NULL,
    archive_bytes  INTEGER NOT NULL CHECK (archive_bytes >= 0),
    created_at     INTEGER NOT NULL,
    expires_at     INTEGER NOT NULL,
    state          TEXT NOT NULL CHECK (state IN ('staged', 'confirming')),
    report         TEXT NOT NULL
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
    proposals            TEXT NOT NULL DEFAULT 'members', state TEXT NOT NULL DEFAULT 'ready' CHECK (state IN ('creating', 'ready')),   -- 'members' | 'any-authenticated' (RFC 005 D-9)
    UNIQUE (owner_kind, owner, name)
);
CREATE TABLE revisions (
    revision_id        TEXT PRIMARY KEY,
    change_id          TEXT NOT NULL REFERENCES changes (change_id),
    repo_id            TEXT NOT NULL,
    seq                INTEGER NOT NULL CHECK (seq >= 1),
    artifact_digest    TEXT NOT NULL,
    artifact_bytes     INTEGER NOT NULL CHECK (artifact_bytes >= 0),
    declared_base      TEXT,
    claim_ids          BLOB NOT NULL,      -- 32 raw bytes per id
    added_patch_ids    BLOB NOT NULL,      -- 32 raw bytes per id
    declared_patch_ids BLOB,               -- NULL: no declaration (a push by plain prikk)
    claim_outcomes     TEXT NOT NULL,      -- JSON
    submitter          TEXT NOT NULL,
    author_key_ids     TEXT NOT NULL,      -- JSON
    created_at         INTEGER NOT NULL,
    UNIQUE (change_id, seq),
    UNIQUE (repo_id, artifact_digest)
);
CREATE TABLE schema_migrations (
    version    INTEGER PRIMARY KEY,
    name       TEXT NOT NULL,
    applied_at INTEGER NOT NULL,
    applied_by TEXT NOT NULL
);
INSERT INTO "schema_migrations" VALUES(1,'baseline',1798510396,'0.15.0');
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
, id TEXT, name TEXT, created_at INTEGER, last_used_at INTEGER);
CREATE INDEX changes_by_repo_state ON changes (repo_id, state);
CREATE INDEX changes_open_by_principal ON changes (repo_id, opened_by, state);
CREATE INDEX revisions_by_submitter ON revisions (repo_id, submitter);
CREATE UNIQUE INDEX intents_one_open_per_artifact ON intents (repo_id, artifact_digest) WHERE state = 'open';
CREATE INDEX repo_stages_by_principal ON repo_stages (principal);
CREATE INDEX recoveries_by_repo ON recoveries (repo_id, started_at);
CREATE INDEX comments_by_change ON comments (change_id, created_at, comment_id);
CREATE INDEX comments_by_author ON comments (change_id, author, created_at);
CREATE INDEX comments_by_parent ON comments (parent_id);
CREATE TRIGGER comments_never_deleted BEFORE DELETE ON comments
BEGIN SELECT RAISE(ABORT, 'comments are never deleted'); END;
CREATE TRIGGER comments_immutable
BEFORE UPDATE OF comment_id, change_id, revision_seq, patch_id, path, line_from, line_to, parent_id, author, body, created_at ON comments
BEGIN SELECT RAISE(ABORT, 'comments are immutable'); END;
CREATE TRIGGER comments_thread_depth BEFORE INSERT ON comments WHEN NEW.parent_id IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'a thread is one level deep within one proposal')
    WHERE NOT EXISTS (SELECT 1 FROM comments p WHERE p.comment_id = NEW.parent_id AND p.parent_id IS NULL AND p.change_id = NEW.change_id);
END;
CREATE TRIGGER comments_written_visible BEFORE INSERT ON comments WHEN NEW.hidden_by IS NOT NULL
BEGIN SELECT RAISE(ABORT, 'a comment is written visible; hiding is a separate act'); END;
CREATE TRIGGER comment_moderation_append_only_u BEFORE UPDATE ON comment_moderation
BEGIN SELECT RAISE(ABORT, 'the moderation log is append-only'); END;
CREATE TRIGGER comment_moderation_append_only_d BEFORE DELETE ON comment_moderation
BEGIN SELECT RAISE(ABORT, 'the moderation log is append-only'); END;
CREATE INDEX decisions_by_reviewer ON decisions (change_id, reviewer, created_at);
CREATE INDEX decision_history_by_reviewer ON decision_history (change_id, reviewer, created_at);
CREATE TRIGGER decision_history_append_only_u BEFORE UPDATE ON decision_history
BEGIN SELECT RAISE(ABORT, 'the decision history is append-only'); END;
CREATE TRIGGER decision_history_append_only_d BEFORE DELETE ON decision_history
BEGIN SELECT RAISE(ABORT, 'the decision history is append-only'); END;
CREATE UNIQUE INDEX deliveries_one_in_flight ON deliveries (repo_id)
    WHERE state NOT IN ('done', 'failed', 'abandoned', 'expired');
CREATE INDEX deliveries_by_repo ON deliveries (repo_id, finished_at);
CREATE INDEX login_sessions_user ON login_sessions (user, created_at);
CREATE INDEX login_sessions_expires ON login_sessions (expires_at);
CREATE INDEX account_events_by_account ON account_events (account, id);
CREATE UNIQUE INDEX accounts_handle_key ON accounts (handle_key) WHERE handle_collides = 0;
CREATE UNIQUE INDEX tokens_id ON tokens (id);
DELETE FROM "sqlite_sequence";
INSERT INTO accounts (user, display_name, email, password_hash, created_at, handle_key, handle_collides) VALUES ('alice', 'Alice', NULL, NULL, 1798500001, 'alice', 0);
INSERT INTO accounts (user, display_name, email, password_hash, created_at, handle_key, handle_collides) VALUES ('bob', 'Bob', NULL, NULL, 1798500002, 'bob', 0);
INSERT INTO org_roles (user, org, role) VALUES ('bob', 'Alice', 'admin');
INSERT INTO repositories (repo_id, owner_kind, owner, name, visibility, created_at, prikk_format_version, path, proposals, state) VALUES ('hand-made-repo-1', 'org', 'ALICE', 'tools', 'private', 1798500010, NULL, '/corpus/repos/ALICE/tools', 'members', 'ready');
COMMIT;
