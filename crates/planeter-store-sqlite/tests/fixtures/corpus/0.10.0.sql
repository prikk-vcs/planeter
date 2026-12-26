-- planeter corpus dump: the database of one release, made by that release's own binary (a text dump, never a binary file)
-- release: 0.10.0 (published 2026-11-28T10:21:33Z)
-- planeter asset: planeter-x86_64-unknown-linux-gnu.tar.gz, sha256 d0ba65c0a572feebf458a507fca1acdced55d7e4e299f473df7f52b3540499cf (equal to the published .sha256)
-- build commit: f865bfe0e0bc24da118826c1c88612f0164b4ad4
-- prikk: 0.58.0 (the prikk this release needs; its asset was checked against its published .sha256)
-- made: 2026-12-26; the server was stopped with SIGTERM (exit status 0) and the file was read after the stop
-- the file as it was: PRAGMA user_version = 0; journal_mode = wal
-- seeded by tools/schema-corpus/seed.py (the upgrade look's seeding, as far as the release can):
--   started the release's own binary on a fresh data directory, its prikk first on PATH
--   operator account create alice: done
--   operator account create bob: done
--   operator token create alice: done
--   sign-in of alice by the form: status 303 (a session was made)
--   created alice/history from the maintainer's archive (the keys adopted): status 201
--   created alice/proposed from the maintainer's archive (the keys adopted): status 201
--   a proposal on alice/proposed: status 201
--   stopped the server with SIGTERM: exit status 0
--   what the server printed (25 lines): planeter: artifact store at <run>/data/artifacts (0 orphaned partial file(s) removed) | planeter: export spool at <run>/data/spool (budget 64 MiB, 0 orphaned partial file(s) removed) | planeter: start-up sweep: 0 unfinished creation(s) and 0 stray director(ies) removed, 0 stage(s) removed | planeter: repositories can be created from an archive: up to 100 MiB, 600 s deadline, 1024 MiB of staged arc
-- passwords, tokens and sign-in cookies are throw-away (made for this run, kept nowhere else); no row was added by SQL;
-- the one thing written over is the run's directory in `repositories.path`, which reads /corpus here (no path of a machine is kept)
-- load it:  sqlite3 FILE < this-file   (or Python's executescript); the file's own pages (free pages, the log) are not in a dump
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
INSERT INTO "account_events" VALUES(1,'alice','created','operator','',1798290160);
INSERT INTO "account_events" VALUES(2,'alice','password_set','operator','',1798290160);
INSERT INTO "account_events" VALUES(3,'bob','created','operator','',1798290160);
INSERT INTO "account_events" VALUES(4,'bob','password_set','operator','',1798290160);
INSERT INTO "account_events" VALUES(5,'alice','token_created','operator','corpus	full	0	2026-12-28',1798290160);
CREATE TABLE accounts (
    user          TEXT PRIMARY KEY,
    display_name  TEXT NOT NULL,
    email         TEXT,
    password_hash TEXT
, created_at INTEGER, disabled_at INTEGER, disabled_reason TEXT, password_changed_at INTEGER, handle_key TEXT, handle_collides INTEGER NOT NULL DEFAULT 0);
INSERT INTO "accounts" VALUES('alice','Alice',NULL,'$argon2id$v=19$m=19456,t=2,p=1$jHeRVTQMK5rWcPI1e4iBRQ$7B0siRzvsnSmvds3RvFLTpMvbhB8Bszadiq3fym0acU',1798290160,NULL,NULL,1798290160,'alice',0);
INSERT INTO "accounts" VALUES('bob','Bob',NULL,'$argon2id$v=19$m=19456,t=2,p=1$VyWnHM4m4yFIqL4O9GQMqA$Xv+LnfEEscXmiCiIuH/vZkT+sTpaH57l+ZtU+wG+3w0',1798290160,NULL,NULL,1798290160,'bob',0);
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
INSERT INTO "changes" VALUES('c-05e5b7e73cfd15e6e3bff17c','84u4ul6t0sga9efy','corpus proposal','','heads/main','open',NULL,'alice',1798290164,1798290164,NULL);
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
INSERT INTO "intents" VALUES('i-e0ad8b40ef3b444f44a09002','84u4ul6t0sga9efy','sha256:77cd148ad05f8e07683c24f940fe14c2602c91abfb71cbefb7b7e3daaba0bbaa',X'','alice',1798290164,1,'complete',1798290164,'v-44c813f1cd9dee98c5f6d503',816);
CREATE TABLE lease_holders (
    holder_id  TEXT PRIMARY KEY,
    repo_id    TEXT NOT NULL,
    class      TEXT NOT NULL,        -- 'X' | 'W'
    operation  TEXT NOT NULL,
    boot_id    TEXT NOT NULL,
    since_unix INTEGER NOT NULL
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
INSERT INTO "repo_grants" VALUES('user','alice','84u4ukuldalhe9jl','admin');
INSERT INTO "repo_grants" VALUES('user','alice','84u4ul6t0sga9efy','admin');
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
INSERT INTO "repo_key_events" VALUES('84u4ukuldalhe9jl','ed25519-85a6904e18ebe6c0','85a6904e18ebe6c0db0a9aa5b6e7fe38c3bda4ad0df6ff48f3293030cd0ca383','creation','',NULL,1798290162,0);
INSERT INTO "repo_key_events" VALUES('84u4ul6t0sga9efy','ed25519-85a6904e18ebe6c0','85a6904e18ebe6c0db0a9aa5b6e7fe38c3bda4ad0df6ff48f3293030cd0ca383','creation','',NULL,1798290163,0);
CREATE TABLE repo_revisions (
    repo_id  TEXT PRIMARY KEY,
    revision INTEGER NOT NULL
);
INSERT INTO "repo_revisions" VALUES('84u4ul6t0sga9efy',1);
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
INSERT INTO "repositories" VALUES('84u4ukuldalhe9jl','user','alice','history','private',1798290162,NULL,'/corpus/data/repos/84/84u4ukuldalhe9jl','members','ready');
INSERT INTO "repositories" VALUES('84u4ul6t0sga9efy','user','alice','proposed','private',1798290163,NULL,'/corpus/data/repos/84/84u4ul6t0sga9efy','members','ready');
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
INSERT INTO "revisions" VALUES('v-44c813f1cd9dee98c5f6d503','c-05e5b7e73cfd15e6e3bff17c','84u4ul6t0sga9efy',1,'sha256:77cd148ad05f8e07683c24f940fe14c2602c91abfb71cbefb7b7e3daaba0bbaa',816,'ecaeffa5d6b12789edf9bb49892cc4db9e34c779d3f29298c4b315a27a17fc62',X'1E3F8BCC2E5930397E27E80E5D7D74DF78A4C75E4470A458E44987A1FE854A2C',X'EBAC1DF3FF1D63D051E28B6034C68C38DB74841B160B666E4365701CBC2F03AC',NULL,'[["1e3f8bcc2e5930397e27e80e5d7d74df78a4c75e4470a458e44987a1fe854a2c","Sound (ed25519-85a6904e18ebe6c0)"]]','alice','["ed25519-85a6904e18ebe6c0"]',1798290164);
CREATE TABLE sessions (
    id         TEXT PRIMARY KEY,
    user       TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);
INSERT INTO "sessions" VALUES('-ee-52j4N_soZgqOY4mgt3PBhhnoTqXk3vTHRkJjlbU','alice',1798290160,1798894960);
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
INSERT INTO "tokens" VALUES('sha256$f5d4cd49d0b5e21c745b02b2ea2996445a49cc2facbc12c07dab8b2fd6bf7a1b','alice','full',NULL,1798462960,'99d188e4ae942918','corpus',1798290160,1798290161);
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
CREATE INDEX account_events_by_account ON account_events (account, id);
CREATE UNIQUE INDEX accounts_handle_key ON accounts (handle_key) WHERE handle_collides = 0;
CREATE UNIQUE INDEX tokens_id ON tokens (id);
DELETE FROM "sqlite_sequence";
INSERT INTO "sqlite_sequence" VALUES('account_events',5);
COMMIT;
