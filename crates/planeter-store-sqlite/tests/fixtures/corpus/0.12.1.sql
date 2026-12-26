-- planeter corpus dump: the database of one release, made by that release's own binary (a text dump, never a binary file)
-- release: 0.12.1 (published 2026-12-08T15:24:14Z)
-- planeter asset: planeter-x86_64-unknown-linux-gnu.tar.gz, sha256 05d7e8b311d95930a7b1143e94930a5a275ab3072975bea8f6ca3dfe6b7480cb (equal to the published .sha256)
-- build commit: 5943f1858ae8f7efd528846d623840b84166996f
-- prikk: 0.63.0 (the prikk this release needs; its asset was checked against its published .sha256)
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
INSERT INTO "account_events" VALUES(1,'alice','created','operator','',1798290235);
INSERT INTO "account_events" VALUES(2,'alice','password_set','operator','',1798290235);
INSERT INTO "account_events" VALUES(3,'bob','created','operator','',1798290235);
INSERT INTO "account_events" VALUES(4,'bob','password_set','operator','',1798290235);
INSERT INTO "account_events" VALUES(5,'alice','token_created','operator','corpus	full	0	2026-12-28',1798290235);
CREATE TABLE accounts (
    user          TEXT PRIMARY KEY,
    display_name  TEXT NOT NULL,
    email         TEXT,
    password_hash TEXT
, created_at INTEGER, disabled_at INTEGER, disabled_reason TEXT, password_changed_at INTEGER, handle_key TEXT, handle_collides INTEGER NOT NULL DEFAULT 0);
INSERT INTO "accounts" VALUES('alice','Alice',NULL,'$argon2id$v=19$m=19456,t=2,p=1$l7gcRkhDyHnQxsHKORWuGQ$IXCtrBI9/ED8l7l1nQxGIGTVIWGWb/erUdSU8URG/QM',1798290235,NULL,NULL,1798290235,'alice',0);
INSERT INTO "accounts" VALUES('bob','Bob',NULL,'$argon2id$v=19$m=19456,t=2,p=1$Ak/sRUEK/HJtr2/DIi4wsQ$X2/jukMB9yDM7c+ynx1tIxdwelUyZtvI/D3u3MP/j5s',1798290235,NULL,NULL,1798290235,'bob',0);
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
INSERT INTO "changes" VALUES('c-1462155fc630c0781e9d44fd','84u4v5pupl9hwu1x','corpus proposal','','heads/main','open',NULL,'alice',1798290239,1798290239,NULL);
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
INSERT INTO "intents" VALUES('i-bf7d4466d75eb79d6c57e38d','84u4v5pupl9hwu1x','sha256:82ac8290fc15ac380effab9fd3ad4897241e60b84c4ed65274969f460c1add7e',X'','alice',1798290239,1,'complete',1798290239,'v-764b98bcf94f6c86424e64cf',816);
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
INSERT INTO "login_sessions" VALUES('0eff0b6fa60847700840cc7ce14f82a6c263405386a3c3617f149babf6846c48','hjTQqUlIB2KJh1PqZ54HjQ','alice',1798290235,1798895035,1798290235);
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
INSERT INTO "repo_grants" VALUES('user','alice','84u4v5e3ek7e80ee','admin');
INSERT INTO "repo_grants" VALUES('user','alice','84u4v5pupl9hwu1x','admin');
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
INSERT INTO "repo_key_events" VALUES('84u4v5e3ek7e80ee','ed25519-29687dc709592bdd','29687dc709592bdd3e3119eb4cb6af34cfec5d825170bab9ca6b40313ff98c74','creation','',NULL,1798290237,0);
INSERT INTO "repo_key_events" VALUES('84u4v5pupl9hwu1x','ed25519-29687dc709592bdd','29687dc709592bdd3e3119eb4cb6af34cfec5d825170bab9ca6b40313ff98c74','creation','',NULL,1798290238,0);
CREATE TABLE repo_revisions (
    repo_id  TEXT PRIMARY KEY,
    revision INTEGER NOT NULL
);
INSERT INTO "repo_revisions" VALUES('84u4v5pupl9hwu1x',1);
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
INSERT INTO "repositories" VALUES('84u4v5e3ek7e80ee','user','alice','history','private',1798290237,NULL,'/corpus/data/repos/84/84u4v5e3ek7e80ee','members','ready');
INSERT INTO "repositories" VALUES('84u4v5pupl9hwu1x','user','alice','proposed','private',1798290238,NULL,'/corpus/data/repos/84/84u4v5pupl9hwu1x','members','ready');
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
INSERT INTO "revisions" VALUES('v-764b98bcf94f6c86424e64cf','c-1462155fc630c0781e9d44fd','84u4v5pupl9hwu1x',1,'sha256:82ac8290fc15ac380effab9fd3ad4897241e60b84c4ed65274969f460c1add7e',816,'18612393448e5f8c415ec143c3b372f390acd1633d60f591cbbe6c19c714af8c',X'4CAB6E8F239DB9F5BF4050EFBDEF38C990611AEEF6BCA1C210190F70DAC14F94',X'B2C61334C14AE293F8818AB112BE19516FE7CC3D99E94FEF6B6D1ECB44270BDC',NULL,'[["4cab6e8f239db9f5bf4050efbdef38c990611aeef6bca1c210190f70dac14f94","Sound (ed25519-29687dc709592bdd)"]]','alice','["ed25519-29687dc709592bdd"]',1798290239);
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
INSERT INTO "tokens" VALUES('sha256$f436b5091547ba7f983b5e70dfe94431069dc0faf90c74a0a855f67a51d98090','alice','full',NULL,1798463035,'5eefcef7817ae31b','corpus',1798290235,1798290236);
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
INSERT INTO "sqlite_sequence" VALUES('account_events',5);
COMMIT;
