# Changelog

Releases are bare version tags; each section is the release's notes (assembled into the GitHub
release by `release.yml`). Kept by hand, per release, so nothing here goes stale by templating.

## [0.17.0] — unreleased until tagged — handle keys and the account log

0.17.0 is **the first release whose database change an older program cannot undo: schema version 2.** What it changes is one rule made true in the engine: **a handle is one name in one namespace.** An organization, a team or a repository owner cannot take a name that an account holds, whatever its case (until now only the accounts checked, and only in Rust). **Nothing a person can do today breaks that rule** (a repository's owner is always an account, and organizations and teams have no lifecycle yet), so no person sees a difference; the rule is in place before the organization lifecycle needs it. The lower-case form of the name is **stored** (`org_roles.org_key`, `teams.org_key`, `repositories.owner_key`), so the database itself holds the rule's other half; and the account log is **append-only in the engine**: two triggers refuse an `UPDATE` or a `DELETE` of a row of `account_events`. **A start on an old file does not run the change.** The server refuses a file that needs it, with one sentence, and changes nothing; the operator stops the server, **takes a copy of the database**, and runs **`planeter operator database upgrade --yes`** (without `--yes` it only says what it would do). **The way back is the copy**: the program makes none. Nothing else changes for a person: no page, route, API field or message of a page differs.

### Before you upgrade (an operator)

1. **Stop the server.** The command takes the same lock the server does and refuses while a server runs.
2. **Take a copy of the database file** (`planeter.db` in the container, or the file `PLANETER_DB` names, with its `-wal` and `-shm` files if they are there). **The program makes no copy; the copy is the only way back.**
3. **Look first:** `planeter operator database upgrade`. It says which upgrades are waiting, how big the database is, **how much free room the upgrade needs and how much is free**, and ends *Nothing was changed. Take a copy of the database first, then run: planeter operator database upgrade --yes.* It writes nothing.
4. **Then do it:** `planeter operator database upgrade --yes`. It says `The database was brought up to date, to schema version 2, in {seconds} s.` A second `--yes` says that there is nothing to do.
5. **Start the server.**
6. **In the container** the same command runs in the image against the volume, with the server's container stopped (the image's entry point is `planeter`; the volume is `/var/lib/planeter`). The exact commands, with the copy, are in [`docs/container.md`](docs/container.md), *Upgrading the database*.
7. **If you skip it:** the server refuses to start and says what to do, in one sentence and in the language of the environment: *This database needs an upgrade that an older planeter cannot undo. Take a copy of it first, then run: planeter operator database upgrade --yes. Nothing was changed.* (Japanese: *このデータベースには、古い planeter では元に戻せないアップグレードが必要です。先にデータベースのコピーを取ってから、次を実行してください: planeter operator database upgrade --yes。何も変えていません。*) The file is as it was. Every `planeter operator` command that opens the database says the same and exits 5.
8. **A new database file** (no table yet) takes the change at its first open, in the same transaction as the rest; nothing to run.
9. **The prikk floor is unchanged: 0.71.0 or later.** 0.17.0 was tried with 0.71.0 (the floor) and 0.72.0.

### If you must go back

**Restore the copy.** Do not try to use the new file with an older program:

- **0.15.0 and 0.16.0 refuse a version-2 file** and name the program that made it: *This database was made by planeter 0.17.0 (schema version 2); this planeter knows schema version 1. Use planeter 0.17.0 or a later one, or restore a backup taken before this database was used with it. Nothing was changed.* They write nothing.
- **0.14.0 opens it, and is not supported on it.** It has no record of versions, so it sees nothing wrong at its open: `account list`, `token list` and the server's start work. **At the first write to a repository it fails**: the person gets `HTTP 500` and nothing is stored; the server's log says `planeter: creation: cannot reserve the repository: store: store backend error: NOT NULL constraint failed: repositories.owner_key`. (Shown on the released 0.14.0 binary; the page and the file are in the candidate's evidence.) **Do not run 0.14.0 on a version-2 file.**

### What the command prints, and what it does not

- **It prints the one sentence above** (`…brought up to date, to schema version 2…`). **It does not print the counts** (keys given, identifiers made, sign-ins ended) that the first start of 0.16.0 and before used to print for the account steps: the account steps of 0.12.0 to 0.14.0 are done by the baseline at the first open of a file from before 0.15.0, and migration 2 touches only the three tables below, the log's two triggers and the record.
- **A file of the 0.11.0 shape** (it still has the `sessions` table): the command brings it up, and **the first start of the server after it rewrites the file once, as it did before** (two lines, begin and end; the old sign-in values leave the file then). **The command asks for the room of both**: its own, and the rewrite's after it, so that a disk that is too short is refused by the command, before the old table is dropped.

### What an operator sees

- **The upgrade, as written above.** Its room: the migration needs about twice the three tables' rows and a margin, far less than the file; **on a file of the 0.11.0 shape** the command also asks for the rewrite's room (a little more than twice the file and its log, and the file's size in SQLite's temporary directory when that is another filesystem). When the room is short the command says so with the sentence that already existed (*Bringing the database up to date needs {needed} of free room in {place}; {found} is free. Free some room and try again. Nothing was changed.*) and changes nothing.
- **A handle held twice.** At the start, and in `planeter operator account list --check`, a line says when the lower-case form of a handle is held by more than one account, organization or repository owner. They keep working and **are not renamed**. At the start (English only; it is not a catalog message): `planeter: accounts: {n} handle key(s) are held by more than one account, organization or repository owner (the same when case is ignored); they keep working and are not renamed; `planeter operator account list --check` lists them`. In `--check`: the sentence *These handles are held by more than one account, organization or repository owner, and are the same when case is ignored. They keep working and were not renamed:* and one line per key.
- **Six messages are new** (English and Japanese, in the catalog of `planeter-web`): `operator.database.help.summary` (the line `planeter operator` lists for the command), `operator.database.preview` (what the command says without `--yes`), `operator.database.migration_2` (the name of the upgrade in that list), `operator.database.nothing_to_do` (a second `--yes`), `operator.account.check.explain_keys` (the sentence above `--check`'s key lines) and `provider.line.schema_needs_upgrade` (the refusal of a start or a command). The sentence of the act's success is the 0.15.0 one (`provider.line.schema_migrated`), and the room sentence the 0.15.0 one (`provider.line.schema_no_room`).
- **The rule, for writers:** an account whose handle's lower-case form an organization, a team or a repository owner holds is refused (a repository owner, a team or an organization whose key another principal holds gets the existing answer for a name that is taken, **in the store; no page or command makes an organization or a team yet, and a repository's owner is always an account**), with the sentence that already says a handle is taken (*The handle {handle} is already in use (handles are compared without regard to case, and organizations and repository owners count). Choose another.*). A principal is `(kind, spelling)`: an account is `('user', its handle)`; a role or a team, `('org', its spelling)`; a repository's owner, `(its kind, its spelling)`; a repository owned by a person is the account's own, so an account may place a repository under its own name.
- **The log's triggers:** an `UPDATE` or `DELETE` of a row of `account_events` is refused by the engine (`account_events is append-only`). **Someone who holds the file can still drop a trigger**; the triggers are the engine's refusal for the program, not a guard against the file's owner.
- **A start or a command on a current file writes nothing**, as in 0.15.0 and 0.16.0.

### What a person sees

Nothing new. No page, route, API field, token, cookie or setting changes (the equality look is in the candidate's evidence). The version string of the server and of the OpenAPI document is the one thing that differs.

### Japanese

**Six messages are new** (the six above); none was changed. Their English and Japanese texts are in the candidate's review request, as a table, for the architect to read and sign off at the tag commit. `planeter-i18n-sheet --status` before this package's last commit and after it is in the same request.

### If you build on the `planeter-*` crates

Every crate moves to 0.17.0. In 0.x a breaking change is a minor bump; **these are the breaking ones**: **`AccountOps` (planeter-auth) has a new required method, `key_collisions`** (an engine that implements the trait must write it; `planeter-store-sqlite` does), **`planeter_store_sqlite::OpenError` has a new variant, `NeedsUpgrade { pending }`**, and **`planeter_web::catalog::Key` has six new variants**; none of the two enums is `#[non_exhaustive]` (a `match` without a wildcard stops compiling). Everything else is an addition.

- **`planeter-auth`:** **breaking:** `AccountOps::key_collisions`. New: `AccountService::key_collisions` (a state, read and never written: the keys held by more than one principal across the four tables) and `conformance::a_handle_is_held_by_one_principal_across_the_tables` (the check an engine's own test runs). The doc of the fold says every table that holds a handle stores its key, made by one function.
- **`planeter-store-sqlite`:** **breaking:** `OpenError::NeedsUpgrade { pending }`. New: `preview(path) -> Result<Plan, OpenError>`, `upgrade(path) -> Result<Upgraded, OpenError>` (the act's two calls) and the types `Plan`, `Pending` and `Upgraded` they use (re-exported). **Under the `test-support` feature only:** the module `testing` (`TestRegistry`, `use_test_registry`, `set_test_migration_failpoint`, `Snapshot`, `VersionOne`, `version_one_file`, `production_migrations`, `bring_to_current`, `bring_to_current_reporting`, `migrations_own_need`, `open_with`, `MIGRATION_2_POINTS`) and `preview_probing` and `upgrade_probing`: **not part of the public API**. The migration, the runner and the room are private.
- **`planeter-web`:** **breaking:** `catalog::Key` has six new variants (`OperatorDatabaseHelpSummary`, `OperatorDatabasePreview`, `OperatorDatabaseNothingToDo`, `OperatorDatabaseMigration2`, `OperatorAccountCheckExplainKeys`, `ProviderLineSchemaNeedsUpgrade`). The OpenAPI document differs only in `info.version`.
- **`planeter`** (the binary): the command `operator database upgrade` and its module; the crate is not a library API.
- **`planeter-ci`, `planeter-registry`, `planeter-store`, `planeter-core`, `planeter-prikk`, `planeter-transport`, `planeter-client`, `planeter-i18n`:** no public item changed.

### What is not in this release

**The reader of prikk's `log` version 2 and the 0.73.0 floor** (planned for 0.18.0), **organization lifecycle**, **a second connection** to the database, **PostgreSQL and MariaDB**, and **several server instances** on one database. The prikk floor is **0.71.0**; the minimum compiler is **1.89.0** and the pin **1.99.1**.

## [0.16.0] — 2026-12-30 — the prikk floor is 0.71.0

0.16.0 is **a compatibility release in the manner of 0.11.0 and 0.14.0**, and it is **not a feature release**. **The prikk it needs moves from 0.70.0 to 0.71.0**, the version whose `archive export` holds about 3.0 × the largest stored file where 0.70.0 held more, and whose import waits for the disk once per chunk instead of once per object. The cost tables were measured again on 0.71.0 and on 0.72.0, and **one constant moves: the import's, from 6.0 × to 7.0 ×**. What the measuring found is fixed: **a failed archive export leaves five lock files that nothing cleared, and the server now clears them itself; the recovery no longer waits for a person at a harmless incomplete end of an object container; and prikk 0.72.0's one extra line in the listing of `unlock` is read.** A host with prikk 0.72.0 is admitted and was measured. **No database change, no new message, no new setting or route.**

### Before you upgrade

1. **Install prikk 0.71.0 or later first** (`prikk --version`), for the server and for everyone who uses `planeter-client`. The floor was 0.70.0. A server with an older prikk stops at the start with `planeter: refusing to start: unsupported prikk version 0.70.0; planeter requires >= 0.71.0`, and `planeter-client` says `Your prikk is 0.70.0, and this program needs 0.71.0 or later. Update prikk.` The container image carries 0.71.0. **0.16.0 was tried with prikk 0.71.0 (the floor) and with 0.72.0**; the floor is a minimum, and 0.72.0 is admitted.
2. **What 0.71.0 changes for what planeter runs** (the entries of its changelog that touch a command planeter runs; the others are for commands planeter never runs):
   - **`archive export` leaves out what nothing reaches.** A commit taken back with `prikk uncommit`, and history dropped with `prikk received remove`, are not in an archive made by 0.71.0 (the archive is smaller); when the walk cannot be finished, or something is damaged, it carries everything and says `not filtered: <why>`; accepted but unsealed patches are carried. **An archive made from a repository that held text that was later taken back leaves it out; an archive already held, made by an earlier prikk, may still contain it, and the floor does not clean a repository that was made from one** (prikk was told this and accepted it). The server runs `archive export` for every archive download and every delivery's re-export.
   - **`archive export` holds about 3.0 × the largest stored file** (a few MiB before). The ceiling is the operator's `PLANETER_EXPORT_MEMORY_MB` (2,048 MiB by default); the read table's rows moved with it.
   - **A first adoption of a history that fails `verify` is refused before the first write**, and **a plain import of history that does not replay no longer leaves `verify` failing** (a note, `not_replayed_notes`, exit 0; the field is added to `verify --format json` and the readers ignore it). A creation by archive and a delivery meet the first; the second concerns plain `archive import`.
   - **The import waits for the disk once per chunk** (4 MiB or 4,000 objects), not once per object: every creation, delivery and `fetch` import is faster, and an import stopped by a kill is read as before.
   - **`sync accept` prints one more line** at the end of its report (what it brought stays in the store, sealed or not, and no command removes it); the readers of that text take it. **`verify` of a repository in which a file was edited, sealed, deleted and committed (not yet sealed) now exits 0** where 0.70.0 called it damaged. **A lost object index says so and names `prikk doctor --repair-index`.** `extract` and `cat` say `damaged-repository` and `unsupported-repository-format` for two cases (planeter reads them as an id it does not branch on).
   - **The refusal ids of `archive import` and `bundle import` changed** (`author-key-conflict`, `admission-refused`, `adoption-refused`, `worktree-files-in-the-way`, `archive-not-consistent`, `unsupported-repository-format`); planeter reads `lock-conflict` only, which is unchanged, and shows prikk's own sentence for the others. A retired key's id on received history now says whether it is known.
   - **Left out, because planeter does not run the command or does not read the text:** `bundle preview`, `log --after`, `doctor --remove-stale-temps` and `worktree-status` for a stopped write, `prikk status` listing queued commits, `prikk merge`'s refusal text, `uncommit` and `received remove`, `bundle import --adopt`'s new fields, `left_out` in `archive export --format json`, the library types, and prikk's own dependency updates.
3. **Do not move a hosted repository to a format past 10.** `prikk format upgrade` is the operator's act on the host and makes every older prikk refuse the repository; planeter creates repositories at format 10, never runs `format upgrade`, and **a delivery to a repository past 10 is refused** (`unknown_format`). A creation on a host with prikk 0.72.0 makes a format-10 repository, whatever the format of the archive's source.
4. **0.16.0 changes no database.** 0.15.0 opens a database 0.16.0 has used (the file is the same; the way back is the look in the candidate's evidence).

### What an operator sees: the memory table (the import's cost, 7.0 ×)

`archive import --adopt` measured **6.288 × the largest blob** on 0.71.0, and the same on 0.70.0, so the 6.0 × the admission used until now was low; **the constant is 7.0 ×** (1.1 × the worst measured, rounded up to a tenth). **A 100 MiB archive now needs 710 MiB of the heavy pool** (610 MiB before). The heavy pool is 7/8 of the memory budget, which is a quarter of the memory the server may use. The largest archive a heavy pool admits:

| Heavy pool | 192 MiB (budget 256) | 448 MiB (budget 512) | 640 MiB | 710 MiB | 896 MiB (budget 1,024) | 1,792 MiB (budget 2,048) |
|---|---:|---:|---:|---:|---:|---:|
| Largest archive at 6.0 × (until 0.15.0) | 30 MiB | 73 MiB | 105 MiB | 116 MiB | 147 MiB | 297 MiB |
| Largest archive at 7.0 × | 26 MiB | 62 MiB | 90 MiB | 100 MiB | 126 MiB | 254 MiB |

At the default archive bound of 100 MiB, a heavy pool of **710 MiB or more** admits the archive: a memory budget of 811 MiB or more, a host of **3,244 MiB (3.17 GiB) of usable memory or more** at the default budget. **A host with between 2,788 MiB (2.72 GiB) and 3,243 MiB of usable memory admitted a 100 MiB archive until 0.15.0 and does not now**: the start-up line says so (*the largest archive (100 MiB) needs 710 MiB of the heavy pool (…), so it is NOT admitted: archives above about N MiB are refused; raise PLANETER_PRIKK_MEMORY_BUDGET_MB or lower PLANETER_IMPORT_MAX_MB*), and an archive above N MiB is refused for the pool in the words that refusal has always used. **A host of 4 GiB and larger is unchanged.** The ceiling a hostile archive's import may reach (1.5 × the cost) is 1,065 MiB at the default bound (915 MiB before); the pool decides how many imports hold such a ceiling at once: a pool of 1,792 MiB admits two at the default bound (as before), a pool of 2,048 MiB admits two (three before), a pool of 896 MiB admits one (as before). **The read table and the accept's model did not move** (re-validated on 0.71.0: every row fits its ceiling; `docs/creation.md` has the tables).

### What an operator sees: locks

A failed archive export leaves five lock files in prikk's storage (kinds `container:ref-log`, `container:ref-pointer-index`, `container:received-index`, `container:trust-policy` and `container:object-store`), and nothing cleared them. **The server now clears them itself**: at once when its own export call failed (**nothing is cleared if a `prikk` or `bwrap` process that it did not start names or holds the repository**, for instance a command an operator is running by hand; it looks for up to two seconds, then leaves the locks and says so in its log), and at its next start for an export that was running when the server stopped. It clears only those five kinds, only inside the repository's own `.prikk`, and nothing at all if any other lock is listed; the start-up log says what it did for each repository. **What is left to do by hand is a repository whose locks an older planeter left** (the steps are in `docs/creation.md`). The time the locks are held grows with the repository; it is not a bound.

### What an operator sees: recovery

- **An incomplete end of an *object* container** (patches, blobs, blocks: a stop in the middle of a write) is **no longer a reason for the recovery to wait for a person.** prikk's own answer is that the record was never named by anything, readers step over it, and `verify` stays ok; the recovery reads prikk's two codes for it (`PRIKK-DOCTOR-OBJECT-CONTAINER-TRAILING-PARTIAL`, and `PRIKK-DOCTOR-OBJECT-INTERRUPTED-APPEND` once a later write has appended behind the bytes), each only as a warning that names no repair, and still requires its own fresh `verify` to pass before the flag is cleared. A repository that carries the remnant of an earlier stop is recovered by a later stop as any other is.
- **The ref log and the other indexes are unchanged:** the recovery runs `doctor --repair-tails` only when an administrator asked for the run and only when it is the one thing `doctor` names, and **a report that names another prikk command** (`ref complete`, `unlock`, `setup`) **is refused**, even beside `--repair-tails`: nothing runs, the flag stays, and a person decides with prikk's own documents. `docs/propose.md` has the new section, "An incomplete end of a container".
- **prikk 0.72.0's `unlock` line is read.** Where one process that is gone left more than one lock, 0.72.0 prints a line that points to `prikk unlock --pid`; the reader takes that line in exactly its shape (a count, a pid, the command with the same pid), drops it, and nothing ever runs `--pid`. Without it, a host with prikk 0.72.0 outside a sandbox failed the recovery's `unlock` step and the export clean-up.

### What a person sees

Nothing new, with **one case that differs**: with prikk 0.72.0, the download of a hosted repository whose stored content is damaged is `503 not_verified` (0.71.0 served an archive that the client's prikk could not land). No page, route, API field, token, cookie or setting changes, and no new message.

### Japanese

**No message is new or changed.** `planeter-i18n-sheet --status` prints 0 changed and 0 new before and after, and the 1,205 messages are as signed; no sign-off record is needed.

### If you build on the `planeter-*` crates

Every crate moves to 0.16.0. **Nothing is removed and no type changes**; the public items that changed are these (checked against the code: `git diff 0.15.0..HEAD -- 'crates/*/src/**/*.rs'`, every `pub` line):

- **`planeter-prikk`:** **behaviour:** `MIN_PRIKK_VERSION` is (0, 71, 0) (a program built on the crate refuses an older prikk). **New:** `maintenance::OBJECT_CONTAINER_TRAILING_PARTIAL_CODE`, `OBJECT_INTERRUPTED_APPEND_CODE` and `OBJECT_CONTAINER_REMNANT_CODES`; `Diagnostic::{is_object_container_remnant, is_note, names_other_prikk_command}`; `DoctorReport::object_container_remnants`. **Behaviour:** `parse_unlock_output` takes the one-holder line of 0.72.0; `DoctorReport::is_clean_for_recovery` and `repair_plan` read a remnant as a note and refuse a diagnostic that names another prikk command.
- **`planeter-transport`:** **new:** `EXPORT_LOCK_KINDS`, `ExportCleanup`, `clear_export_locks`, `export_witness_about_the_host` (all re-exported), `ExportService::with_process_table`, `RecoveryService::clear_dead_exporters_at_start`. **Behaviour:** `creation::cost_model::IMPORT_TENTHS` is 70 (was 60), and a failed archive export clears its locks.
- **`planeter-client`:** `PRIKK_FLOOR` is (0, 71, 0). **`planeter-core`:** `admission::MEASURED_ON` is (0, 71, 0).
- **`planeter`** (the binary): no public item; it clears the exports' locks at its start.
- **`planeter-auth`, `planeter-ci`, `planeter-registry`, `planeter-store`, `planeter-store-sqlite`, `planeter-web`, `planeter-i18n`:** no public item changed.

### What is not in this release

Stored handle keys, one handle namespace and the append-only log of an account's events (0.17.0); a second connection; PostgreSQL; MariaDB; several server instances; and prikk's format 11 and 12 (`sync unaccept`, `trust author retire`) and `prikk remote`.

## [0.15.0] — 2026-12-28 — the database knows its own version

0.15.0 is **groundwork for the storage plan, and it fixes one fault of the account step**; it is **not a feature release** and **nothing a person sees on a page or in the API changes**. The database file now knows its own version: a table, `schema_migrations`, holds the versions it has been brought to, and **migration 1, the baseline, is the schema of 0.14.0, made by one path** (the same whether the file is new, from 0.14.0, or from any of the seventeen releases to date). **Every program that opens the file, the server and every `planeter operator` command, brings it up to date or refuses it, and says so in one sentence** (four new messages, English and Japanese). A file that is newer than the program is **refused before any write**, and the sentence names the planeter that made it. **An open of a current file writes nothing**: the account step of 0.10.0 to 0.14.0 recomputed one flag per account at every start, in quadratic time (about 16 minutes at 100,000 accounts) and wrote to the write-ahead log each time; it now runs once, in linear time. **0.14.0 still opens a 0.15.0 database** (item 4 below). **A later release will change the file in a way that 0.14.0 and 0.15.0 cannot undo** (planned as 0.17.0; 0.16.0 changes no database).

### Before you upgrade

1. **The prikk floor is unchanged: 0.70.0 or later** (`prikk --version`). **0.15.0 was tried with prikk 0.70.0 only.**
2. **The first start migrates the file once.** It says one sentence on standard error, `The database was brought up to date, to schema version 1, in {seconds} s.`, and the same holds for **each `planeter operator` command that is the first to open the file** (`key add`, `account …`, `token …`: the sentence comes before the command's own output). **A large file starts a little longer once**; **a second program that opens the file at that moment waits for the first, or is told to try again in a moment** (`Another program is bringing this database up to date. Try again in a moment. Nothing was changed.`). If the disk has too little room for the migration, the start (or the command) is refused before anything is changed, in one sentence that says how much room and where.
3. **A newer file is refused.** A planeter older than the file's version refuses it, **before any write**, and names the planeter that made it: `This database was made by planeter {program} (schema version {found}); this planeter knows schema version {known}. Use planeter {program} or a later one, or restore a backup taken before this database was used with it. Nothing was changed.` (the server exits with status 1, an operator command with 5).
4. **The way back to 0.14.0 works on the file 0.15.0 has used.** The look ran the released 0.14.0, **with prikk 0.70.0**, on a copy of a database that 0.15.0 had migrated: `PRAGMA integrity_check` says `ok`; the 83 objects of `sqlite_master` are identical before and after (0.14.0 ignores the new table and leaves its row as it was); a person signs in; `planeter operator account set-password`, `account create` and `account list --check` work; the repositories are read, among them one delivered to by the 0.15.0 client; and 0.15.0 opens the file again afterwards with nothing to migrate and writes nothing. What 0.14.0 does on its own start is what it always did (the account step runs, and writes to the log).
5. **The release that first changes the file for real (planned as 0.17.0; 0.16.0 changes no database) cannot be undone by opening the file with an older program.**

### After you upgrade

Nothing to do. **To read the schema version of a file:** `sqlite3 <file> "SELECT version, name, applied_by FROM schema_migrations ORDER BY version"` (`applied_by` is the planeter version that applied the migration; a file from before 0.15.0 has no such table, which is version 0, until the first open).

### What an operator sees

- **Four sentences are new**, on standard error, in English: the one above for a migration, the one for a newer file, one for a disk with too little room (`Bringing the database up to date needs {needed} of free room in {place}; {found} is free. Free some room and try again. Nothing was changed.`) and one for a second program at the same moment. `docs/accounts.md` lists them with the case for each.
- **A start, an operator account or token command, on a database that is already current, writes nothing to it.** In 0.14.0 a server start wrote 16,512 bytes to the write-ahead log and `account list --check` 4,152 bytes, every time; 0.15.0 writes 0 (shown on a copy of every one of the seventeen releases' databases and on two hand-made files: the second and third opens).
- **A server with many accounts starts in seconds where 0.10.0 to 0.14.0 took time that grew with the square of the number of accounts.** Measured on one file of 100,000 accounts that already hold their keys, one run each, on the same machine and cap (one core): **0.14.0's first start listened after 974.8 s and wrote 5,883,392 bytes to the log; 0.15.0's first start (the migration) listened after 0.1 s and wrote 20,632 bytes, and its second start after 0.1 s and wrote 0.** The time for a file of 100,000 accounts that have **no** key yet was not measured; the room it needs was (17,465,344 bytes asked for 10,343,480 written).

### What a person sees

Nothing. No page, route, API field, token, cookie, or setting changes (the equality look replayed 431 requests against 0.14.0 and 0.15.0 byte for byte: none differs; the only difference in the databases is the new table `schema_migrations` with one row, `applied_by 0.15.0`). The version string of the server and of the OpenAPI document is the one thing that differs, and it is the version.

### If you build on the `planeter-*` crates

Every crate moves to 0.15.0. In 0.x a breaking change is a minor bump; **these are the breaking ones**: **`planeter_store_sqlite::Step` and `OpenError::Step` are removed**, **`OpenError` has five new variants** and is not `#[non_exhaustive]`, and **`planeter_web::catalog::Key` has four new variants** and is not `#[non_exhaustive]` (a `match` on either without a wildcard stops compiling). Everything else is added or a behaviour that changed.

- **`planeter-store-sqlite`:** **breaking:** the enum `Step` (and `Step::phrase`) is gone, and so is the variant `OpenError::Step`; `OpenError` gains `TooNew { found, known, applied_by }`, `NoRoom { needed, free, place }`, `Busy`, `Damaged` and `MigrationFailed { version, name, detail }`. New: `Migrated { to, seconds }` (re-exported) and `Stores::migrated: Option<Migrated>` (a new public field on `Stores`, which has private fields and cannot be built by a literal outside the crate). **Behaviour:** `SqliteDb::open` and `open_in_memory` now bring the file up to date, and a typed refusal is returned for a newer or damaged record; **every opener makes the whole schema**, `Part` only chooses which stores are built (asking for a store that was not built fails at once); the stores' own constructors (`new`, `new_observing`, …) no longer apply any schema (signatures kept). Only with the `test-support` feature: `SqliteDb::open_probing`, `SqliteDb::migrated` and `set_migration_failpoint`. The runner and its types (`Footprint`, `Need`, `Migration`, `Settings`, `Record`, …) are in private modules.
- **`planeter-web`:** **breaking:** `catalog::Key` has four new variants (`ProviderLineSchemaMigrated`, `ProviderLineSchemaTooNew`, `ProviderLineSchemaNoRoom`, `ProviderLineSchemaBusy`). The OpenAPI document differs only in `info.version`.
- **`planeter`** (the binary): `provider_env::schema_migrated_line` and `schema_refusal` are new; the crate is not a library API.
- **`planeter-auth`, `planeter-ci`, `planeter-registry`, `planeter-store`, `planeter-core`, `planeter-prikk`, `planeter-transport`, `planeter-client`, `planeter-i18n`:** no public item changed.

### Japanese

**Four messages are new** (the four above). They were read in full by the project's architect (an AI assistant, not a native speaker of Japanese) on the owner's delegation on 2026-12-28, one of them reworded (the sentence for a file made by a newer planeter now says before what the backup must have been taken), and none is flagged; English is complete. `planeter-i18n-sheet --status` prints 0 changed and 0 new, and the 1,205 messages are as signed.

### What is not in this release

Stored handle keys, one handle namespace and the append-only account events log (0.17.0); a second connection; PostgreSQL; MariaDB; several server instances; and prikk 0.71.0 and later (the prikk floor does not move here).

## [0.14.0] — 2026-12-26 — the prikk floor is 0.70.0

0.14.0 is **a compatibility release, kept small on purpose**, and it is **not a feature release**. **The prikk it needs moves from 0.63.0 to 0.70.0**: the server and `planeter-client` refuse to start with an older one and say which version they need; the container image carries it. The reason is prikk's: **0.61.0 to 0.69.0 can store a maintainer signature forged under a retired key's id, from an altered archive or bundle** (prikk's advisory GHSA-mpvf-89j5-w9rv; 0.70.0 refuses it before anything is written), and planeter takes archives from people: a repository's creation, a delivery, a person's `clone`. Around the move: **a tag in an archive is shown as a tag**; **the Verification page shows what prikk set aside**; **`planeter-client fetch` no longer says the server skipped updates when only a tag is new**; and **the read-cost table is measured again on 0.70.0**. **The database has no schema change** (that is the next release), and there is no second connection and no PostgreSQL.

### Before you upgrade

1. **Install prikk 0.70.0 or later first** (`prikk --version`), for the server and for everyone who uses `planeter-client`. The floor was 0.63.0. A server with an older prikk stops at the start with `planeter: refusing to start: unsupported prikk version 0.69.0; planeter requires >= 0.70.0` (the version it found, in its place), and `planeter-client` says `Your prikk is 0.69.0, and this program needs 0.70.0 or later. Update prikk.` The container image carries 0.70.0. **0.14.0 was tried with prikk 0.70.0 only.** Take the usual backup of the data directory.
2. **The database is unchanged: nothing to migrate**, and **0.13.0 opens a database 0.14.0 has used** (item 4).
3. **Do not move a hosted repository to format 11** (`prikk format upgrade --to 11` on the server's disk). planeter hosts formats 8, 9 and 10 and never runs `format upgrade` itself; a repository at 11 is still read and still takes proposals, and every delivery to it is refused (`unknown_format`); the way back from 11 is not documented.
4. **The way back to 0.13.0** (0.13.0's own floor is 0.63.0, a minimum, so it also starts with prikk 0.70.0). The way-back look ran **0.13.0 with prikk 0.63.0 and with prikk 0.70.0** on the data and the repositories 0.14.0 had used. **What works, under both:** the start prints the same lines as on its own data, with no work; every repository is read (pages and API) and verifies, among them one 0.14.0 delivered to, one it made, and one that holds a tag (the refs page lists the tag); `prikk verify` of their directories exits 0; a delivery by the 0.14.0 client is accepted and the repository verifies afterwards; a repository made from an archive by 0.13.0 under prikk 0.70.0 reads and takes a delivery (archives without a tag only: that is all the look made). **What does not work under prikk 0.63.0:** a repository whose history prikk set aside (history signed by a key that was removed, reached only through a branch a trusted key closed) is shown by 0.13.0 as *Verification failed*, because prikk before 0.66.0 reports that history as a trust issue (`prikk verify` exits 1); **under prikk 0.70.0 the same repository is *Verified*.** So to go back, **keep prikk 0.70.0** (it is above 0.13.0's floor); 0.13.0 has no list of the set-aside history (that page is new here). **The database file is unchanged by 0.14.0: `PRAGMA integrity_check` says `ok`, and `user_version` and the 82 objects of `sqlite_master` are the same in the four copies of the look; a person signs in in each.**

### After you upgrade

Nothing to do. **A repository planeter made keeps its format** (10). **A repository made after the upgrade holds one more file, empty: `.prikk/import/journal`** (prikk 0.70.0's `init` makes it); an older hosted repository holds it too after its next delivery, because a delivery's stage is made by the new prikk and becomes the repository (a repository made from an archive by 0.13.0 already had it: prikk's `archive import` wrote it from 0.63.0 on). Nothing reads the file; `prikk verify` exits 0 with and without it.

### What a person sees

- **A tag in an archive is a tag.** The stage page of a creation says "Branches and tags in the archive" and, for a `tags/…` ref, "becomes a tag of the new repository if you trust the key that signed it"; the created page says "a tag of the repository" (English and Japanese). An archive with no tag reads exactly as before. The API's fields keep their meaning: `publishable` and `published` mean *lands under its own name* (a branch, or a tag), and `ref_name` carries the kind in its prefix (`heads/…`, `tags/…`); only the descriptions in the OpenAPI document say so. prikk 0.66.0 to 0.68.0 would have refused such an archive; 0.69.0 and later take it.
- **The Verification page lists history that prikk set aside**, under its own heading ("History of a removed key, reached only through closed branches"): history signed by a key that was removed and reached only through branches a trusted key closed. prikk's verdict does not change (the badge and `ok` stay as prikk says), the items are prikk's own words, in English, and **the page is as before when there is none**. The API's `verify` gains three fields that are absent when there is nothing: `closed_branch_set_aside`, `closed_branch_set_aside_total` and `closed_branch_set_aside_branches`.
- **`planeter-client fetch` no longer says the server "did not say how many updates a branch has had"** when only a tag is new: a tag has no update number by nature, and the client still compares it by its block.
- **Nothing else changes in what a person does.** A creation, a delivery and a `clone` still hand the archive to prikk, which is now 0.70.0: it refuses an archive that carries the forged signature of the advisory, before anything is written. **That refusal is prikk's, and we could not build such an archive from public commands** (an archive altered by hand fails its checksum and is refused by 0.69.0 and 0.70.0 alike, "archive is not internally consistent"; the project did not make a forgery with the checksum made again): the sentence rests on prikk's advisory, and everything else was shown.

### What an archive carries

**An archive carries every stored object, including the content of a commit that was taken back (`prikk uncommit`) and of history that was dropped (`prikk received remove`)** (a bundle of one branch carries neither). A repository created here from such an archive holds that content, **and so does the archive this server gives for it**, and the pages and the stage do not say so, **until the prikk floor is 0.71.0 or later**. Measured on prikk 0.70.0; the sentence is in `docs/creation.md` and `docs/deliveries.md`.

### A dependency

`ammonia` 4.2.5 → 4.2.7: a published fault (RUSTSEC-2026-0716) in MathML `<set href>`, in a configuration this server does not use; the one test that holds the claim is in `crates/planeter-web/src/sanitize.rs`.

### Japanese

**Seven messages are new** (two for the history prikk set aside, five for a tag on the creation pages); **they were read and signed off on 2026-12-20** (the architect of the project, an AI assistant and not a native speaker of Japanese, on the owner's delegation); the 1,194 others stand as signed on 2026-12-08. `planeter-i18n-sheet --status` on the candidate: **0 changed, 0 new, 1201 unchanged**. English is complete.

### If you build on the `planeter-*` crates

Every crate moves to 0.14.0. In 0.x a breaking change is a minor bump; **these are the breaking ones**: a **new public field on a struct you may build** (`planeter_prikk::findings::ArchiveFindings`, `planeter_prikk::model::VerifyReport`, `planeter_transport::Confirmed`, `planeter_core::read::VerifyView`) and **seven new variants of `planeter_web::catalog::Key`**, which is not `#[non_exhaustive]` (a `match` on it without a wildcard stops compiling). Everything else is added or a value that changed.

- **`planeter-prikk`:** `MIN_PRIKK_VERSION` is `(0, 70, 0)` (was `(0, 63, 0)`). **Breaking:** `VerifyReport` has a new field `closed_branch_set_aside: Vec<serde_json::Value>` (`#[serde(default)]`: a report without it reads as empty), and `ArchiveFindings` a new field `tags_total: u64` (`#[serde(default)]`: a stage kept before it existed reads 0). New: `findings::is_tag_ref(&str) -> bool`; `model::SetAsideNote { key_id, ref_name, message }`; `VerifyReport::closed_branch_set_aside_notes()` and `closed_branch_set_aside_branches()`.
- **`planeter-core`:** `admission::MEASURED_ON` is `(0, 70, 0)` (was `(0, 63, 0)`; the cost figures are unchanged). **Breaking:** `read::VerifyView` has three new fields, `closed_branch_set_aside: Vec<SetAsideView>`, `closed_branch_set_aside_total: u64` and `closed_branch_set_aside_branches: u64` (each is left out of the JSON when empty or 0). New: `read::SetAsideView { key_id, ref_name, message }`.
- **`planeter-transport`:** **breaking:** `Confirmed` has a new field `tags_total: u64` (how many of all the landings are tags; internal to the pages, it is not in the API's documents). New: `is_tag_ref`, re-exported from `planeter_prikk::findings`.
- **`planeter-client`:** `PRIKK_FLOOR` is `(0, 70, 0)`; `commands::judge_freshness` no longer sets `Freshness::without_number` for a ref whose kind is `tag` (the signature is the same).
- **`planeter-web`:** **breaking:** `catalog::Key` has seven new variants (`VerifySetAsideHeading`, `VerifySetAsideNote`, `StageRefsHeadingWithTags`, `StageTagPublished`, `StageTagKept`, `StageRefMoreMixed`, `CreatedTagPublished`). The OpenAPI document (`openapi::document`) differs from 0.13.0's in nine places, all above: a `SetAside` schema, three properties of `VerifyView`, and new or reworded descriptions of `StageRef` and `StageLanding`.
- **`planeter-i18n`:** the Japanese sign-off record (`languages::ja`) is the eleventh reading (2026-12-20); data, no signature change.
- **`planeter-auth`, `planeter-ci`, `planeter-registry`, `planeter-store`, `planeter-store-sqlite`, `planeter`:** no public item changed.

### What is not in this release

The schema version and migrations (the next release), a second connection, PostgreSQL, MariaDB, several server instances, and the format-11 repository. prikk's 0.71.0 and later are not tried here.

## [0.13.0] — 2026-12-16 — the storage is behind one interface

0.13.0 is **groundwork, not a feature release**: **nothing a person sees changes.** In a sequence of requests every answer is as 0.12.2 gave it (the same requests were replayed against both builds: 431 replies, byte for byte), **the database file is untouched** (0.12.2 opens a database 0.13.0 has used), and **no setting, page or message is new**. What changes is how the server stores: all persistence is now one interface of whole operations, in a new crate, `planeter-store-sqlite`, with a conformance suite that races callers on one handle and on two handles on one file. A few answers differ **only when two requests meet** (below). It is the groundwork for another database (RFC 016); **no other database exists yet.** **Upgrade at your convenience.** It also closes a few races that only two simultaneous requests could meet (listed below). Every `planeter-*` crate that is a library has breaking changes (the last section). No message is new or changed, so the Japanese reading of 2026-12-08 stands for all 1,194 ([`docs/messages-and-languages.md`](docs/messages-and-languages.md)).

### Before you upgrade

**Nothing you must do** (the usual backup of the data directory). **The way back is simple: 0.12.2 opens the database 0.13.0 has used** (shown on real data: its integrity check is `ok`, its tables and its `user_version` are the same).

### After you upgrade

Nothing.

### What can be different, and only when two requests meet

- **Two creations of one name, or two at the owner's last place:** one is made and the other is told, as before; none is a server error.
- **A push racing the close of its proposal:** the push is refused with `proposal_not_open` and nothing is flagged. **A re-send of the same artifact is then answered `no_new_content`, and the pusher builds the artifact again.**
- **Two pushes to one proposal at once:** both are recorded, numbered in order; **the repository is no longer flagged for recovery.**
- **A decision racing the close of its proposal:** the decision is refused.
- **Two moderators hiding one comment at once:** one entry in the log.
- **A token made from a sign-in that has just ended** (a sign-out in another tab, a password change, a disable): refused, with the answer a sign-in that is not recent already got; no token and no event are made.
- **A person's grant revoked while their request waits for the repository's lease** (a proposal, an export, a delivery's confirmation, the administrator's recovery): the grant is read again once the lease is held, and the person is refused as at the door.
- **A creation whose first key events cannot be written now fails whole** instead of finishing without them (the old repositories' key records are filled at the first start, as before).

### The one answer that changes in a sequence of requests

A comment-page cursor (`?after=`) whose time is above `9223372036854775807` is now a malformed cursor; it was read as "from the first comment". The server never hands out such a cursor.

### In the operator's log

Two lines, for a repository id or an `owner/name` that is already taken, no longer print the id or the name. The answers a person gets are unchanged.

### For the person who runs the server

Nothing.

### If you build on the `planeter-*` crates

Every library crate has breaking changes; they are the move of the storage and of the account operations behind traits of whole operations. In 0.x a breaking change is a minor bump. The integration tests of `planeter-store-sqlite` compile only with `--features test-support`: they are the repository's, as `docs/RELEASING.md` says, and a published crate's tests are not meant to be run from the registry.

- **`planeter-store`** (breaking). The stores are traits of **whole operations**: `ChangeStore::{leave_open, abandon_intent, record_revision}` (`record_revision(intent, target, &NewRevision, now)` answers a `RecordOutcome`), `ReviewStore::{hide_comment, unhide_comment, record_decision}` (answer `ModerationOutcome`, `DecisionOutcome`), `StageStore::{put, claim}` (answer `Put`, `Claim`), `DeliveryStore::{start, advance}` (answer `Start`, `Advance`), `RepositoryStore::{reserve, mark_ready}` (`reserve` answers a `Reservation`; `mark_ready` takes the first key events), `StageStore::remove_if_expired`, `RevisionStore::bump` (answers the value this call produced). `StoreError` has four variants and `Conflict(Rule)` (it was `Conflict(String)` and `Duplicate(String)`). **Removed:** the in-memory stores (`InMemoryRepositoryStore`, `InMemoryMembershipStore`, `InMemoryRevisions`, `InMemoryLeaseRecords`, `InMemoryRecoveries`, `InMemoryKeyEventStore`, `InMemoryStageStore`, `InMemoryDeliveryStore`, `InMemoryChangeStore`, `InMemoryReviewStore`) and the module `planeter_store::memory`; the SQLite stores, their schema constants and `SqliteDb` (they are `planeter-store-sqlite`'s now) and the module `planeter_store::sqlite`; `StoreError::Duplicate`, `ClaimError`, `ChangeStore::{leave_open_observed, complete_intent_with_revision}`, `RepositoryStore::{rename, set_prikk_format_version, set_proposals, list_by_owner}`, the helpers `write_strings`, `write_pairs`, `parse_strings`, `parse_pairs` (inside the engine now, not public), `MembershipStore::grant_user` (renamed `grant_at_least`), `KeyEventStore::record_all_if_none` (renamed `record_if_none`). **Added:** `Rule`, `NewRevision` (and `RevisionRecord::as_new`), `LeaveOutcome`, `RevisionTarget`, `RecordOutcome`, `ModerationOutcome`, `DecisionOutcome`, `Reservation`, `Put`, `Claim`, `Start`, `Advance`, the validation helpers (`check_comment`, `check_decision`, `check_hide`, `validate_leave`, `KeyEvent::checked`, `recovery::bounded`); `RepositoryStore::create` is now a provided method; the documented orders of the listings; and the **`conformance` feature** (`planeter_store::conformance`, tests only: the suite that races callers; it names no engine).
- **`planeter-store-sqlite`** (**new, the twelfth published crate**): the SQLite engine, which implements the traits. `Stores::open` and its fields are the one way to make the stores; `Part`, `Transport`, `Step`, `OpenError`, `AccountsMigration` and `RewriteEvent` describe an open and the first start's rewrite; the `Sqlite…` store types and `SqliteDb` moved here from `planeter-store` and `planeter-auth`. Under the `test-support` feature (tests only; the engine's own dev-dependency enables it): `Stores::{connection, credential_setup, membership_setup, account_setup, session_setup, account_event_setup}`, `SqliteDb::lock`, `set_call_hook`; `SqliteDb::{apply_schema, ensure_column, path}` are no longer public, the fixture writers (`upsert`, `disable`, `enable`, `link_oidc`, `record`, `all`, `create_unchecked`, `revoke_repo_role`), the names `AccountSetup`, `SessionSetup`, `EventSetup`.
- **`planeter-core`:** `HostingService::begin_creation_within`, `Creation::finish_with_keys` (and `finish` no longer takes `mut self`), `HostingError::OwnerAtLimit { owned }`.
- **`planeter-auth`** (breaking). New: the trait **`AccountOps`** (every account write and read as one operation, which a storage engine implements) with `AccountRefusal` (closed, with `SessionEnded`), `PasswordWritten`, `OthersEnded`, `RevokedToken`; **the operations that write an event answer the event they wrote** (`create_account` answers the `Vec<AccountEvent>` it wrote; `link_oidc`, `disable` and `enable` answer `Option<AccountEvent>` (none when nothing changed); `unlink_oidc` and `set_password` answer the `AccountEvent`; `revoke_token_of` answers a `RevokedToken`; `Granted`, `Revoked` and `MadeToken` carry their event); `AccountService::new(ops, hasher, reserved)` takes the operations (`Arc<dyn AccountOps>`, not a `SqliteDb`) and answers the service itself (it answered a `Result`); **`TokenSpec` has a new field, `from_session: Option<SessionCheck>`** (a token made from a sign-in is made only while that sign-in is still there, checked where the token is made; the operator's command says `None`), `SessionCheck`, `AccountError::SessionEnded`; `touch_bound` (the one rule of when a use is written, which `touch_due` now follows); `issuer_host`, `random_token_id`, `sanitize_detail`; the `conformance` feature (the account half of the suite, tests only). **Removed:** the module `planeter_auth::sqlite` and the SQLite stores it held (`SqliteAccountStore`, `SqliteCredentialStore`, `SqliteSessionStore`, `SqliteAccountEventStore`, `AccountsMigration`, `RewriteEvent`: they moved to `planeter-store-sqlite`); the in-memory stores (`InMemoryAccountStore`, `InMemorySessionStore`, `InMemoryCredentialStore`, `InMemoryAccountEventStore`); `SessionStore::{create, delete_by_handle, delete_others}` (`create_for` is the one way to make a session; ending sign-ins is `AccountOps`'s), `CredentialStore::revoke_token`, `AccountStore::{upsert, disable, enable, link_oidc}`, `AccountEventStore::{record, all}` (no code outside tests called them). `AccountStore::set_password_hash` answers `true` only when exactly one row changed.
- **`planeter-transport`** (breaking). **`ProposeError`, `FetchError`, `DeliveryError` and `RecoveryError` are now `#[non_exhaustive]`**: add a wildcard arm (answer it as an internal failure) where you match one. New: `Recheck` and `Denied` (the `refusal` module); `ProposeService::accept`, `ExportService::artifact`, `DeliveryService::confirm` and `RecoveryService::recover` take a last argument, `recheck: Recheck<'_>`, which they call once the repository's lease is held, and each error has a new variant `Rechecked(Denied)`; `Handoff` and `DeliveryService::with_handoff`; `creation_events` replaces `record_creation` (and the counter `key_events_creation_failed` is gone); `Plan`'s `next_seq` field is gone (the store numbers a revision).
- **`planeter-web`:** the module `door` (`spawn`, `in_door`, `in_flight`, `begin_shutdown`, `drained`, `handoff`: every store call of the server is made through it); `deliveries::delivery_json(view, t, titles)` (the caller reads the titles through the door; it was `delivery_json(svc, view, t)`).
- **`planeter`:** `provider_env::rewrite_line` takes `planeter_store_sqlite::RewriteEvent`; `config::lease_manager` takes the lease records as an `Arc<dyn LeaseRecordStore>`.

### What is not in this release

PostgreSQL, MariaDB, several server instances, versioned migrations (the next release changes the database file) and a second connection. The storage is one SQLite file behind one connection, as before; `README.md` says so in its *Storage* paragraph.

## [0.12.2] — 2026-12-12 — nothing is removed or granted on a stale answer

0.12.2 is **a patch release**: **this fixes a fault that can destroy the kept or only copy of a repository after a delivery, and one that lets a sign-in survive a password change or a disable; upgrade.** No feature, no change of the database's tables or of the settings; no new field, code or message of `/api`, though a delivery stopped in the middle of its exchange now says that it needs recovery; and the prikk floor stays **0.63.0**. No message is new or changed, so the Japanese reading of 2026-12-08 stands for all 1,194 ([`docs/messages-and-languages.md`](docs/messages-and-languages.md)).

### Before you upgrade

**Nothing you must do.**

### After you upgrade

- **If you changed a password because someone else may have known it, end the other sign-ins once more**: the person on their sign-ins page (`/account/sessions`), or the operator by setting the password again (`planeter operator account set-password`). A sign-in made in the gap before the upgrade is still live, and the upgrade does not end it.

### Fixed

- **A second confirmation of a delivery could delete the previous generation of the repository** (since 0.8.0). After a first confirmation that exchanged the repositories and then stopped or failed, `previous` (the repository as it was) is kept for an administrator; a second confirmation of the same delivery **sent while the first was still running** (a double submit) removed it. One sent afterwards is refused. Two rarer ways are closed with it: if the stage could not take the repository's place **and** the repository could not be put back, the only copy of the repository was removed; and a database error while the server started was read as "the repository is gone", which after a kill in the middle of an exchange removed both the repository and the stage. **Now only a completed delivery removes a previous generation**, a delivery's files are removed only by whoever changed its state, and an error is not read as an absence ([`docs/deliveries.md`](docs/deliveries.md), "Recovery").
- **A sign-in in progress survived a password change or a disable.** The password was verified and the session made in two steps, so a password set or a disable in between did not stop it; someone who knew the old password and signed in over and over was nearly always in that gap. After a disable, such a session came back with `account enable`. Now the session is made only for an account that is still as it was verified, in one transaction, and `enable` leaves no sign-in at all.
- **A change of one's own password could write over the operator's reset** made at the same moment. It now changes the password only while the one you typed as current is still the account's; otherwise the page says the current password is not right.
- **A sign-in while the database cannot be read is now the server-error page**, not "the username or password was not correct", and is not counted against the sign-in throttle.
- **A `COMMIT` that failed (a full disk, for one) could leave the database connection inside a transaction**, and the server has one connection for everything it stores: changes to accounts then failed until a restart, and other changes could be accepted and then lost at that restart. It is rolled back. If account changes ever began to fail until a restart, check that what was changed after that is still there.

### If you build on the `planeter-*` crates

`planeter-auth` changed public items in breaking ways:

- `SessionStore` has a new required method, `create_for(&SignInProof, now, expires_at)`; `create` remains, for tests.
- `AccountStore::set_password_hash` takes the old hash and the new one, and returns whether it replaced it.
- `AccountService::set_password_keeping` is gone; `change_password(&PasswordProof, new, now, keep)` replaces it, and `set_password` is unchanged.
- New: `Authenticator::sign_in_password`, `sign_in_provider` and `verify_password`; the types `PasswordProof`, `ProviderProof` and `SignInProof`.

### What is not done

- **A proposal's records can still race** (IS-118): a revision can be recorded on a proposal that has just been closed or landed, two pushes to one proposal at once can flag the repository, and a review decision can land on a closed proposal.
- **Limits can be exceeded by one for each request made at the same moment** (IS-119: the creation quota, the proposal quotas, the review rate limits).
- **Three smaller things at the database's edge remain** (IS-120 b to d): a server and an operator command opening an old database file at the same moment can make one of them fail (run it again); on a database from 0.9.0 or earlier, "nothing was changed" after too little free room is exact for the account tables only; and a rewrite of the database file that failed under 0.12.0 is not tried again, so old sign-in values, which no longer sign anyone in, can remain in the file's free pages.

## [0.12.1] — 2026-12-08 — a link from another site arrives signed in; the first start checks the disk; small corrections

0.12.1 is **a patch release**: no feature, no change of the database's tables, of the settings or of what `/api` answers, and the prikk floor stays **0.63.0**. The 18 Japanese messages that are new or changed were read on 2026-12-08 by the project's architect (an AI assistant, not a native speaker), on the owner's delegation; four were corrected ([`docs/messages-and-languages.md`](docs/messages-and-languages.md)).

### Before you upgrade

**Nothing you must do.** One thing to know if you upgrade from **0.11.0 or earlier** (from 0.12.0 there is nothing):

- **The first start now looks at the disk before it changes anything.** 0.12.0 rewrote the whole database file at its first start without checking, and advised "plan for at least the size of the database in free disk, and allow twice". The check is now made, and it is a little stricter than that advice: the disk where the database is kept needs **twice (the database file and its write-ahead log, the `-wal` file beside it), and a sixteenth more** (measured on the real server: a 200 MiB file took 404 MiB of room while it was rewritten); and if the directory SQLite keeps its temporary files in (`SQLITE_TMPDIR`, `TMPDIR`, else `/var/tmp`) is on another filesystem, that one needs the size of the file. **If there is not enough, the server says so in one sentence, with the numbers, exits with status 1, and has changed nothing**. Free the room and start again. Back up first, with the server stopped, as 0.12.0 said.

### Fixed

- **A link to planeter from another site arrives signed in, in a browser that says where a navigation came from** (IS-97, IS-99; RFC 014 Amendment 4; [`docs/accounts.md`](docs/accounts.md)). Until now the browser withheld planeter's sign-in cookie from a navigation another site started (a chat, a mail, a page), so a link to your own private repository answered "not found". Now planeter answers such a navigation with a small page, "One moment", that sends the browser on to the same address by itself and has a link, "Continue to the page", for anyone who needs it; the second arrival carries the cookie. **Measured in Chromium only.**
- **The first start's rewrite of the database is no longer forgotten, and it says what it is doing** (IS-111; [`docs/accounts.md`](docs/accounts.md)). In 0.12.0 the old table of sign-ins was dropped and the file rewritten in two separate steps: a rewrite that failed, or a server killed in the middle of it, left the old cookie values in the file's free pages with the table already gone, and the next start did nothing. Now the drop writes a marker in the same step, the marker is removed only after the rewrite and the emptying of the write-ahead log have both succeeded, and **every start that finds the marker finishes the job** (only the server's own start does; an operator command leaves the marker for it). The server prints one line when the rewrite begins (the size) and one when it ends (the seconds, the sizes before and after).
- **The account pages' details** (IS-110): the header's name, handle and "Your account" are three things you can tell apart (and the link is a link); the scope buttons sit on their labels' line; the log's time column does not wrap; **a last-used time says the hour it was in** ("in the hour from {time}" / 「{time} からの 1 時間以内」), because it is rounded down to the hour and read as earlier than its start; and at **320 px wide and at 200 % zoom no account page scrolls sideways**, in English and in Japanese.
- **`planeter-client` says what a refused proposal ran into, in words, and what to do** (IS-86): for each of the four limits the server has (open proposals, revisions in a proposal, what you have sent to a repository, what a repository's proposals take) the first sentence says what the limit counts, and, for the two limits in bytes, that this proposal would go over it, and the remedy follows from the limit (close one of your proposals; open a new one; ask the person who runs the server). A limit the client does not know gets a sentence that names no remedy it cannot know.
- **`serde_json` 1.0.151 is replaced by 1.0.157** (IS-113): 1.0.151, which 0.12.0 shipped, carries RUSTSEC-2026-0649 and RUSTSEC-2026-0650 (published 2026-12-07, after 0.12.0): a `RawValue` read out of a map skips JSON validation, and a crafted input can overflow the stack past the depth limit. **What they could reach, read from our source** ([`docs/dependency-policy.md`](docs/dependency-policy.md), the row of 2026-12-08): **no request to the server**, because the server reads every request body into a typed structure and never a `Value`, a map or a `RawValue`; the residue is a stack overflow caused by a hostile sign-in provider (its answers are read as a `Value`) or, in `planeter-client`, by a hostile server the user named.

### If you build on the `planeter-*` crates

- `planeter-auth`: **`SqliteAccountStore::new` no longer rewrites the database file**; `SqliteAccountStore::new_observing` does (it is the one the server uses), and `AuthError` has a new variant, `NoRoomToRewrite` (the enum is `#[non_exhaustive]`).
- `planeter-store`: `SqliteDb::path()` and a module `space` (the free room of a filesystem); on Unix the crate depends on `libc`, already in the tree. **The workspace has one `unsafe` call now, in `planeter-store/src/space.rs`, to ask the filesystem for its free room; a test holds it to one** (every other crate still forbids `unsafe`).

### What is not done, or not shown

- **A second link from another site, within ten seconds of the first, arrives signed out** (the small page is given once in ten seconds; the cost was accepted, RFC 014 Amendment 4): a private repository of yours then answers "not found", and a form you had open in another tab may be refused afterwards. Reload that page, or follow any link on planeter's own pages.
- **The hop was measured in Chromium only.** Firefox and Safari were not run, and **a browser that does not send the `Sec-Fetch-*` headers still arrives signed out**, as in 0.12.0.
- **At 320 px and at 200 % zoom the tokens table and the sessions table are cramped** (IS-112): words break inside a word and one column can show a character per line. Nothing scrolls sideways; the tables are not yet laid out as stacked rows.
- **sui-id 0.97.1 has not yet been run against planeter** (IS-109): the measured run (a first sign-in, a second factor, the consent page, in a real browser) is not done; nothing about the sign-in through sui-id changes in this release.
- **File and branch views and the content API still carry no verification statement** (IS-101), and **"Sign in again" still does not mean a new password with a sign-in provider** (IS-96): both are as 0.12.0 said.
- **prikk 0.64.0 and 0.65.0 are not adopted**; the floor is 0.63.0.

## [0.12.0] — 2026-12-07 — a person looks after their own access; prikk 0.63.0 is the floor; two long-standing faults are fixed

### Before you upgrade

1. **Install prikk 0.63.0 or later, for the server and for everyone who uses `planeter-client`.** The floor was 0.60.0. A server with an older prikk refuses to start (`unsupported prikk version X; planeter requires >= 0.63.0`), and `planeter-client` names the same floor. The container image carries 0.63.0. **planeter 0.11.0 was tried with prikk 0.60.0 only: do not upgrade prikk under it.** **0.12.0 was tried with prikk 0.63.0, and in CI with 0.64.0.** prikk 0.64.0 came out on 2026-12-06, after the candidate, and passes the version check (`>= 0.63.0`). The CI look (once, on GitHub's machines, with 0.64.0 in place of 0.63.0) passed every test that runs prikk, on Linux, macOS and Windows; only the two checks that hold the floor and the pinned checksums to one release failed, as they must when the pin moves. The container image and the upgrade from 0.11.0 were tried with 0.63.0 only.
2. **Back up first, with the server stopped: the database, the repositories and the artifact directory together.** To go back to 0.11.0, restore that backup: it is the only way back that can be relied on (see 3). Going back on the upgraded data was tried once, on a small data set and with the release binary of the candidate: 0.11.0 with prikk 0.60.0 started on a copy that 0.12.0 had touched, a person signed in with their password, and the two repositories that had stayed at format 8 were read and passed `verify`; a repository made by 0.12.0 (format 10) answered 503 ("The repository could not be read right now") and the start counted it as skipped. Nothing else was looked at on that copy (tokens, deliveries, proposals), so the backup stays the only way back that can be relied on. **Do not go back on data a 0.12.0 server has written. Restore the backup.**
3. **New repositories are made in prikk's format 10, which prikk 0.62.0 and earlier cannot open.** Repositories you already have keep their format (8, 9 and 10 are hosted, and a delivery keeps it). planeter never runs `prikk format upgrade`; if you run it yourself, on a stopped server, the repository moves to format 10 and cannot go back. Restore a repository's `.prikk` whole, taken at one instant. A part of it taken from another time is not always refused by prikk 0.63.0: prikk reports that, for a format-10 repository whose `FORMAT` reads 9 again over a `trust/` that disagrees with its anchor, 0.63.0's `verify` and `doctor` warn and exit 0 and only `format upgrade` refuses, while 0.64.0 exits 1 with `PRIKK-TRUST-CHAIN-BROKEN`. We have not measured this ourselves.
4. **Everybody who is signed in signs in once more.** The first start replaces the table of sign-ins (the database now holds only a hash of each, not the cookie's value) and **rewrites the database file once**, which takes time in proportion to its size. A rewrite of a database works on a copy, so **plan for at least the size of the database in free disk, and allow twice to be safe** (this is advice, not a measurement: the first start does not print that it rewrote, and the disk it took was not measured). The start says how many sign-ins ended.
5. **Stop the old server before you run any command of the new version.** The new version's first contact with the database, a `planeter operator` command included, removes the old table.
6. **If you run the container image, change the options you run it with.** The ones advised before did not work. [`docs/container.md`](docs/container.md) has the commands for Docker, Docker on an Ubuntu host and rootless Podman, with what each option loosens. No option adds a capability.
7. **The server now proves its sandbox before it listens, and refuses to start if it cannot work**, with one line naming the program and where to look. A server that started before and then failed on every repository no longer starts.
8. **If scripts of yours use these:** `planeter operator token create` refuses a name that an unexpired token of the account already has (exit 1); `account` can no longer be taken as a handle (an account that already has it is not renamed; `planeter operator account list --check` reports it); a successful provider sign-in answers `/login/oidc/callback` with `200` and a page, not `303`.
9. **If you build the image yourself with another `PRIKK_VERSION`**, put that version's checksums in `prikk.sha256`: the build now fails when the prikk it downloads differs from the value held there (`docs/dependency-policy.md`).
10. **If you build on the `planeter-*` crates,** `planeter-prikk`, `planeter-auth`, `planeter-core` and `planeter-transport` changed public items in breaking ways: `init` takes the repository format, the session and token stores have new methods, and `Action` and the delivery `Refusal` have new variants.

### Fixed

- **planeter did not work on Debian- or Ubuntu-based x86_64 systems, the published container image included, in every release from 0.1.0 to 0.11.0.** Its sandbox could not start `prikk` or `curl` (`bwrap: execvp …: No such file or directory`), so **no repository could be created or read, and no sign-in provider could be reached**. It failed closed: nothing ran unconfined and nothing stored was harmed. Arch-like systems and `arm64` did not show it.
- **With a sign-in provider on another site, the first sign-in in a browser could be refused, from 0.2.0 to 0.11.0** (400, "The sign-in could not be matched to the request that started it"), when the provider showed a page of its own (a password, a consent, a second factor). A second try usually worked. A provider on the same site was not affected.
- **`planeter-client` shows a server's text safely:** control characters in what a server, prikk or a file says are shown as `\u{1b}` and the like and can no longer drive your terminal.
- **`planeter-client` says what happened:** a refused proposal gives its reason in a sentence; advice to ask for a limit to be raised is gone where no setting raises it; counts of one read in the singular; a server that sends no update number is no longer called old.
- A repository flagged for recovery is no longer left to an administrator only because a process was just exiting.

### New

- **A person looks after their own access, in a browser, under "Your account":**
  - **Tokens** (`/account/tokens`): make, list and revoke your own. A token has a name, a scope (`read-only`, `write`, `full`) and ends after 1 to 365 days; it is shown once. Making one needs a sign-in of the last 15 minutes. Ten tries an hour.
  - **Password** (`/account/password`): change it with your current one. Your other sign-ins end; your tokens stay.
  - **Sign-ins** (`/account/sessions`): see yours and end the others. An account has at most 50; the next one ends the oldest.
  - **Log** (`/account/log`): the newest 50 events of your account.

  No token can open these pages, and there is no API for them.
- **The prikk in the container image is checked against a checksum held in planeter's source**, not only against the one published beside the download.

### What is not done, or not shown

- **"Sign in again" does not mean a password again with a sign-in provider.** A person still signed in at the provider is sent straight back. What it shows is a sign-in to planeter within 15 minutes.
- **A link to planeter from another site arrives signed out**, so your own private repository answers "not found". Reloading does not help; typing the address or following a link on planeter's own pages does. Such an arrival can also make a form already open in another tab be refused.
- **Some views say nothing about a repository that fails its check.** The repository, history and verification pages and the API's `verify` say it; file, folder and branch pages, the API's content, raw files, a branch's bundle and a revision's artifact are given without saying so ([`docs/keys.md`](docs/keys.md)).
- **A token reaches everything its person can reach**, narrowed by its scope. Tokens for chosen repositories are not built.
- **The sandbox needs broad container options** ([`docs/container.md`](docs/container.md) says which protections each removes).
- **Sign-in providers:** [`docs/accounts.md`](docs/accounts.md) says what was measured. With sui-id 0.96.0 in a browser, the first sign-in stops on the provider's own page (the provider's behaviour); planeter was not run with sui-id again after the cross-site fix. sui-id says its 0.97.1 changes the stop at its own pages; we have not run planeter against it.
- **The look of the new pages is rough in places.** The last-used time of a sign-in or a token is rounded down to the hour, so it can read as earlier than its start. A few details of how the new pages look (the header's name and link, the scope buttons, a wrapped time) are rough; they are for 0.12.1.
- **Japanese:** the 131 Japanese messages new or changed in this release (the server's 118 and `planeter-client`'s 13) were **read in full, against the glossary, by the project's architect (an AI assistant, Claude) on the owner's delegation, on 2026-12-06**: **5 were corrected** (the tokens page's first sentence, the two sentences of a new password typed twice and of a token needing a recent sign-in, one word in the refusal for a repository of a format this version does not read, and one word on the page that refuses a token: バージョン in the refusal and ブラウザー there, as the rest of the catalogs say them) and **126 were accepted as they stood**. **The reader is not a native speaker of Japanese and says so**: a reader of Japanese who finds a sentence unnatural should say so, and it is a one-line fix. **The eight earlier readings stand, and none of this release's Japanese is flagged**: the server logs no count of unread messages at start. `planeter-i18n-sheet --status`: `ja (日本語): signed off by the architect of the project (an AI assistant, Claude), reading on the owner's delegation on 2026-12-06; 0 message(s) newer than the sign-off (server 0 changed + 0 new, client 0 changed + 0 new); 1179 unchanged.` (the record is data: `crates/planeter-i18n/src/languages/ja.rs` and the `locales/ja.signed` baselines).

## [0.11.0] — 2026-12-02 — prikk 0.60.0 is the floor, and what 0.10.0 over-promised is made true

0.11.0 is **a compatibility release, kept small on purpose**. It does one thing and puts one thing right. **The thing it does:** the prikk floor moves to **0.60.0**, and the container image carries it. **The thing it puts right:** the notes of 0.10.0 said "prikk 0.58.0 or later", and **that was not true of prikk 0.60.0** (below, under *Fixed*): 0.60.0 reports history that a repository has received under a key it has not adopted in a way 0.10.0 did not read, and so, on 0.60.0, 0.10.0 told a person that a repository was *verified* when part of its history was not. Everything else in this release was merged after 0.10.0 and is small: the heat tooling for the maintainers' own machines, two test faults (IS-77, IS-78), and a sentence or two on two pages. **There is no new feature**; the pages where a person makes their own tokens and changes their password (step 2 of RFC 014) are not in this release.

### Upgrading from 0.10.0

- **Breaking, first: prikk 0.60.0 or later is required.** The floor was 0.58.0. **The container image carries prikk 0.60.0** (the release asset for its architecture, checked against the release's own `.sha256` while the image is built); **with an older prikk the server refuses to start and names the floor**, with the pin's own sentence, for example `planeter: refusing to start: unsupported prikk version 0.59.0; planeter requires >= 0.60.0` (the server's start-up lines are English). `planeter-client` has the same floor and says, in English, "Your prikk is 0.59.0, and this program needs 0.60.0 or later. Update prikk." and, in Japanese, "お使いの prikk は 0.59.0 ですが、このプログラムには 0.60.0 以降が必要です。prikk を更新してください。". `planeter --version` now says `prikk-floor 0.60.0`. Building from source still needs Rust 1.89.0.
- **The database does not change.** No table, column or index is added, removed or rewritten, and no repository is touched: a data directory written by 0.10.0 starts under 0.11.0 with every table and every row byte-identical (shown, once, below).
- **What a person sees differently: nothing, on a repository that holds no received history.** Where a repository holds history received under a key it has not adopted, the Verification page now lists it apart (below); the stage page of a repository creation says one sentence more; the API's documents are as they were unless there is something to say. No setting and no default moved. Nothing else has to change.
- **Japanese:** the 3 Japanese messages new in this release — the Verification page's heading and note for history received under a key the repository has not trusted, and the stage page's sentence beside `publication-trust` — were **read in full, against the glossary, by the project's architect (an AI assistant, Claude) on the owner's delegation, on 2026-12-02**: the heading was accepted as it stood, the note is the architect's own text applied exactly, and the stage page's sentence was **reworded so that it names no version of prikk** (it is true for every prikk the floor admits). **The reader is not a native speaker of Japanese and says so**: a reader of Japanese who finds a sentence unnatural should say so, and it is a one-line fix. **The seven earlier readings stand, and none of this release's Japanese is flagged**: the server logs no count of unread messages at start. `planeter-i18n-sheet --status`: `ja (日本語): signed off by the architect of the project (an AI assistant, Claude), reading on the owner's delegation on 2026-12-02; 0 message(s) newer than the sign-off (server 0 changed + 0 new, client 0 changed + 0 new); 1060 unchanged.` (the record is data: `crates/planeter-i18n/src/languages/ja.rs` and the `locales/ja.signed` baselines; the client's baseline is byte-identical).

### Fixed: on prikk 0.60.0, a repository with received history was called verified

0.60.0 reports history that a repository **received** under a key it has **not** adopted in its own array, `received_unadopted[]`, and lets the verification pass (exit 0); 0.58.0 and 0.59.0 failed the verification (`publication-trust`) for the same repository. **0.10.0 read only the failure, so on 0.60.0 it had two things wrong, and its notes ("prikk 0.58.0 or later") over-promised:**

- **A repository created from an archive with one of its keys left out was reported *verified*,** though the history signed by the key that was left out is not verified. It is reported **not verified** again, as it was on 0.58.0 and 0.59.0.
- **An archive that no key it carries can verify was not refused at the stage.** It is refused at the stage again, as on 0.58.0 and 0.59.0.

How it is put right, in the words of a person who uses it:

- **The Verification page** keeps what prikk says: the badge is prikk's verdict and stays *Verified* when prikk's verification passed. Below it, **only when there is something to say**, a section lists the received history apart, under the heading "History received under a key this repository has not trusted", with the sentence **"This history is kept apart from the repository's branches and is not verified. prikk reported N item(s); its own words follow, in English."** and prikk's own sentences as plain text (at most 20 are listed; the count in the sentence is prikk's own, exact). With nothing received, the page is the page it was, byte for byte (a test asserts it, and a saved page shows it).
- **The stage page of a creation** lists the same history apart, and says one sentence beside `publication-trust`: **"prikk reports this as received history, listed below, and not as a failed check."** The stage page still names `publication-trust` as what a creation would fail on, whatever the prikk's version, so what a person sees does not depend on it.
- **The delivery rule** (the server's check before a delivery from `planeter-client deliver` makes a maintainer's history the project's branch) counts the array too: a delivery of a repository that holds received history under an unadopted key is refused as before (`unadopted_key`; no new id), now whether or not the received-refs check catches it first.
- **`lock-conflict` is read by its id.** prikk 0.60.0 names a held repository lock with the id `lock-conflict` in its `refusal-v1` document; the server reads the id where prikk prints one, and keeps the words "lock conflict" on stderr as what it reads for the text-form `sync accept`, which prints no document on any prikk (measured). Nothing a person sees changes.
- **A damaged trust-policy container** (IS-78): prikk 0.60.0's `log` refuses a repository whose trust-policy container is damaged, where 0.58.0 and 0.59.0 still answered. The history page of such a repository is an honest "temporarily unavailable" (503), never "verified" and never a wrong page; the repository and verification pages are as they were.

### For people who run a server

- **Install prikk 0.60.0 or later before you start the new server** (the container image carries it). Which prikk it has been tried with: 0.60.0 (the floor, and the prikk of the image).
- **The maintainers' heat tooling** (a paragraph for the people who build and test planeter, not a server setting): `tools/run-capped.sh` now derives its default CPU cap as a sixteenth of the cores' worth, between 200 % and 800 %, refuses a cap below 200 % unless `--allow-low-cap` is given (the project's tests were measured to fail below it), and prints a heat report at the end. **That default is for the development machine, not the running service**: it limits what running the project's tests and gates takes from a developer's computer and says nothing about what a server uses when it serves. IS-77 (a test of the delivery confirmation that failed at a quarter of the cap) was the test's own premise, not the server: the server's prikk slots follow the parallelism the cgroup allows, and the test now says so.
- Nothing else for a server: no new setting, no changed default, no new route.

### For people who build on the crates

The published crates are `planeter-prikk`, `planeter-transport` and `planeter-core` where this is concerned. **These are breaking for code that constructs or matches the types below, and are accepted for a 0.x minor release:**

- **`planeter-prikk`:** `PrikkError::Command` has a **new field, `refusal: Option<String>`** (the `refusal` id of the `refusal-v1` document prikk printed on stdout, when it printed one); code that builds it, or matches it without `..`, must add it. New: `PrikkError::is_lock_conflict()`. `VerifyReport` has a **new field `received_unadopted: Vec<serde_json::Value>`** (`#[serde(default)]`), with `ReceivedUnadoptedNote`, `VerifyReport::{received_unadopted_notes, verified_for_creation, failure_ids_for_creation}` and `PUBLICATION_TRUST_CONDITION`. `ArchiveFindings` has **two new fields, `received_unadopted: Vec<String>` and `received_unadopted_total: u64`** (`#[serde(default)]`, so a stage kept by 0.10.0 reads as empty), and `RECEIVED_UNADOPTED_LISTED_MAX` (20). **`MIN_PRIKK_VERSION` is now 0.60.0**: code that drives these crates refuses a prikk below it.
- **`planeter-transport`:** `StagedFacts` has a **new field `received_unadopted: usize`** (the number of items `verify` reported); the struct derives `Default`, so `..Default::default()` keeps a literal working.
- **`planeter-core`:** `VerifyView` has **two new fields, `received_unadopted` and `received_unadopted_total`**, and there is a new `ReceivedUnadoptedView`.
- **`planeter-client`** (a binary crate's library): `PRIKK_FLOOR` is `(0, 60, 0)`.

### Measured, and what was not

- **The whole workspace's tests with the real prikk 0.60.0: 1,710 passed, 0 failed, 13 ignored, three times with prikk 0.60.0 and once without a prikk on the path (the same number each time)** (the candidate's release-tier run; the same tests run in CI on every push, **with prikk 0.60.0 now: the tests that used to skip for want of a prikk of that version run there**, the four tests that lost their version guards (`an_archive_that_no_carried_key_can_verify_says_so_and_names_prikks_sentences_apart`, `a_failed_verification_is_unverified_with_its_conditions_never_an_outage_and_never_verified`, `a_real_repository_with_received_history_lists_it_apart_in_both_languages_and_keeps_the_badge` and `with_nothing_received_the_page_and_the_document_are_what_they_were`) ran in CI and passed; its `build` job is 1,710 passed, 0 failed, 13 ignored).
- **The read-path cost table was re-validated on prikk 0.60.0** (it is re-measured at every floor change): 77 rows, every one fits its cost and none tripped its ceiling; the highest share of a ceiling is the same as on 0.58.0 (0.815 for the smallest working limit of `verify` on the one-large-file fixture; 0.709 for a peak). 12 of the 154 figures moved by more than 5 %, in both directions (the largest rise 12.4 %). The `extract` cost rule stands (the 42 `extract` shapes give the same files and bytes; 6 moved by more than 5 %, all upwards and none by more than 4.7 MiB, and the worst `VmData` / largest-file ratio is 8.87, under the rule's 9.5 ×). The cost table's version is now 0.60.0.
- **A data directory written by the real 0.10.0 release binary started under the candidate** with every table and every row identical (one run: the schema of every table and index and a hash of every row are the same before and after the first start, the repositories' files are byte-identical, and on the second start the 0.10.0 token, the 0.10.0 session and the password sign-in work).
- **A creation from an archive through the candidate's release binary, with the prikk 0.60.0 release asset first on `PATH`**, with every key adopted and with none, was made and its pages saved (a creation with both keys adopted is *verified*; one with both keys left out is reported **not verified** in the confirmation (`"verified": false`) and its Verification page says *Verification failed*, as on 0.58.0 and 0.59.0).
- **Not measured:** a running server's behaviour against prikk 0.59.0 (not supported); the heat tooling's numbers on any machine but the maintainers'; the container image on this development host (the release workflow builds and starts it).

### What is not built

- **RFC 014 step 2 and step 3** (the pages where a person makes their own tokens, changes their password, sees and ends their sign-ins and reads their own log; provisioning and a collaborators page): 0.12.0 or later.
- **Reading prikk's `trust export` and `trust import`** (D-3, the way a repository's trust can be carried by statement) **waits for prikk 0.61.0**; removing, retiring or revoking a maintainer key, and adding one by a delivery, are not built.
- **The real sui-id through a running planeter server** (the sentence of 0.10.0 about sui-id 0.92.0 stands with its limits).
- Required approvals; several followed branches; a delta delivery; `sync-accept-v1`, `doctor-report-v1` and the typed `repair` of prikk 0.60.0 are not read yet.

## [0.10.0] — 2026-11-28 — accounts you can make and read, and a sign-in provider that can be the only way in

0.10.0 is **step 1 of RFC 014: accounts and sign-in**. The person who runs the server can now make accounts, set their passwords, link them to a sign-in provider, give them roles and make their access tokens **with commands that run beside the live server**, and every one of those acts is written to **the account's own log** in sentences the account's holder is meant to read. The sign-in provider (OpenID Connect) got the settings a real deployment needs: a provider on a private address, how long a sign-in lasts, and **turning password sign-in off**, so that the provider's second factor has nothing weaker beside it. It also fixes **two availability faults in the running service** (a read, an export or a changes page could be answered with an error while prikk was writing). The pages where a person makes their own tokens and changes their own password are **not** in this release (step 2). The whole of it is described on one page, [`docs/accounts.md`](docs/accounts.md), whose every quoted sentence is the program's own, checked word for word by a test.

### Upgrading from 0.9.0

- **Nothing about prikk changes: 0.58.0 or later**, as in 0.9.0 and 0.8.0 (the container image carries it); building from source still needs Rust 1.89.0. prikk 0.59.0 (released 2026-11-28) was tried: the whole workspace's tests passed against it (1,697 passed, 0 failed); **the container image carries 0.58.0, the floor, which is the version every other gate ran with**. **No repository is touched, and no default moved.**
- **The database changes, exactly:** one new table, **`account_events`** (the account log); **new columns on `accounts`** (`created_at`, `disabled_at`, `disabled_reason`, `password_changed_at`, `handle_key`, `handle_collides`) and **on `tokens`** (`id`, `name`, `created_at`, `last_used_at`); and two unique indexes (`accounts_handle_key`, `tokens_id`). All of it is created or added **idempotently at start**; nothing existing is renamed, removed or rewritten, a token's hash and secret are untouched, and a second start changes nothing.
- **What happens to existing accounts and tokens at the first start.** Every account is given a lower-case key of its handle, and every token a public id (16 hexadecimal characters; it names the token, it cannot be presented as one) and the name **"(created before 0.10.0)"**; the tokens keep working exactly as before. When there was something to do the server says so once, with counts only: `planeter: accounts: {n} account(s) and {m} token(s) were given their new identifiers (once; nothing was renamed)`. **Two accounts whose handles differ only by case** (`Alice` and `alice`) **keep working and are not renamed**; the server says `planeter: accounts: {n} account(s) have a handle that differs from another account's only by case; they keep working and are not renamed`, and `planeter operator account list --check` lists them. A **new** handle must be lower case (below).
- **New settings, all optional, all read once at start, and a wrong value refuses the start with a sentence** (never clamped and never ignored): `PLANETER_SESSION_HOURS` (how long a **new** sign-in lasts, 1 to 720 hours, **default 168, which is the seven days it always was**); `PLANETER_LOCAL_PASSWORDS` (`on`, the default, or `off`; `off` needs a provider and refuses the start without one); `PLANETER_OIDC_ALLOW_PRIVATE_ISSUER` (`on` or `off`, the default). **`planeter --help` now lists all three**, and its test now reads every source file of the binary, so a variable read anywhere and missing from the help fails it. The server prints one start-up line for each that is set: the sign-in length (always), the private allowance (when on), password sign-in off (when off).
- **A sign-in made before a setting changes keeps the length it was made with**, and a sign-in made with a password **stays valid** after `PLANETER_LOCAL_PASSWORDS` goes `off`; to end one at once, `account disable` then `account enable` (or `account set-password`) ends that account's sign-ins, and otherwise it ends within `PLANETER_SESSION_HOURS`.
- **Japanese:** the 160 Japanese messages new in this release (the account and token commands 116, the account's own log 28 and 3 more of its sentences that nothing writes yet, the provider's start-up lines 9, the sign-in page 4) were **read in full, against the glossary, by the project's architect (an AI assistant, Claude) on the owner's delegation, on 2026-11-28**: **35 were corrected, and 3 messages that the owner had signed were corrected for one word** (the person who runs the server is このサーバーを運用している人 in every sentence for people), **125 were accepted as they stood**. **The reader is not a native speaker of Japanese and says so**: a reader of Japanese who finds a sentence unnatural should say so, and it is a one-line fix. **The owner's six earlier readings stand, and the flag no longer applies to this release's Japanese**: the server logs no count of unread messages at start. `planeter-i18n-sheet --status`: `ja (日本語): signed off by the architect of the project (an AI assistant, Claude), reading on the owner's delegation on 2026-11-28; 0 message(s) newer than the sign-off (server 0 changed + 0 new, client 0 changed + 0 new); 1057 unchanged.` (the record is data: `crates/planeter-i18n/src/languages/ja.rs` and the `locales/ja.signed` baselines).
- Nothing else has to change.

### For people who run a server

- **`planeter operator account create|set-password|disable|enable|link-oidc|unlink-oidc|grant|revoke|list|show …` and `planeter operator token create|list|revoke …`** run **with the server running** (an account is a row of the database, not a repository, so you do **not** stop the server for these; `operator key add` still needs it stopped). The server looks at accounts, sign-ins and tokens at every request, so what a command did is seen on the very next one. They read `PLANETER_DB`, and `PLANETER_OIDC_ISSUER` for `link-oidc`, and nothing else (never the provider's client secret). Each command is one database transaction: a refusal changes nothing. **Exit codes:** 0 done; 1 refused and nothing changed; 2 the command line is not understood, a value is malformed, or no terminal is there to type a password on; 5 local files or the database. (`3` and `4` are `key add`'s and are not used.) Every command takes `--lang en|ja`.
- **Accounts.** A **new** handle is lower-case ASCII letters, digits, `-`, `_` and `.`, starts with a letter or digit, 1 to 39 characters, no `..`, not a word the server uses for its own pages, and **unique without regard to case** among accounts, organizations and repository owners; **a handle is never changed and never reused**. **No email address is used to find, link or merge anyone**: an identity at the provider is linked by the pair (issuer, subject) and by nothing else. **There is no way to delete an account, on purpose: `disable` it** (reason required; the account is signed out everywhere at once, every token it holds is refused at the next request, a password sign-in answers exactly as a wrong password does, and a person who has just proved who they are through the provider is told plainly that the account is disabled; nothing of the account is deleted).
- **Passwords** are never an argument and never an environment variable: typed at the terminal without echo, twice, or read as one line from a file descriptor (`--password-fd N`). The rule: 12 to 128 characters after Unicode NFKC normalisation, not the handle, not one of the most common passwords (a list inside the program); no rules about capitals or symbols. Stored only as an Argon2id hash. **There is no reset by email and none is planned**: the operator runs `set-password`, which signs the account out everywhere. **A local password has no second factor, and planeter will not build one**: an operator who wants one has people sign in through a provider that has it and sets `PLANETER_LOCAL_PASSWORDS=off`.
- **Tokens.** `token create HANDLE --name TEXT --scope read-only|write|full [--expires-days N] [--repos OWNER/NAME,…] [--out FILE]`: the token is printed **once, on one line of standard output and nothing else goes there** (so `TOKEN=$(planeter operator token create …)` works), or written to a **new file created exclusively with mode 0600**; only its hash is kept. **There is no token without an end** (1 to 365 days, default 90), at most 20 repositories, at most 200 unexpired tokens per account. `read-only` looks and clones; `write` also proposes but **cannot deliver a branch**; `full` can. A token never reaches further than the account's own roles do. A token cannot make or revoke tokens. `token revoke` and `account disable` take effect at the next request.
- **Roles and the account log.** `account grant OWNER/NAME HANDLE --role read|write|maintain|admin` and `account revoke` (which refuses to take away the last administrator unless `--allow-no-admin`). **Every act leaves an event in the account's own log**, saying who did it ("you", "this server's operator", "the sign-in provider") and never holding a secret, a token, a hash or an address; the sentence is written in the reader's language from typed data, so it can never be a stored English sentence. `account show HANDLE` prints the last 50 events.
- **Sign-in settings.** `PLANETER_OIDC_ALLOW_PRIVATE_ISSUER=on` lets **the provider's host and its port, that one authority and nothing else on that machine**, be on a private address (a provider on the same host or network); every other host is judged as before, the address must be https, every endpoint the provider names must be on that host and port, the address checked is the address connected to, and redirects are not followed. **A private certificate authority is not built**: a provider with a private certificate needs its authority in the system's store. **`PLANETER_LOCAL_PASSWORDS=off`**: the sign-in page offers the provider only and says why; **a password attempt is answered exactly as a wrong password is for every account** (the same page, the same single verification of work: nothing tells anyone whether an account exists, has a password, or that passwords are off); **no stored hash is touched**, so turning it back on restores every password; the operator's commands still set passwords and say that password sign-in is off here. **The risk, said plainly:** with it off and the provider down, nobody can sign in through the web; the way back is the operator's restart with the setting `on`.
- **Disabling a person at the provider does not end their planeter sign-in.** A planeter sign-in is independent of the provider's once made (measured: below). **Disable them in both places**, and prefer a short `PLANETER_SESSION_HOURS` (24 or fewer is recommended with a provider). planeter does not ask the provider again whether a person still exists; that is an open question of the owner's.

### For people who use it

- **A person with an account gets a token from the operator** (a file or one line, shown once; `planeter-client --token-file FILE`, or `PLANETER_TOKEN`) and can ask the operator what has been done to their account: the log's sentences are the same everywhere. **There is no page where a person makes their own token, changes their password, sees or ends their sign-ins or reads their own log yet** (step 2).
- **The sign-in page** says, when `PLANETER_LOCAL_PASSWORDS=off`, "Password sign-in is turned off on this server. Sign in through the sign-in provider." and shows the provider's link only. A person who signs in through the provider with an identity that is linked to no account is told so, as before ("This single sign-on identity is not linked to a planeter account. Ask the person who runs this server."); one whose account is **disabled** is now told that plainly ("This account has been disabled. Ask the person who runs this server.").
- **No HTTP route, JSON field or page changed otherwise.**

### Fixed: a read, an export or a changes page could be answered with an error while prikk was writing

- **IS-74.** Every read is admitted by measuring the repository's store (`<repo>/.prikk`). A file that prikk created and removed **between the walk's listing and its look** made the measurement fail, and the read was refused with `503 unavailable` (`planeter: a read was not admitted: the repository store could not be measured: No such file or directory`). It now counts a file that is gone as nothing; **every other failure still refuses**, and so does a missing store. On a stand-in with a writer churning the store, 380 to 394 of 2,000 reads were refused before and **0** after.
- **IS-75.** The same fault in two more places: **the state fingerprint** that an archive export, an advertisement and the file-by-file changes view use as their cache key (231 to 242 of 300 advertisements refused before, 0 after), and the scan of the stored artifacts. The fingerprint of a store that does not change is **byte-identical** to the one 0.9.0 computed (a test holds a constant produced by the old code), so no cache key moves. The check that a failed write changed nothing (`store_signature`) stays strict on purpose: a file that vanished there **is** a change.
- **They were in 0.9.0** (by reading the 0.9.0 code). They were faults of **availability, not of security**, and they failed in the safe direction: the answer was an error, never a wrong page or a wrong file. They showed up as a flaky test once CI began running the tests that need prikk.

### Measured, and what was not

- **planeter's sign-in code was tested with sui-id 0.92.0 on 2026-11-27.** That sentence has limits, and they are part of it: the test ran planeter's own provider code, in process, against a local build of that one release behind a throw-away certificate authority, **not through a running planeter server** (its pages, its cookies and the confined `curl` were not exercised, and a private certificate authority is not supported yet); it says nothing about any other release; and **not shown** were: that a deleted person's identifier is never reused, the values of `acr` and `amr` for a second factor (none was set up), that a new key is published "not before" it becomes the signer, the provider's promise of stability and its embeddable form. A provider other than sui-id works if it speaks OpenID Connect the same way; planeter claims nothing about one it has not tested.
- What the nine checks showed, in short (the page has each): discovery and the code flow with a proof key for a public and for a confidential client; the claims the ID token carries (and that it carries **no name**, so planeter reads none); a replayed, an expired and a mismatched code refused; `prompt=login` ignored by the provider (planeter sends neither it nor `max_age`); a key rotation, with and without planeter's one `no-cache` refetch of the key set; a provider that is slow, down, stopped or wrong ends in a refused sign-in and never a wait of more than 25 seconds; after the person is disabled at the provider, a new sign-in there is refused **while a planeter sign-in made before stays valid until its length ends**; three requests per sign-in.
- **planeter's provider layer now returns an email only when the provider says it verified it** (`email_verified` exactly `true`: the text "true", a number or an absent claim is dropped there, not left to whoever calls it). Nothing stores an email.
- If you use sui-id 0.92.0: its first-run commands are `sui-id --print-sample-config` and `sui-id admin issue-registration-token` (the commands of its later, unreleased documents are not in it); its console makes a confidential client whether or not the box is checked; its login form allows ten posts a minute from one address, so behind a proxy that is not in its `trusted_proxies` everyone shares that limit.

### What is not built

- Self-service pages for a person's own tokens, password, sign-ins and security log (step 2); **provisioning** (an account made on first sign-in) and a collaborators page for a repository's administrators (step 3); a second factor (the provider's job); email recovery (never); a **periodic check that a person still exists at the provider** (the owner's open question); organizations' lifecycle (RFC 015); deleting an account (never: disable).
- **A private certificate authority for the provider**, and with it a sign-in through a running planeter server against a provider with a private certificate that has been **measured**: not yet.
- Removing, retiring or revoking a maintainer key, and adding one by a delivery (as in 0.9.0); required approvals; several followed branches; a delta delivery.

### Under the hood

- **The maintainers' gates** (RFC 010 Amendment 1), in one paragraph: `tools/gates.sh` has three tiers (commit, review, release), runs inside `tools/run-capped.sh` whose CPU, memory and job limits it derives from the machine, runs from a **snapshot** of itself (a script edited meanwhile cannot break a run), generates and checks its own Japanese sheet in the review tier and requires the owner's in the release tier, and keeps its shared build target for its own fresh worktrees only; **CI's `build` job now installs the pinned prikk and runs the tests that need it** (231 tests that skipped for want of prikk run there; the 133 that need bubblewrap with user namespaces still skip on the runner and say so). A built-server test is now always stopped, also when it fails (a shared guard kills and waits for the server). The release tier also checks that no file of any published package is a private key or holds one. None of this is something an operator has to do.
- **One new direct dependency edge and no new crate:** `planeter-auth` uses `icu_normalizer` 2 for the password's Unicode normalisation; it was already in the lock through `url`.
- **RFC 014 in one line:** planeter is a relying party, never an identity provider; the provider is the source of who a person is, and planeter keeps the account, the roles and the log.

## [0.9.0] — 2026-11-25 — maintainer keys, and a quieter release chain

0.9.0 makes **the keys a repository trusts something a person can read and, for the person who runs the server, add to** (RFC 013). The repository page and the history page now list every key the repository trusts with one sentence of where it came from; `GET …/refs` gives the same list as data; a new command, **`planeter operator key add`**, adds one more key to one repository (with the server stopped); and the creation page says how many of the repository's 64 key slots a creation leaves. **What stays impossible is said plainly below: no key can be removed, retired or revoked, and a delivery cannot bring in a key.** The release also fixes the one start-up line that said "listening" before it was true, moves `url` to 2.5.9, and makes the release chain and the test suite less dependent on luck. The prikk floor stays **0.58.0**. Details are in `docs/keys.md`.

### Upgrading from 0.8.0

- **Nothing about prikk changes: 0.58.0 or later**, as in 0.8.0 (the container image carries it); building from source still needs Rust 1.89.0. No new setting and no default moved.
- **The database gets one new table, `repo_key_events`**, created idempotently at start; nothing existing is touched and there is nothing to migrate. No repository format changed. The table says only *how* each key came to be trusted; the list of trusted keys itself is still prikk's.
- **A one-time background pass runs at the first start.** A repository that existed before this release has no record of how its keys came, so the server records them: on a thread of its own that starts **after the server listens** (the server never waits for it), one repository at a time, each read admitted through the same gate as any prikk work. It never changes a repository. It ends with one log line, `planeter: key records: {n} repositories filled, {m} skipped` (a repository flagged for recovery is skipped; a later start fills it once it is cleared), and later starts find nothing to fill. **Until a repository's turn its keys read "Source not recorded"**, which is true: nothing is claimed about a key whose origin was not written down. Keys already trusted by then are recorded as "From the repository's creation (recorded on {date})", because in 0.8.0 the creation form was the only way a key could get there.
- **When the server stops it prints the key-record counters** (`planeter: key records: key_events_backfilled=N key_events_skipped=M`, the ones that are not zero), **also on a server without a spool**. They are counts only: no repository, no key. The `planeter: stopped (…)` line is as before.
- **The server prints `planeter listening on http://ADDR (db: …)` only after it has bound the socket**, and the line itself is unchanged, character for character. A port that is taken now says **`planeter: cannot listen on ADDR: {reason}`** (not "listening" followed by "server error"), removes the process lock and exits 1. A supervisor or a script that waited for the old line will now see it later, when a connection is really accepted; one that read it before the bind and retried can stop retrying.
- **`url` 2.5.9** (RUSTSEC-2026-0592: a stack overflow in `Url::origin()` on nested `blob:` URLs, fixed in 2.5.9) replaces 2.5.8, with `form_urlencoded` 1.2.3 which it requires. planeter's own code never calls `origin()`, and the HTML sanitiser reads only a link's scheme: **the released 0.8.0 contains the old `url` and the issue is not reachable from it**, which is why there was no 0.8.1.
- **Japanese:** the 37 Japanese messages of this release — 27 of `planeter operator`, 8 on the repository and history pages, 2 on the creation page — were **read and accepted by the owner on 2026-11-25**, without change; none is flagged (the record is data: `crates/planeter-i18n/src/languages/ja.rs` and both `locales/ja.signed` baselines).
- Nothing else has to change.

### For people who run a server

- **`planeter operator key add OWNER/NAME --key-id ID --public-key HEX --reason TEXT [--lang en|ja]`** adds one maintainer key to one repository and records that the operator did it, with the reason. **Stop the server first:** the command takes the server's own process lock (`{db}.lock`), so with a server running it exits 3 and says so. It reads only `PLANETER_DB` and `PLANETER_REPOS_ROOT`, `PATH` (to find prikk) and the language (`--lang`, `LC_ALL`, `LC_MESSAGES`, `LANG`), and never a secret of the server. `planeter operator --help` and `planeter --help` describe it. The whole procedure, with every refusal, is in `docs/keys.md`.
- **Exit codes:** 0 done; 1 refused and nothing changed (no such repository; the repository is flagged or has an unfinished write or delivery, so start the server and let recovery finish; the key is already trusted; the key id does not belong to the key; the bound); 2 the command line, the reason or a key is malformed; 3 the server is running or its lock cannot be taken; 4 something was changed and not finished (the message says which, and what to do); 5 local files or the database.
- **The key id is derived, not trusted.** prikk 0.58.0 accepts any well-formed id for any key and would list a wrong one as a second entry for the same key (PK-93), so the command requires `ed25519-` followed by the first 16 characters of the public key and, if they differ, shows the id that belongs to it. Creation does the same check on every key an archive carries and refuses an archive that fails it as "not internally consistent".
- **The reason is public.** It is shown, as text and never as markup, to everyone who can see the repository (the page and the JSON). It must be 1 to 200 characters on one line; characters that disguise text (a bidirectional override, a zero-width character) are accepted and shown as visible escapes. If you record a key that someone added with prikk directly, say so in the reason: the command cannot tell the two cases apart and writes what you say.
- **A run that is killed is finished, not guessed.** The command holds the repository's write lease (its record is the intent). A kill at any point leaves a repository the server's next start flags and recovers by itself; running the same command again then completes the add, or says the key is already trusted when everything was done. A repository that had no key record yet gets one for its older keys **before** the add, so the one new row never makes the repository look recorded when it is not.
- **At most 64 keys per repository**, by every path. Keys cannot be removed yet, so each key added uses a slot for the repository's whole life. The number is a measurement (PK-92, prikk 0.58.0): `verify` took 10 ms at 65 keys and 553 ms at 1,025, and the repository's archive grew with the square of the number of adds (70 KB at 65 keys, 13.8 MB at 1,025). At the bound the command says in words that no more can be added.
- **A debug build has a test hook, `PLANETER_FAILPOINT`, that stops the server (as in 0.8.0) and now also the operator's command (`operator_after_lease|add|verify|bump|event`) at a named point; a release build contains neither the variable's name nor the points** (the ENF-2 script fails if the release `planeter` contains either). It is not a setting.
- **planeter never removes a key, and tests hold it.** It never calls `prikk trust maintainer remove`: one test scans every source file (the operator's command included) and another reads the exact list of trust calls the driver can make.

### For people who use it

- **The repository page and the history page list the keys the repository trusts now**, under "Keys this repository trusts (N)" (a native `<details>`). Each key shows its id, its fingerprint in groups of eight, and one of five sentences: *From the repository's creation.* · *From the repository's creation (recorded on {date}).* · *Added by this server's operator on {date}: {reason}* · *Added by a delivery on {date}.* (nothing writes this today; the page can say it so that it does not change on the day a delivery can) · *Source not recorded.* The list is prikk's own (`trust maintainer list`); planeter's record only says how each key came. When the list cannot be read, the page says "The keys this repository trusts cannot be read now." and shows none (never a list from earlier); a repository you may not see shows no keys. **A server without a spool shows no keys section.** This replaces the page's old list of the keys trusted when the last delivery was checked, which was a past fact under a present-tense heading and absent when nobody had delivered.
- **`GET /api/v1/repos/{owner}/{name}/refs` gains `trusted_keys`**: each key with `key_id`, `public_key`, `fingerprint` and `source` (`kind` is `creation`, `delivery`, `operator` or `not_recorded`; `backfilled`, `recorded_at`, `delivery_id` and `reason` are always present and `null` where they do not apply). The field is **`null` when the list cannot be read now**, or when the server does not show it; the rest of the answer is as before. The OpenAPI document describes it.
- **The creation page says how many keys a repository can trust.** "This repository can trust at most 64 keys. Keys cannot be removed yet, so each key you add uses one for the repository's whole life. Adopting all {n} leaves {m}; adopting fewer leaves more." (for an archive that carries one key: "Adopting this key leaves 63."). The stage's JSON has `keys_max`.
- **What cannot be done yet, said plainly:** **a key cannot be removed, retired or revoked**, by anyone, through any page, command or API of planeter; and **a key cannot be added by a delivery** (a delivery must be signed by keys the repository already trusts, and the keys an archive merely carries change nothing). The reason is prikk's: `verify` judges the whole history against the keys trusted now, so after a key is removed everything it signed fails (PK-90), and retiring a key from a point does not exist yet (PK-91). To rotate, have the new key added and **leave the old key trusted**; for a lost key, the same; for a stolen key there is no remedy that keeps the history verifiable, and `docs/keys.md` says what to do meanwhile. The pages never say "retired" or "revoked"; a test over the catalogs and the rendered pages holds the words.
- **Languages.** English and Japanese. The 37 Japanese messages of this release were read and accepted by the owner on 2026-11-25, without change, and none is flagged: 27 of `planeter operator`, 8 on the repository and history pages, 2 on the creation page. Nothing else in the Japanese changed.

### Under the hood

- **RFC 013, in four lines.** planeter keeps no key and never removes one; the list a repository trusts is prikk's, and planeter's `repo_key_events` table only records where each key came from, never "retired". The operator's command is the one way to add a key after creation, under the server's process lock and the repository's write lease. The record is never claimed beyond what was written. One bound of 64 applies to creation and to the command.
- **The release chain's glibc check no longer fails by a broken pipe (IS-67).** The step piped `docker run … ldd --version` into `head -n 1` under `pipefail`, which fails the step, at random, when `ldd` still has output to write after `head` has read its line; it happened on the 0.8.0 tag run's arm64 job. The output is now read whole and its first line taken from the variable (the line the checker receives is the same), `ci.yml`'s one other `| head` was changed to the same form, and `planeter-pin-check` fails on a pipe from `docker` into `head` in a step with `pipefail`. A rehearsal of the chain (`release.yml`, `mode=rehearsal`) was run on both architectures.
- **Tests that asserted a number of milliseconds now assert the ordering they mean (IS-69).** Sixteen assertions in eight files (the admission gate, the lease, the gates' cheap routes, the fetch's 304 and have-list, the graceful shutdown) are held by latches and files the test releases instead of by a clock; guards under five seconds were raised; two more tests (the export deadline test, now ten seconds, and `server_kill`'s start, which retries the connection) were fixed after loaded runs showed them failing. **`tools/repeat-under-load.sh N -- COMMAND…`** runs a command N times under CPU load (one busy worker per core) and lists the runs that fail.
- **The listening line and the bind (IS-70).** `planeter_web::serve_on` takes an already bound listener; `serve_until` keeps its signature and calls it. `planeter/tests/listening_line.rs` holds that a taken address never prints the line and that a connection made the moment the line is read is accepted (20 fresh servers by default; `PLANETER_LISTENING_LINE_SERVERS` raises it).
- **The release image's base moved** to the `debian:trixie-slim` index of `trixie-20261123-slim` (Debian 13.8: glibc 2.41-12+deb13u5, zlib with CVE-2026-85091 and CVE-2026-27171 fixed, OpenSSL 3.5.9), on both architectures; the glibc is still 2.41. Nothing else of the chain moved: the actions, BuildKit v0.34.2, the compiler 1.99.1 and the two gate tools (`cargo-deny` 0.20.2, `cargo-audit` 0.23.0) are as in 0.8.0.

## [0.8.0] — 2026-11-21 — landing by delivery, and prikk 0.58.0

0.8.0 lets reviewed work **become the project's branch without the forge holding a key** (RFC 008). A maintainer seals the work with their own prikk and their own key, runs **`planeter-client deliver`**, and the server checks the repository they send against a written rule, says in plain words what would change, and — only when the maintainer confirms — makes the maintainer's branch the repository's `heads/main`. The open proposals stay open (their pending work is made again from the artifacts the server kept), the ones whose work is now in the project's branch show as **landed**, and a landed proposal's revision can be looked at file by file. The server signs, seals, merges and closes nothing at any step. The release also moves the prikk floor to **0.58.0** (a breaking prerequisite, said first below), fixes the per-clone freshness record of `planeter-client` (IS-62), and pins the container build's BuildKit image to v0.34.2 (IS-60).

### Upgrading from 0.7.0

- **Install prikk 0.58.0 or later** before you start the new server (the container image carries it). A server on prikk 0.57.0 refuses to start with `unsupported prikk version 0.57.0; planeter requires >= 0.58.0`, and `planeter-client` stops with its own message. Why the floor moved: `prikk sync accept` reads the artifact object by object instead of holding it whole, so its memory follows the largest object and not the artifact, and it takes 4 fsyncs a patch instead of 10; `sync seal`, the maintainer's side, read 5.5 GB for 1,000 claims on 0.57.0 and reads 23 MB on 0.58.0. Existing hosted repositories keep working; new ones are format 8 as before. Building from source still needs Rust 1.89.0.
- **The memory an accept is admitted at changed, so operators may now admit more.** The default 100 MiB proposal is admitted at about 467 MiB of the memory budget (it was 720 MiB; 0.46 GiB against 0.7 GiB), so a **3 GiB host now admits the default bound** (a 2 GiB host still does not); a 4 GiB host admits artifacts up to 195 MiB (125 MiB before); a bound raised to 256 MiB needs about 1.14 GiB (1.8 GiB before), a host of about 6 GiB. If you set `PLANETER_PRIKK_MEMORY_BUDGET_MB` or raised `PRIKK_EXCHANGE_MAX_BYTES` on 0.57.0 to fit the old cost, you may now admit more than you meant to: look at the start-up line, which says what is admitted. The cost of a read (`log`, `show`, `tree`, `cat`, `verify`, `extract`) and of a creation or a delivery is unchanged: all 77 read-cost rows were measured again on 0.58.0 and none moved by more than 5 %.
- **The database gets one new table, `deliveries`**, created idempotently at start; nothing existing is touched and there is nothing to migrate. No repository format changed.
- **Deliveries are on exactly when proposals are**: when `PLANETER_SPOOL_DIR` and `PLANETER_ARTIFACT_DIR` are set. With neither there are no delivery routes (the same not-found as for proposals). The archive bound is the import's `PLANETER_IMPORT_MAX_MB` (default 100 MiB): **a repository larger than it cannot be delivered** until the operator raises it. During a delivery the disk holds the archive, the staged repository (about the archive again) and the previous generation of the repository until the end, so leave room for about three times the archive.
- **Nothing in the spool needs clearing.** The file-by-file view's cache keys are unchanged and the entries 0.7.0 wrote are read as before (`compared.landed` is `false` for them); the first view of a revision after the upgrade is unaffected, and a landed revision's view is new and has its own entries.
- **Japanese:** the 107 Japanese messages of this release — the delivery's pages and API messages, `planeter-client deliver` (and the changed `help.main`), the landed view's five and the new words of the delivery route's `413` — were **read and accepted by the owner on 2026-11-21**, without change; none is flagged (the record is data: `crates/planeter-i18n/src/languages/ja.rs` and both `locales/ja.signed` baselines).
- Nothing else has to change: no new setting, no default moved.

### For people who run a server

- **Breaking, first: the prikk floor is 0.58.0** (see above). `MIN_PRIKK_VERSION`, `release.yml`, `ci.yml` and the `Dockerfile` all say 0.58.0; `planeter-floor-check` holds the four equal.
- **Deliveries.** A delivery replaces the repository's `heads/main` by a maintainer's sealed history, after a written rule over history prikk verified and a key this repository already trusts signed. **Who may deliver:** a maintainer or an administrator of the repository, with a token whose scope is `full`; a `write` token is capped below merge-seal and gets `403`; a stranger and a hidden repository get the one `404`. **The limits:** one archive of up to `PLANETER_IMPORT_MAX_MB`, a 600 s deadline for the check, 1,024 MiB of staged archives in all, at most 2 deliveries at once for a person and one in flight per repository; a delivery that is not confirmed within a day is removed (an hourly sweep). **The start-up line:** `planeter: deliveries on: an archive of up to 100 MiB, 600 s deadline, 1024 MiB of staged archives, at most 2 at once, one per repository; a delivery not confirmed in a day is removed`; at stop the server prints the counters (`planeter: deliveries: accepted_reports=… done=…`; they carry no file, branch or key name). See `docs/deliveries.md` for the steps, the refusals and what to do about each.
- **An unfinished delivery is finished, not rolled back.** The install is: check the rule again under the repository's write lease, record the intent (durably, before anything moves), exchange the staged repository for the live one, bump the revision counter, make the open proposals' pending work again from the artifacts the server kept, `verify`, done. A kill before the exchange abandons the delivery and the old repository is untouched; a kill at or after it is **completed at the next start** (or by an administrator's recovery run, which clears the stale locks of a killed prikk call with `unlock --force` after its witnesses agree, never `--yes`). The repository is flagged `a write did not finish (delivery_unfinished)` meanwhile and `GET …/recovery` shows why. A failure after the exchange is flagged, loud, and keeps the previous generation for an administrator. The exchange is two ordinary renames (no `unsafe`, no new dependency): the repository's directory is absent for about 60–90 µs, and a request that opens it then is answered `503 unavailable` and can be retried.
- **What a delivery costs.** The check is `archive verify` (3.0 × the archive) plus `archive import` (6.0 ×), admitted at the creation cost model from the heavy pool, in a scratch repository on the repositories' own filesystem (a repository on another filesystem than the stage cannot be delivered: the answer is `unavailable`). The confirmation holds the repository's write lease for the whole install: 0.3 s for a small repository, about 1.4 s for a 63 MiB archive with a 20 MiB proposal, about 6 s (12 s on a loaded host) with a 1,000-patch revision; during it an accept or a second delivery is `busy` and reads are not delayed. It grows with the number and size of the open proposals, not with the delivery.
- **`sync seal`, the maintainer's side, as measured** (prikk 0.58.0; the server does not run it). Each claim adds one new file, so the tree ends with N paths. Measured on an encrypted btrfs disk: 100 claims 1.0 MiB; 1,000 claims 7.1 MiB; 10,000 claims 183.6 MiB and 670 s; it reads about 23 KB a claim (1,000 claims took 104 s and read 23 MB; 0.57.0: 139 s and 5.5 GB; 10,000 claims read 233 MB). **The memory of `sync seal` grows with the number of claims. With a tree that stays the same size it grows linearly (68 MiB at 10,000 claims). With a tree that gains a file per claim it grows faster than linearly (181 MiB at 10,000 claims).** The time depends on the disk: about 90 s on tmpfs, 670 s on an encrypted btrfs disk for the same work. No speed is claimed for 0.58.0: its fsyncs fell, the wall time per patch of an accept did not on the measuring machine (about 19 ms a patch for 1,000 patches on both versions).
- **A debug build of the server has a test hook, `PLANETER_FAILPOINT`, that stops the engine at a named point; a release build does not contain it** (the ENF-2 script fails if the release binary contains the name). It is not a setting.
- **The container image's BuildKit builder is pinned to v0.34.2** (IS-60: the two advisories that named v0.33.1, GHSA-2fqp-xg6f-v7gj and GHSA-w26x-xg27-7qjc, are fixed in it). Only the release build is affected, not the running server.
- **The gate tools stay pinned** as in 0.7.0: `cargo-deny` 0.20.2 and `cargo-audit` 0.23.0.

### For people who use it

- **A maintainer: `planeter-client deliver https://host/owner/name`.** Run it in your own prikk repository (or name it with `--repo DIR`) after you have sealed the work with your own key. It exports your repository with your own prikk, sends it, and prints what the server found; you confirm with `y` (there is no default yes), or pass `--yes`; `--dry-run` stops after the report and cancels. A real report:

  ```
  Exporting your repository…
  Exported your repository (21.5 KiB).
  Sending 21.5 KiB to 127.0.0.1 to be checked…
  Delivering replaces this repository's branch heads/main with yours. It is accepted only if yours continues from the current one; nothing is signed by this server.
  To carry it out, confirm it. To give it up, cancel it. A delivery that is not confirmed is removed after a day.
  The project's branch would go from 76914127b56e to 7dc412b26b08.
  Your delivery adds 5 changes to this repository's history.
  Open proposals that stay as they are: 2 (#c-5922edb59ef3b8e43d9bdce5 "P3"; #c-e28a2ef02ce25d1c6701aeb2 "P2").
  Proposals whose work is already in your branch, so they will show as landed: 1 (#c-7b2a8d75ebebb715c22b567c "P1").
  ```

  A delivery is accepted only if yours **continues from the current branch** and every change is signed by a key this repository already trusts. An older, divergent or unrelated repository, a key the repository does not trust, a deleted branch and an archive too large are each refused in one sentence that says what to do (`docs/deliveries.md`); a refusal changes nothing on the server. A `write` token cannot deliver (`403`: it needs full access, from a maintainer). The delivery is carried out by the server: if you stop the program it goes on, and the program prints the delivery's id and address before it waits. Exit codes: 0 done (or nothing to deliver, a dry run, a declined prompt), 1 the server refused or the delivery did not go through, 2 the command line (no terminal without `--yes` is refused before anything is sent), 3 network, 4 your prikk, 5 local files.
- **Everyone: the repository page and the history page say who delivered.** "Delivered by {name} on {date}: signed by a key this repository trusts and checked by prikk.", "The project's branch is heads/main." and, under a `<details>`, the keys the repository trusted when the delivery was checked. A repository that never had a delivery shows nothing new. `GET …/refs` gains `followed_ref` and `last_delivery`.
- **Landing counts `heads/main` only.** A proposal lands when its patches are in a block of the project's branch; being in another branch a delivery added lands nothing. A landed proposal stays landed.
- **The changes of a landed revision can be looked at.** Its page and its JSON show the files that the project's branch gained from it, built from the sealed history (the blocks of `heads/main` that carry the revision's patches), with the statement "These changes have landed: they are part of the project's branch." and `compared.landed: true`. If the revision's work is **partly** in the project's branch and partly still waiting, the answer is the new reason `partly_landed` (409): "Some of this revision's work has landed in the project's branch and some is still waiting here, so its changes cannot be shown as one change." A revision whose work is all there but not in one run of consecutive changes is `not_one_change`, as before. **Known limit (IS-63):** a proposal built on top of another proposal loses its file-by-file view when the one under it lands, unless it was looked at before.
- **`planeter-client fetch`, an older clone and a fresh one.** A fresh `clone` has the project's branch exactly. An older clone's `fetch` lands the new tip as a received copy and never touches your own branches; after a fetch that landed a moved project branch the client says so in one sentence: "The project's branch moved on the server. A fresh clone has it exactly; to follow it in this clone, merge it yourself with prikk (this makes your own commit, not the server's)." **IS-62 is fixed:** the client's freshness record is per clone, no longer per server address, so a second clone of the same repository is no longer told "Nothing changed on the server since the last fetch" about a state it never saw. An old record is used only by the one clone that can have written it.
- **Languages.** English and Japanese. The 107 Japanese messages of this release were read and accepted by the owner on 2026-11-21, and none is flagged. The new Japanese term for a delivery is 引き渡す / 引き渡し.

### Under the hood

- **RFC 008, in four lines.** A delivery is a repository archive and nothing else. It is staged in a scratch repository that trusts exactly the repository's adopted keys (never the archive's), checked against a written rule, reported, and only then installed by replacing the repository with its staged successor. The forge's `heads/main` is then the delivered `heads/main`, so clones, fetches, reads, the proposal base, landing and the changes view keep working with no new concept. The forge adds no signature (ENF-2 scans both binaries).
- **The rule** (the staged repository is the only input; the first failure is the answer): `heads/main` is a local branch in the stage and nothing is received; every local ref's tip is sealed by an adopted key and `verify` has no publication-trust issue; for every published ref the live repository has, the live tip is a block of the staged ref's chain; no ref the live repository has is missing; and **the delivery changes at least one ref** (a ref moves, or a ref the live repository lacks is added). The closed reasons are `no_main`, `unadopted_key`, `not_a_successor`, `older_or_diverged`, `unrelated`, `branch_missing`, `nothing_to_deliver` and `damaged_archive`, beside the errors of the call (`too_large`, `stage_limit`, `busy`, `needs_recovery`, …). The chain is read whole, never with a fixed limit (up to 200,000 blocks). A refusal leaves the live repository byte-identical (tested by tree hash for every archive of the measurement).
- **The delivery's states** are nine and closed: `staged → reported → confirmed → exchanged → reaccepting → done`, with `failed`, `abandoned` (never after the exchange) and `expired`.
- **The API.** `POST /api/v1/repos/{owner}/{name}/deliveries` (the import's framing and edge limit; `201` with the delivery, `202` when the check takes longer than 25 s), `GET …/deliveries/{id}`, `POST …/deliveries/{id}/confirm` (`200` final, `202` while it runs), `DELETE …/deliveries/{id}`; two new error codes, `delivery_busy` and `delivery_not_confirmable`, beside `stage_limit`, `stage_expired`, `needs_recovery` (503) and the existing ones; the changes routes gain `compared.landed` and the reason `partly_landed`; the OpenAPI document carries all of it. The delivery route's `413` has its own words ("That archive is larger than this server accepts.") with the limit in MiB in the hint.
- **Landing and the view of landed work.** What a revision *is now* is asked first from facts: while all its claims are pending it is shown as in 0.7.0; otherwise its patches (the ids it declared together with the ids it added) are asked of the blocks of `heads/main` with the landing observation's own function. One run of consecutive blocks is its change set (cached under the two block ids, content-addressed, never stale); the counters `landed_ok` and `partly_landed` are new.
- **`planeter-client` internals.** `deliver` exports into a private scratch (mode 0700, the archive 0600) that is removed on every exit path; after a `SIGKILL` the run's advisory lock tells the next run that the directory is nobody's. It never retries a refused answer, follows no redirect, speaks https only, and calls on prikk only `archive export` and one `log` read (a source scan holds it: no `seal`, `merge`, `branch close`, `--allow-non-fast-forward`, and no `--yes` on prikk).
- **The JSON-reliance test.** `planeter-prikk`'s `unknown_fields` test reads 19 real prikk 0.58.0 documents and holds what the readers do with unknown fields, open and closed values, absent versus null and large integers. When a prikk release changes a shape it fails on purpose; its header says what to do.
- **The accept constants** moved with prikk 0.58.0 (a blob holds about 4.0 × its size on `sync accept`, 7.0 × on 0.57.0; many-patch artifacts 0.01 to 0.2 ×). An import records the history it confirmed, so the changes view of a repository **created from an archive on 0.58.0** is no longer "provisional" (a repository created on 0.57.0 stays provisional). `unlock --yes` no longer clears a lock whose holder is `unknown` on 0.58.0; planeter passes only `--force`, on every version.

## [0.7.0] — 2026-11-18 — the file-by-file view of a proposal, and the gate tools pinned

0.7.0 adds the **file-by-file view of a proposal's revision** (RFC 005 part 6): a page that lists the files a revision changes, a page for each file's diff, and two API routes that give the same answers as data. The files are rebuilt by prikk from the patches the server holds; nothing in the view is signed. It also pins the two tools that gate every push and every release. The prikk floor stays **0.57.0** and the minimum compiler **1.89.0**; it adds no setting, changes no default, no database table and no repository format.

### Upgrading from 0.6.0

- **Nothing has to change.** No new setting; the prikk floor is still 0.57.0 and building from source still needs Rust 1.89.0. The database and the hosted repositories are untouched (no table and no format changed), and the view stores its answers only in the spool (see below), where nothing needs clearing: the view's cache is new in this release, and an entry written by a development build of it is never read, because every key carries a format version.
- **Japanese:** the Japanese of this release — the pages and the API messages of the file-by-file view, the two cut-marker messages, and the client's `help.propose` (changed) and `propose.revision_keeps` (new), 95 messages in all — was **read and accepted by the owner on 2026-11-17**, and the 24 of them that were then reworded (for consistency and naturalness) were read again and passed the same day (the record is data: `crates/planeter-i18n/src/languages/ja.rs` and both `locales/ja.signed` baselines). `planeter-i18n-sheet --status`: `ja (日本語): signed off by the owner on 2026-11-17; 0 message(s) newer than the sign-off (server 0 changed + 0 new, client 0 changed + 0 new); 754 unchanged.` The count of messages newer than the sign-off is **0**, so the server logs no such line at start (as in 0.6.0).

### For people who run a server

- **The view needs the spool.** It is part of proposals, which need `PLANETER_ARTIFACT_DIR` and `PLANETER_SPOOL_DIR`; with no spool there are no proposals and no view. The start-up line "planeter: the file-by-file view of a revision: at most 30 s and 64 MiB of files per view, answers kept in the spool (up to 64 MiB)" says it is on.
- **What a view costs.** A revision's view is two extractions under one admission: the same cost as an `extract` read, 9.5 × the 64 MiB bound + 8 MiB (616 MiB of the heavy pool at the defaults), with a 30 s wall; a busy server answers `busy` (503, `Retry-After`), a run past the wall `timed_out`. The answers are kept in the spool (`changes-cache/`, disposable, least recently used out past 64 MiB) and a cached answer needs no admission. **At most eight requests wait for one revision's view; the ninth is told the server is busy at once.** No new setting.
- **The tools that gate every push and every release are pinned (IS-58).** `ci.yml`, `release.yml` and `supply-chain.yml` install `cargo-deny` 0.20.2 and `cargo-audit` 0.23.0 by exact version with `--locked` (they used to install the newest); `planeter-pin-check` now fails on a gate tool without an exact version or `--locked`, on any other `cargo install` in a workflow, and on a workflow that names another version. A pin moves at the pins review of each release.

### For people who use it

- **Each revision on the proposal page links to "See the changes in revision N"** (the old sentence "The file-by-file view is not available yet" is gone). The **changes page** lists the files a revision changes in one table (File, Change, Lines, Notes) with a summary line, and says in plain sentences what the files are (rebuilt from the patches; nothing here is signed), whether the history was checked (it may only be replayed), and what they are compared with; a **file page** shows one file's diff as one table with a visible "+" / "−" and a hidden word on each row, and a symbolic link as a sentence.
- **What it does not show, said in words.** A text file is shown up to 256 KiB a side and 5,000 diff lines a file; a file that is not UTF-8 text or is binary is listed with its reason, not shown; a symbolic link is shown as a link, never followed; a line over 2,000 characters and a name over 1,024 bytes are cut, and the page says how much was left out, in the reader's language. A file moved to a new name is a deletion plus an addition. Every reason the view can be unavailable (the revision cannot be shown file by file, it is too large, the server is busy, it took too long, it failed) is a plain page with what to do next, in English and Japanese.
- **Adding a revision with `planeter-client propose --proposal ID` works.** In the 0.5.0 and 0.6.0 clients **the server refused it** (the client sent the target branch beside the proposal id, which the server does not accept), so a person who needed a second revision had to open a new proposal; **upgrade the client**. The first revision fixes a proposal's title, description and target, so `--title` or `--description-file` with `--proposal` is now refused by the client itself, at once, in one sentence; the server's `reason` for a refused request shows under `--verbose`. No change to the server or the API.
- **Safe to read.** Names and text from a proposal reach a page only after three looks (the engine's display function, the page's, the template's escaping); nothing scrolls sideways at 320 CSS px; added and removed rows differ by a solid and a dashed border as well as by colour. Accessibility was checked by the structural and stylesheet tests and by one browser measurement (Chromium: no sideways scroll, no target under 24 × 24 CSS px, a visible focus ring on every focusable element); **no assistive technology has been tried**, and the diff table with a screen reader is the first thing to try (`docs/accessibility.md`).
- **Languages.** English and Japanese. The Japanese of this release — the file-by-file view (pages and API), the client's `help.propose` and `propose.revision_keeps` — was read and accepted by the owner on 2026-11-17, the 24 that were then reworded being read again and passed the same day; the count of messages newer than the sign-off is 0 (`ja (日本語): signed off by the owner on 2026-11-17; 0 message(s) newer than the sign-off (server 0 changed + 0 new, client 0 changed + 0 new); 754 unchanged.`). The English sentence "Compared with … (the block the first patch continues from)" says "the point in history" instead of the internal word.

### Under the hood

- **The API** (RFC 005 part 6, first part). `GET …/proposals/{id}/revisions/{seq}/changes` lists the files a revision changes and `…/changes/{file_id}` gives one file's diff, compared with the revision's own base and rebuilt by prikk from the proposal's patches (nothing is signed). New error `changes_unavailable` with a closed `reason`: `claim_not_held` (409), `not_one_change` (422), `tree_too_large` (422), `busy` (503, `Retry-After`), `timed_out` (503), `failed` (503). Twelve new messages in each language (a message and a hint for each of the six reasons). **Cut text is data, not words:** a line over 2,000 characters and a name over 1,024 bytes are returned as their head and nothing else, with `cut_chars` (on the diff line) and `path_cut_bytes` (on the file entry) saying how much was left out, both omitted when 0 and both additive in the OpenAPI document; the engine writes no English into the data, and a name is cut at a character boundary. The change-set cache has a version in its key (`v2`), so no earlier entry is read.
- **The engine.** Paths and text are display-safe (invalid UTF-8, controls, bidirectional and zero-width characters are shown as visible escapes); a diff is bounded; the two pages ask the same functions as the API, so the two cost the same. About 80 new messages in each language for the pages and two for the cut text.
- **IS-58.** The gate tools are pinned as described above; `planeter-pin-check` enforces it.

## [0.6.0] — 2026-11-14 — prikk 0.57.0, Japanese signed off, languages as data, two advisories closed

0.6.0 moves the prikk floor to **0.57.0**, makes the Japanese pages, API messages and `planeter-client` available by default (signed off by the owner, twice), turns "a language" into a row of data in a shared crate, makes a failed upload judged by evidence instead of by one fact, and updates two dependencies for advisories (`ammonia` 4.2.5, `rusqlite` 0.41.1 with SQLite 3.54.1). It adds no feature to proposals, review or repository creation, and changes no default.

### Upgrading from 0.5.0

- **Install prikk 0.57.0 or later** before you start the new server (the container image carries it). The server refuses to start on an older prikk with the pin's own sentence; `planeter-client` stops at its own floor message. Existing hosted repositories keep their format (the driver never runs `format upgrade`); new ones are format 8.
- **Building from source needs Rust 1.89.0** (it was 1.88.0); the binaries and the image are unaffected.
- **Databases need no migration.** The tables are created idempotently at start and none changed. The bundled SQLite moves from 3.46.0 to 3.54.1, and this was rehearsed rather than assumed: a database written by the released 0.5.0 server (a real proposal with a comment and a decision, accounts, tokens, sessions, a repository flagged for recovery) opened and was served identically by the new build after a clean stop **and** after a SIGKILL that left a `-wal` file (every comment the killed server had acknowledged was there); a database the new build had written was then opened, read and written by 0.5.0 again, so a rollback to 0.5.0 works. `PRAGMA integrity_check` was `ok` and the journal mode `wal` in every direction. Not covered by the rehearsal: large databases, a `-wal` of a different page size, a power loss, other platforms.
- Nothing else has to change: no default setting moved in this release.

### For people who run a server

- **Breaking: the prikk floor moves to 0.57.0 (the 0.56/0.57 re-baseline).** planeter now requires prikk **0.57.0 or later**, for the server and for `planeter-client`
  (the container image carries it; `MIN_PRIKK_VERSION`, `planeter-client`'s floor, the release workflow, CI and the Dockerfile agree). Why: from 0.57.0 every new
  repository is **format 8**, which 0.56.0 and earlier refuse, so a server on 0.57.0 and a client on 0.56.0 could not work together; one floor for both. Existing
  hosted repositories keep their format (the driver never runs `format upgrade`). What 0.56.0/0.57.0 changed that planeter now reads: `sync pending` lists a patch
  only once a claim names it (so a killed or failed accept leaves **no pending prefix**, only unreached patch and blob objects, which `doctor` reports as one
  information finding, `PRIKK-DOCTOR-UNREACHED-CONTENT`, and recovery counts as clean); `extract --claim` works over a chain of pending claims and reports the chain; rollbacks,
  diverged histories and histories that do not connect are refused by default on import (the driver never passes `--allow-non-fast-forward`; planeter's creation flow meets
  only a first import); `unlock` records when the holder started (read, never trusted). Typed readers for `sync pending --format json` and for an import's refusal are in
  place and not used yet.
- **Building from source needs Rust 1.89.0.** The declared minimum compiler rises from 1.88.0 to 1.89.0 (`rusqlite` needs it); the `msrv` job of CI proves it.
- **`PLANETER_PREVIEW_LANGUAGES` now means "draft languages", and none exists today.** A code that is already offered (Japanese) is accepted, needs no setting, and the server logs that it
  is not needed; a draft language named there is offered only on the operator's request and logged once as a preview.
- **The server answers in its own words when the framework would not (RFC 012).** A request body over 2 MiB, an address the server cannot decode, an address
  nobody serves and a method a page does not take used to get the framework's plain-text reply or an empty page. Under `/api/` they are now the API's one JSON
  shape (`invalid_request` 400, `payload_too_large` **413**, `not_found`, `method_not_allowed`, each with `code`, `message` and `hint`), in the caller's language; elsewhere they are a page with a heading,
  one sentence and a link, with the same status. The proposal upload and the archive staging keep their own bounds. The OpenAPI document lists the 413 where a body
  is read.
- **The language is negotiated by BCP 47, and the switcher becomes a menu from four languages on.** A caller's request is matched exactly, then by script, then by language (`zh-TW` gets `zh-Hant`, `pt-PT` gets `pt-BR` when only that ships); the footer
  shows a button per language and, from four languages on, one menu.
- **Start-up lines.** The server logs, once, a language count only when a signed-off language has messages newer than its sign-off (for Japanese there are none: the line is gone); it logs the
  `PLANETER_PREVIEW_LANGUAGES` lines described above.
- **Memory cost of an `extract` read: 9.5 × the extraction byte bound + 8 MiB (was 9.0 ×).** On prikk 0.57.0 a file edited 128 times reached 9.16 × its size, above the old multiple; at the default bound (64 MiB) the cost is 616 MiB of the heavy pool (584 MiB before). No page or API of this release calls `extract`.

### For people who use it

- **Japanese is now available (RFC 012 D-3f).** The Japanese texts of the pages, the API's error messages and `planeter-client` were reviewed by their reviewers and signed off by the owner on 2026-10-31; the owner read the later messages and the Japanese accessibility statement again on 2026-11-14, wrote the final wording of one sentence (the legend of the badge 「一覧にありません」) and accepted all the others. A caller who asks for Japanese (`Accept-Language: ja`, the `planeter_lang` cookie, or the button in the footer of
  every page) gets it, with no operator setting; **a caller who does not ask is English, as before**. `planeter-client` speaks Japanese when `LC_ALL`, `LC_MESSAGES`
  or `LANG` says `ja` (and with `--lang ja`; `--lang` wins). The first review found and fixed 25 inconsistencies of wording before the sign-off (one word for one thing:
  the verb *change* is 変わる, *sign in* is ログイン, *refused* is 拒否), and one sentence that promised a signature the keyless forge cannot promise. The `planeter-client` help line and its wrong-`--lang` refusal now name the shipped languages from the registry (the help
  prints `--lang en|ja` exactly as before; the refusal lists them: "Use one of: en, ja.").
- **"Not listed here" no longer says something untrue.** After a patch arrives only as received sealed history (prikk 0.56.0 and later: it is then not pending), the page said "neither held
  by this server nor in the history it holds" one line above "found in history received here". The legend now says "not one of the unsigned patches this server holds, and not in the
  project's history" (English), and the Japanese badge and legend follow (一覧にありません; the explanation likewise, in the owner's own words).
- **A failed upload is judged by evidence.** When a proposal's upload fails after the server began storing it (a write error: disk full, permissions, a failing disk), the server no longer answers "refused, nothing was left" unless it can show that nothing changed; otherwise it flags the repository for recovery, keeps the upload, and a resend finishes. Nothing about a person's data changes; the technical account is below.

### Under the hood

- **Languages are data: any number of languages, with a record of who signed what (RFC 012 D-3, amended 2026-11-04).** A new shared crate, `planeter-i18n` (the eleventh published crate, published first),
  holds the only list of languages: each language's tag, name in itself, direction, plural rule, separators and **sign-off record** (who read it, when, which
  commit and review sheet). Nothing else changes for English and Japanese. What it makes possible: plural categories beyond `one` and `other` (Russian, Polish,
  Arabic and Welsh rules are in and tested), matching by BCP 47, and one review-sheet tool for any language (`planeter-i18n-sheet`, replacing the Japanese-only one). **A message
  written or changed after a language was signed off ships and is flagged until a reviewer has read it**: the server logs how many at start, the sheet marks every row, and the
  release notes list the count. For Japanese the count is **0** (`planeter-i18n-sheet --status`: 661 messages unchanged since the 2026-11-14 sign-off).
- **A failed accept is called "refused" only on positive evidence that it changed nothing (found by the 0.56 re-baseline).** Since prikk 0.56.0 the claims are written
  last, so an accept that fails after it has stored the patches and blobs (a write error: disk full, permissions, a failing disk) leaves `sync pending` as it was while the
  store changed. planeter used to read that as "prikk refused it and nothing was left": the proposal was answered *refused*, the intent closed and the artifact discarded,
  with orphaned objects in the store and no recovery flag. It now compares a **store signature** (the size and modification time of every file under `.prikk`, leaving out
  lock files) taken before the accept and after the failure, besides the pending set: only when both are as they were is the answer *refused*; anything else, or a signature
  that cannot be read, is *incomplete* (the repository is flagged, the intent and the artifact are kept, recovery runs, and a resend finishes). Refusals that change nothing
  (a bad signature, a truncated artifact, an over-limit object) are answered as before.
- **Security-relevant dependency update: `ammonia` 4.2.4 → 4.2.5 (RUSTSEC-2026-0533, mutation XSS through embedded MathML and SVG).** `ammonia` cleans every README, description and comment the server shows. planeter's configuration enables none of the tags the advisory needs (no `math`, no `svg`, none of the raw-text tags), so it was not exposed; it is updated anyway, and a regression test keeps the advisory's shape inert and the sanitizer's output a fixed point.
- **Security-relevant dependency update: `rusqlite` 0.32 → 0.41.1 (RUSTSEC-2026-0459).** The bundled SQLite was older than 3.54.0 and could return uninitialised page-cache memory when a process opens a database together with a `-wal` file of a different page size; the bundled SQLite is now 3.54.1. planeter opens only the database file the operator names (`PLANETER_DB`), so it was not reachable from a request; it is updated anyway. **The declared minimum compiler rises from 1.88.0 to 1.89.0** (`rusqlite` needs it). The new dependency `foldhash` (through `rusqlite` → `hashlink` → `hashbrown`) is licensed Zlib, a permissive licence; it is allowed for that one crate only, by an exception in `deny.toml`. `cargo deny` and `cargo audit` report nothing, and no advisory is ignored.

## [0.5.0] — 2026-10-31 — propose, review, create: the first release in which a person can put work to the forge, and the forge still holds no key

0.5.0 is the first release in which a person can **propose work** to the forge, have it **reviewed** (comments and decisions), and **create a repository** (empty, or from a maintainer's archive), with the forge still holding no key: nothing a proposal carries is sealed, merged or published by the server, and nobody approves a patch a keyless server holds. It also ships `planeter-client`, a separate program for a person with their own prikk and their own keys, and a release chain that runs the image it ships. **Breaking changes are listed first** under "For people who run a server" (the verify API's removed fields, the change API's `assurance`, the required prikk 0.54.0, the new defaults of the proposal bounds, the image base).

**Distribution of `planeter-client`:** 0.5.0 ships it through crates.io (`cargo install planeter-client`) and as source; release-asset binaries of the client are not part of this release.

### For people who run a server

- **The verification page no longer shows "N of M sessions verified", and the verify endpoint no longer returns
  `verified_sessions` and `total_sessions` (IS-49) — a breaking change to the success body of
  `GET …/verify`.** prikk's `active_sessions` is not a tally of work (`count` is the number of session folders,
  always one; `verified_count` a fixed 1), so the sentence next to the badge suggested progress that does not exist.
  The checks, the verdict, the stages and the badge are unchanged.

- **The change page no longer says "Verified" for a sealed patch (IS-44) — and the change API's `assurance`
  changes with it.** The change page showed the badge **Verified** for any patch that is signed into the history,
  although no verification runs on that page. A sealed patch is now labelled **Signed into the history** in a plain
  (not green) badge, and **Verified** appears only where a verification ran and passed: the repository, history and
  verification pages. **API (breaking for a client of `GET …/change/{target}`):** the `assurance` of a sealed
  patch is now `"sealed"` instead of `"prikk-verified"`; `"forge-approved-unsealed"` (queued) is unchanged, and
  `"prikk-verified"` remains a value of the schema but no change response carries it. A stage of `GET …/verify`
  that is `halted` now carries `after` (the id of the stage it stopped after), as a `not_evaluated` one carries
  `blocked_by`; `detail` is unchanged. Wording: the Verification page's failed explanation says "They are listed
  below."; the history page explains the *rollback* tag when it shows one; a stopped check reads "stopped early
  (after …)"; "Showing … · branch …" and the "Too large to show here" title follow their neighbours.

- **The prikk floor moves to 0.54.0 (the 0.54 re-baseline).** planeter now requires prikk **0.54.0 or later** (the container image carries it;
  `MIN_PRIKK_VERSION`, the release workflow and the Dockerfile agree). Why: 0.54.0 fixes `show <block-id>` for a block that edits a
  file three or more times, which made the change page and API answer "temporarily unavailable" for such a block (known as IS-46,
  affecting 0.3.0 and 0.4.0 against prikk 0.52.0/0.53.0), and ships `extract` with the three things planeter asked for. An older prikk
  is refused when a repository is opened, with "unsupported prikk version X; planeter requires >= 0.54.0".

- **The default size of a proposal is 100 MiB (RFC 004 part 4c).** `PRIKK_EXCHANGE_MAX_BYTES` defaults to 104857600 (was 256 MiB):
  with the measured memory model the largest accept at 256 MiB needs about 1.8 GiB of the memory budget, which only a host with about
  8.1 GiB of usable memory admits at the default budget; at 100 MiB it needs about 0.7 GiB, which a 4 GiB host admits (up to 125 MiB).
  Operators with more memory raise it. The start-up log now says, in one sentence, what the configured memory budget admits and
  whether the configured bound fits. A proposal over the bound is the usual 413; the usual cause is a file edited many times (prikk
  keeps a full copy of the file for every edit it records), and `docs/propose.md` says so.

- **The accept's memory model is measured (RFC 004 part 4b, IS-52).** A single large blob needed 7.0 × its size in the
  accept's data segment, not the 4.2 × the admission and the ceiling assumed, so a proposal carrying one file of about 22 MiB or
  more was killed at its ceiling and left the repository waiting for recovery. The cost of an accept is now
  **10 MiB + 7.0 × the artifact + 2 KiB × the object bound** (the constants, each with its measurement, are in one place,
  `cost_model` in `planeter-transport`), the ceiling is still 1.5 × that; an artifact of the largest allowed size (256 MiB) is
  accepted end to end through the real sandbox. The price is a larger share of the memory budget for every proposal: the largest
  accept now needs about 1.8 GiB of the budget (was 1.1 GiB), so the default budget admits it on a host with about 8.1 GiB or more
  of usable memory; the start-up log says whether it does. **`PRIKK_EXCHANGE_MAX_OBJECTS` now defaults to 5000** (was 20000):
  the accept's time is one disk flush per patch or blob, 15 to 50 ms on the test machine, so 20,000 of them could pass the 600 s
  deadline. The bound counts patches and blobs separately.

- **The container image is now based on Debian 13 (trixie) and is run before it is shipped (D-51).** The image used `debian:bookworm-slim` (glibc 2.36),
  but the release binary — built on a newer system — needs glibc 2.38 (amd64) or 2.39 (arm64) and could not start there (observed). The base is now
  `debian:trixie-slim` (glibc 2.41), pinned by digest. Operators who run the image see no other change; bubblewrap is 0.12 and util-linux 2.41 in it.

- **Foundations for the transport (RFC 004, part 1) — nothing is reachable from the network that was not before.**
  (1) **A test that every route authorizes (IS-14).** Every route of the web surface is registered in one table with
  its authorization class — it checks `authorize()` or is on a short list of public routes, each with a written
  reason — and a test fails the build for a route that is not in it, or that is in it but leaks. (2) **A new
  permission, `propose`** (`Action::ALL` now has ten entries): granted to `write` and above; never to an anonymous
  visitor; to any signed-in user only when a repository's new setting `proposals` is `any-authenticated` (default
  `members`). The database gets a `proposals` column on first start, safely repeatable. No page or API uses it yet.
  (3) **A lease for each repository** (reads / exports / writes) with bounded waits, and a **record of who holds an
  exclusive lease**, so a crash is visible at the next start. (4) **Only one server per database:** a second server
  on the same database file is refused at start (`<database>.lock`; see RELEASING). (5) **An artifact store and an
  export spool** (`PLANETER_ARTIFACT_DIR`, `PLANETER_SPOOL_DIR`, `PLANETER_SPOOL_BUDGET_MB`; optional, unset by
  default): content-addressed, written atomically, the spool bounded and evicting its oldest. (6) **The sandbox can
  take two optional mounts** (accepted artifacts read-only; the export spool read-write); without them the
  sandbox is byte for byte what it was.

- **The database gains the tables behind proposed changes (RFC 004 part 3a; nothing uses them yet).** Opening an existing
  database now also creates `changes`, `revisions`, `intents` and `repo_flags` (idempotent; every earlier table is
  untouched, and reopening changes nothing). Nothing writes to them until the transport's write side is built, so a
  server updated to this version behaves as before. The design note is `docs/proposals.md`. The export sandbox now mounts
  only a working directory of its own, never the whole spool (`<spool>/work/<id>`, created and removed per export;
  leftovers from a crash are cleaned when the server starts).

- **The transport's read side: advertise and fetch (RFC 004 part 2), and a graceful shutdown.** With an export spool
  configured (`PLANETER_SPOOL_DIR`), a reader of a repository can ask what it holds
  (`GET /api/v1/repos/{owner}/{name}/transport/advertise`) and fetch it as one whole, **verified** artifact
  (`…/transport/fetch?kind=archive|bundle[&ref=…]`): `200`, `304` for an unchanged state, `206`/`416` for byte ranges,
  `503 busy` with `Retry-After` when exports are at capacity, `429` past the rate limit, and named refusals (unknown ref
  or kind, a bundle of a received ref, an artifact that did not verify — never served —, an export that failed or hit its
  deadline or memory ceiling). New operator settings: `PLANETER_EXPORT_CONCURRENCY`, `PLANETER_EXPORT_LEASE_WAIT_SECS`,
  `PLANETER_EXPORT_DEADLINE_SECS`, `PLANETER_EXPORT_MEMORY_MB`, `PLANETER_TRANSPORT_RATE_PER_MIN`. Reads of a repository
  are never blocked by an export. **The server now stops gracefully on SIGTERM and SIGINT**: it finishes the requests in
  flight (at most `PLANETER_SHUTDOWN_DRAIN_SECS`, default 30), removes its lock file and exits 0; a second signal stops it at
  once. **A CI job is never allowed to propose a change.** The dependency tree gains two small crates for the signals
  (`signal-hook-registry`, `errno`; deny and audit clean; see `docs/dependency-policy.md`).

- **A cap on what the server reads from a prikk call (IS-55).** The memory ceiling bounded prikk, not the server's own buffer: a hostile archive with
  very many refs could make `archive import --format json` print a report as large as the archive. Every prikk call is now read up to a limit per
  verb (a table with its measurements, each limit at least twice the largest legitimate output measured on prikk 0.54.1) and **killed beyond it**; the
  call fails as a named error, is counted by verb and logged, and is never read as an empty or a partial report. A read is then *unavailable*, an accept
  *incomplete*, a creation refused (the repository removed whole), recovery's witness *unknown*. The start-up probe and the outbound fetch are bounded the
  same way. **Landing is observed from the newest `PLANETER_OBSERVATION_BLOCKS` blocks of each published branch (default 10,000; 100 to 100,000):** a
  proposal whose patches are all found lands; a patch not found in a log that filled the window is shown as *unknown* ("This server cannot tell whether
  this patch has been signed in"), never as held, and the proposal stays open; a landed proposal shows its patches as signed in without reading the log
  again. The counters (`output_too_large` by verb, `sightings_unavailable`) are in the retention sweep's log line and at shutdown. See `docs/proposals.md`.

- **Landing is observed from published history only (RFC 005 D-6 amended, D-40), and three small corrections.** A proposal has *landed*
  when every one of its patches is in a block of a **published** branch of the repository; `sync pending` is no longer consulted, and
  history merely **received** here (an archive import without `--adopt`) never counts — it is shown under *Details* as a sighting
  ("Also found in history received here (not verified here)"; `received_sightings` in the JSON). A patch in a published block is shown
  as signed in even if the queue still lists it. Until a key-holding action publishes history here, a proposal usually stays open; the
  documentation says so. A closed proposal now shows its reason beside the state (cut at 200 characters; the full text under *Details*).
  **Recovery no longer stops for prikk 0.54's "unreached object" warning** when it names no repair: it is a note in the plan and in the record
  of the `doctor` step, and the server recovers by itself (any other warning or error still stops it). **The server refuses to start
  with a prikk below 0.54.0**, with the pin's own sentence. The propose route's check that a declared patch is already held now reads all of a
  ref's history (prikk's own default of the newest 20 blocks missed older patches). `tokio` 1.53.1 → 1.53.3 (lock only; RUSTSEC-2026-0386).

- **Recovery follow-ups (RFC 004 part 4a).** An administrator's recovery run can now actually repair: when `doctor` lists problems
  and **every one of them names** one of the idempotent repairs (`--repair-wal-tail`, `--repair-index`,
  `--repair-pointer-index-tail`, `--repair-tails`), the run executes exactly those repairs (each step written first, with prikk's
  output), requires `doctor` to be clean afterwards, and goes on; one problem that names no repair, or any repair off the list,
  stops everyone and the repair appears only as text in the plan. Before this the repair step could not be reached (IS-51). An
  unattended run still never repairs. The process check for recovery now also finds a `prikk` that merely sits in the repository's
  directory or holds a file of its store open (not only one whose command line names it); processes it is not allowed to inspect are
  counted and stated in the plan (`processes_uninspected`), which stops an unattended run and not an administrator's. The plan's
  JSON gains `processes_uninspected` and `doctor.repair_refusal`. `docs/glossary.md` has a section of plain definitions for the
  words an operator meets (flag, lease, accept, intent, lock, recovery).

- **Recovery: a repository left unfinished by a write becomes writable again by a written, recorded procedure (RFC 004 part 4),
  and an accepted-but-unrecorded artifact is now counted (IS-50).** A repository that proposals flagged `needs_recovery` is
  recovered **by the server itself** — at start and right after the write that did not finish — only when every witness agrees:
  the flag is one of ours, the lease table has only dead holders, no process that is not the server's names the repository,
  `doctor` reports nothing, `unlock` lists only the locks an accept leaves inside the repository, and the open proposals are the
  ones the lease table accounts for. It then clears the stale locks (never on prikk's own liveness line, which is wrong inside our
  sandbox), requires a fresh `verify` to pass, removes the dead lease records and clears the flag. Anything else stays flagged for
  an administrator: `GET /api/v1/repos/{owner}/{name}/recovery` shows the plan (the flag and its cause, the holders, the processes,
  the locks, `doctor`'s verdict, what disagrees, and the exact commands); `POST` of the same path runs it (and may abandon named
  open proposals). Both need the repository-administration action and a bearer token of the `full` scope. Every run writes a
  **recovery record** (new tables `recoveries` and `recovery_steps`: who, when, each step and the text of each prikk call), each
  step before it is taken. New setting: `PLANETER_AUTOMATIC_RECOVERY` (`on` by default; `off` leaves recovery to an administrator),
  and `PLANETER_PROPOSER_QUOTA_MB`. **A quota's meaning changed:** an artifact whose declaration was refused is already accepted by
  prikk and cannot be removed, so it is now **kept and owed** — while its proposal is open its bytes count against the submitter's
  accepted bytes and the repository's retained bytes (the `intents` table gains `artifact_bytes`; existing rows read as 0); a
  corrected re-send records the revision and the bytes are counted once. The hints of three API errors are reworded (the
  `needs_recovery` hint is now two sentences) and the OpenAPI document says in plain words what `forge-approved-unsealed` means.
  Runbook: `docs/propose.md`.

### For people who use it

- **Propose: a change can be put on the forge (RFC 004 part 3b).** With `PLANETER_ARTIFACT_DIR` set (and the export spool), an
  authenticated principal who may propose (`write` and above; any signed-in reader if the repository's `proposals` setting is
  `any-authenticated`) can `POST …/transport/propose` an artifact built by `prikk sync build`: it is checked, accepted under the
  repository's write lease with an intent journaled first, and recorded as a revision of a change. **Nothing is sealed, merged or
  published: the work is held for review and no branch changes.** The request is framed (`PLANETER-PROPOSE-1`, a metadata length,
  JSON metadata, the artifact), authenticated by bearer token only, bounded before its body is read, and streamed to disk. An accept
  that does not finish (killed, past its deadline, past its memory ceiling) leaves the repository **waiting for recovery**: writes are
  refused with `needs_recovery`, reads are not affected, and the same artifact sent again resumes it once an operator has cleared the
  stale locks (automatic recovery is the next part). **A server killed in the middle of a write now flags the repository when it
  starts.** New operator settings: `PRIKK_EXCHANGE_MAX_BYTES`, `PRIKK_EXCHANGE_MAX_OBJECTS`, `PLANETER_ACCEPT_DEADLINE_SECS`,
  `PLANETER_PROPOSE_CONCURRENCY`, `PLANETER_PROPOSE_LEASE_WAIT_SECS`, `PLANETER_PROPOSAL_CAPACITY_MB`. New API error codes (see the
  OpenAPI document): `forbidden`, `length_required`, `payload_too_large`, `needs_recovery`, `quota_exceeded`, `base_unknown`,
  `declaration_misses_added`, `declared_not_held`, `no_new_content`, `unknown_change`, `change_not_open`, `not_your_change`,
  `accept_refused`, `intent_pending`, `incomplete`. The capacity ceiling now counts every artifact still retained (open changes
  and changes within their 30-day grace), and a change's current patch set keeps a declared patch that a later undeclared push
  would have dropped. Design note: `docs/propose.md`.

- **Proposals you can see, and the word "proposal" everywhere (RFC 005 part 5).** What a person puts forward for review is now a
  **proposal** in every sentence and every name a person or a program reads: the pages, the API (`proposal_id`, `created_proposal`,
  `unknown_proposal`, `proposal_not_open`, `not_your_proposal`, the quotas `open_proposals` and `revisions_per_proposal`), the messages in both
  languages, and the documentation. (*Change* keeps its glossary meaning, a recorded unit of history; the code's internal name for a
  proposal stays *change*, and nothing stored is renamed.) **This is a rename of the propose API's fields and error codes that no release
  has carried yet**, so nothing outside the repository breaks.
  New: `GET /api/v1/repos/{owner}/{name}/proposals` and `…/proposals/{id}` (anyone who may read), `POST …/proposals/{id}/close` (the
  opener, or whoever may close; bearer token; a reason is required), and `GET …/proposals/{id}/revisions/{seq}/artifact` (for whoever holds
  `review` or `merge-seal`: the accepted files byte for byte, with `Range`); the pages `/{owner}/{name}/proposals` and `/{owner}/{name}/proposals/{id}`
  (the default view is a title, who proposed it, the state, one sentence, a one-line summary and the actions you may take; everything else is
  under *Details*); the repository navigation shows *Proposals* when there are some or you may propose.
  **A proposal now lands only when the repository says so:** every one of its patches has left `sync pending` **and** is in a block `log`
  lists (a patch that merely left the pending list is not landed), observed with one `sync pending` per repository per state, never
  one call per item. **A landed or closed proposal keeps its files for 30 days** (`PLANETER_PROPOSAL_GRACE_DAYS`), after which a retention
  sweep (`PLANETER_RETENTION_SWEEP_MINUTES`, hourly, also at start) removes the files nothing else needs and never the records; the download
  then answers `410 artifact_removed` with the date. See `docs/proposals.md`.

- **Comments and review decisions (RFC 005 part 6).** People can now talk about a proposal and say what they think of a revision. **Comments**
  (Markdown, shown through the sanitizer) sit in one-level threads and may be anchored to a patch, a path and lines; they are never edited or deleted, and a maintainer
  who administers the repository can **hide** one with a reason (its text is then shown to administrators only, everyone else sees the reason) and show it again. A reviewer
  (`write` and above) records one **decision** per revision — approve or request changes — that is shown on that revision and **never carried to a later one**: a later revision shows
  "approved on revision 1" and counts it for nothing. Nobody approves their own work. The proposal page gains one **review line** (*Awaiting review*, *Approved by 2 people*,
  *Changes requested by 1 person*) and, under *Details*, the decisions, the comments and the forms; the list shows the word too. API: `POST …/comments`,
  `…/decisions`, `…/comments/{cid}/hide` and `…/unhide` (bearer tokens only), and `review` and `comments` in the proposal's detail. Limits: 20 comments and 10 decisions per person per proposal per hour
  (`PLANETER_COMMENTS_PER_HOUR`, `PLANETER_DECISIONS_PER_HOUR`). Nothing here merges or blocks anything. See `docs/proposals.md`.

- **Creating a repository — empty, or from a maintainer's archive (RFC 004 part 7).** A person can now make a repository through the pages (`/new`) or the
  API. **Empty**: one step, `POST /api/v1/repos`. **From an archive** (the file `prikk archive export` writes): two steps — upload it and see what it holds
  (the maintainer keys it lists, its branches and where each would land, whether it would pass prikk's checks), then **type the fingerprints of the keys you
  trust** (the whole public key, which the maintainer can read off their own machine; the page never fills them in). Only the keys you typed are trusted; the
  rest are explicitly left out, and their branches are kept as received copies. The repository is built in one order — name reserved, directory, `init`, trust, import,
  `verify`, you as administrator, ready — and **a failure, a timeout or a kill at any step removes it whole**; at every start the server removes (and logs) what a killed
  one left, never following a link and never outside the repository root. Your own namespace or an organization you belong to; one refusal for every other owner; quotas
  per owner (50 / 500); 10 creations an hour per person; names are lowercase and the server's own words (`new`, `api`, `login`, `static`, `import`, … derived from its routes)
  are reserved. A staged archive is kept 24 hours, at most 2 per person. The pages upload with a bounded `multipart/form-data` reader of our own (no new dependency).
  Settings: `PLANETER_IMPORT_MAX_MB`, `PLANETER_CREATE_DEADLINE_SECS`, `PLANETER_STAGE_BUDGET_MB`, `PLANETER_REPO_QUOTA_USER`, `PLANETER_REPO_QUOTA_ORG`,
  `PLANETER_CREATIONS_PER_HOUR`. Measured on prikk 0.54.1: `archive verify` holds 3.0 × the largest blob and `archive import` 6.0 ×, and **prikk bounds neither**.
  See `docs/creation.md`.

- **`planeter-client`: clone, fetch and propose from your own computer (RFC 004 part 9).** A new program, separate from the server, for a person
  with their own prikk and their own keys. `clone` downloads a repository, checks it with your prikk and shows the maintainer keys it carries
  in full; **only the keys you type are trusted**. `fetch` lands the server's newer state as received copies and never touches your branches;
  it refuses a server that shows two histories under one name. `propose` builds your work against what the server already holds and sends it as
  a proposal, then says in plain words that it is held for review and that no branch has changed. It holds no key and signs nothing, speaks
  https only (no `--insecure`, no redirects followed), takes its token from `PLANETER_TOKEN` or a private file (never the command line), and
  says each TLS failure as one sentence with the next step. Linux, macOS and Windows; English, with a Japanese draft. See `docs/client.md`.
  The server gains one read route for it, below.

- **The have-list over HTTP (RFC 004 part 8).** `GET …/transport/have?ref=heads/NAME` serves what the repository already holds of a branch (the
  `PSYNCHV1` file of `prikk sync have`, 32 bytes a patch) so that a client can build an incremental push; the advertisement offers it for each
  published branch. It is made once per state of the repository, under a read lease, checked and served from the spool; a tag and a received
  ref have none (`no_have_list`). See `docs/propose.md`.

- **The advertisement says what a client needs before it sends or fetches (RFC 004 part 10).** `GET …/transport/advertise` now carries `limits`
  (the largest artifact and the most objects a proposal may carry; `null` when proposals are off) and, per branch, `update_seq` (the tip's RefState
  sequence). `planeter-client` uses them: work over a bound is refused before any upload with the server's number in the sentence, and a fetch
  refuses a lower `update_seq`, or the same number with another state, before downloading anything. Nothing existing changed (two new fields).

- **`planeter-client` tells the truth when prikk cannot be started (RFC 004 part 11).** "prikk was not found" is said only when there is no such
  program; a prikk that is there but cannot be started (no permission, a directory, a script whose interpreter is gone, `Text file busy`) is told
  with the system's reason and the next step, and one that starts but does not say its version is told what it said. The program also passes
  `HOME` and `XDG_CONFIG_HOME` on to the prikk it starts explicitly (the same values it always inherited). The `flows` tests no longer write
  executables, and the test server closes connections gracefully; both were causes of failures under load.

- **Two badge and line texts no longer say "approved" (D-50).** The badge on a patch the server holds but a maintainer has not signed in reads
  **Held here, not signed in** (it said "Approved, awaiting signature"), its explanation says the patch is held on this server, and the line
  under a closed proposal reads **Reason: …**. Nobody approves a patch a keyless server holds; "approved" now belongs to a reviewer's decision.
  Nothing in the API changed (`forge-approved-unsealed` is still the machine value).

- **A missing file or folder is now said to be missing (IS-45).** In a repository you may read, a file or folder that
  is not there used to show "There is no repository at this address, or you do not have access to it." It now says
  **"This file or folder was not found in this repository. Check the path, or go back to the files."** with a link to
  the files. A repository that is missing, private or unreadable still gets the old sentence, and **nobody who may not
  read a repository can tell it apart from one that is not there**. **The API is unchanged**: a missing path is the
  same `404 not_found` (same headers and body) as a missing or hidden repository, and `GET …/tree` with a prefix that
  has nothing under it still answers `200` with no entries.

- **The pages use plain words (RFC 012 D-4; IS-30).** The wording follows `docs/glossary.md`, which the owner
  approved. The four trust badges: *prikk-verified* → **Verified**; *forge-approved, unsealed* → **Approved,
  awaiting signature**; *unverified* → **Verification failed**; *verify unavailable* → **Could not be checked
  now**. The repository menu: *code* → **Files**, *history* → **History**, *refs* → **Branches and tags**,
  *verify* → **Verification** (page titles follow). Every page that shows a badge has a **"What does this
  mean?"** block under its heading (a native expand/collapse control, no script) that says what the badge
  claims and what it does not; the change page also says what a *patch* and a *rollback* are. The verification
  table says **Check** instead of *Stage*, and **completed / problem found / not run (blocked by …) / stopped
  early** instead of *evaluated / failed / not_evaluated / halted*; a failed check lists what prikk found under
  **What was found**. Sign-in says **Username** and **Sign in with single sign-on**, and a failed sign-in,
  a missing page, an unreadable or too-large repository, a rejected form and each single-sign-on failure now say
  what to do next. **API:** `GET …/verify` adds `blocked_by` (the id of the blocking check) to a `not_evaluated`
  stage and omits it otherwise; every existing field, including `detail`, is unchanged; the raw route's
  too-large hint now says "ask the person who runs this server". One wording is **held**: "N of M sessions
  verified." stays as it was until prikk confirms what its `active_sessions` count means.

- **The pages look slightly different: bigger click areas, a visible focus ring, wrapping at narrow widths, dark
  form controls (RFC 012 D-2, D-3; IS-41).** Links, buttons and fields are at least 24 × 24 CSS px (rows are a few
  pixels taller); keyboard focus shows a 2 px ring in both themes; header links underline on hover and focus;
  long ids, file names and display names wrap, so **no page scrolls sideways at 320 px** (the change and history
  pages did, even at desktop width for a change id); form controls follow the dark theme (`color-scheme`) and
  have a visible border; a forced-colours (high-contrast) block keeps badges, borders and the focus ring
  distinguishable; layout uses logical CSS properties (a right-to-left language will mirror). No page structure,
  wording or API changed. `docs/accessibility.md` now states the border rule and what is tested automatically
  (a new stylesheet test) and what was measured.

- **Pages have a proper structure for keyboards and screen readers (RFC 012 D-2, D-5; IS-41, IS-30).** Every
  page now starts with a **"Skip to content"** link, and has a header, a main area and a **footer**
  (the product name and version) as landmarks; the repository menu is a named navigation block. Every page has
  one top-level heading (the file and folder pages and the refs page had none or two), the headings of a
  README or other Markdown file are shown one level lower than before, tables have captions and header cells,
  the folder/file icons (📁 📄) are replaced by the word "folder" in the size column, and the history rows are
  linked by the change's first message line (the short id stays beside it) instead of by a bare id. The "raw"
  link now reads "Download *file name*". Page **titles** follow one pattern (`page · context · planeter`), long
  ids are shortened to 12 characters, and the busy page, the unavailable page and a missing page no longer
  share one title; **a busy server now has its own page** ("The server is busy"), still with `Retry-After`.
  **Sign-in:** a failed sign-in is announced as an alert tied to the form, and **a locked-out account now says
  "Too many sign-in attempts. Wait a few minutes and try again."** (status 429, unchanged) — the same for a
  name that does not exist, so it tells no one which names do. **The home page's address field has a visible
  label, and a bad address in `/go` now shows the home page again with the error beside the field (status
  400)** instead of silently redirecting home. **The signed-in header shows your display name** with the
  account id beside it (the id alone when there is no name). The words are in the catalog; the API is
  unchanged. `docs/accessibility.md` is a first draft of the accessibility statement (no claim of conformance).

- **Every word the UI and the API's error bodies say now comes from a message catalog; pages that were bare
  strings are pages; sizes show KiB/MiB (RFC 012 D-3, D-5; IS-27).** There is still one language (English),
  and the pages say what they said, with these exceptions: sizes read `2.0 KiB` / `5.0 MiB` instead of raw
  bytes (`223 B` below 1 KiB is unchanged); `patch(es)` and `session(s)` become `1 patch` / `2 patches` and
  `1 of 1 session verified` / `1 of 2 sessions verified`. The server now **negotiates a language**: a
  `planeter_lang` cookie (a language code only; it is read but nothing sets it until a second language
  ships) beats `Accept-Language`, which beats English; `<html lang>` and `dir` follow it, and every HTML
  page and every API error carries `Vary: Accept-Language` and `Content-Language` (a caching proxy must
  honour `Vary`, as it must for the existing `Cookie` and `Authorization`). The API's error `message` and
  `hint` follow the same negotiation; `code`, status and shape never change, and the OpenAPI document stays
  English (it says so). **The eleven responses that used to be a bare string** (a failed form check,
  an incomplete form, a missing address on `/go`, and the single-sign-on errors) are now pages with a
  heading, one sentence and one link back, **with the same status codes**; the single-sign-on provider's
  own error text is no longer shown (it is logged). English API bodies are byte-for-byte unchanged.

- **A repository whose verification fails is now shown as unverified, with the failed conditions, instead of
  as "temporarily unavailable" (IS-39).** `prikk verify` exits 1 and prints the failing report when a
  repository does not verify; planeter used to treat every non-zero exit as an outage, so the verify page
  and the repository badge said the repository "could not be read right now" (and the API answered `503
  unavailable`). They now show the verdict: the verify page and `GET …/verify` answer `200` with the
  failed conditions and stages (`ok: false` in the API), and the repository and history badges say
  `unverified`. Only a report in which every stage ran to an outcome is read this way: a run that stopped
  for lack of memory (the per-read memory ceiling), was cut short, timed out or printed nothing usable is
  still an error, never a verdict. A page whose own content cannot be read (damaged history or file
  objects) is still `503`; no page ever says "verified" unless prikk's verdict is ok and every stage was
  evaluated. A repository with a damaged ref pointer index (stages blocked behind a failed `refs` stage) is
  likewise shown as unverified now, not as unavailable. No wording changed.

- **A Japanese draft and a language switcher (RFC 012 D-3; IS-27) — Japanese is not shipped yet.** The footer of every
  page, the sign-in page included, now has a **language switcher**: a button for each available language, written in
  its own language (English, 日本語), the current one marked; choosing one remembers it in a cookie
  (`planeter_lang`, a language code only) and returns to the same page; no script. The Japanese catalog is a **draft
  for its two reviewers** (the owner and a colleague) and is offered **only** when the operator sets
  `PLANETER_PREVIEW_LANGUAGES=ja` (off by default, logged at start); without it Japanese is not offered and the
  switcher shows English only. English wording is unchanged. The Japanese typography uses system fonts only. New
  checks cover Japanese (completeness, placeholders, retired and forbidden terms, the glossary's Japanese tables,
  every page state), and a test pins that a language not signed off is not shipped.

### Under the hood

- **The release is built with Rust 1.99.1.** The one compiler of CI and release moved from 1.99.0 to 1.99.1, a patch release that fixes a miscompilation of FFI `bool` return values on x86_64. The minimum supported compiler is unchanged (1.88.0).

- **OIDC sign-in verifies ID tokens with `aws-lc-rs` instead of the RustCrypto crates (D-50).** No behaviour changes: the same 30 cases (six algorithms valid, tampered in
  payload and in signature; a key of the wrong kind; HS*, PS* and `none` refused; wrong audience; expired) give the same answers on both backends. The two advisories that
  came with the RustCrypto backend (RUSTSEC-2023-0071 `rsa`, RUSTSEC-2026-0387 `crypto-bigint`) are gone because the crates are, not because they are ignored:
  `cargo deny` and `cargo audit` pass with no ignore at all. The price is a C library (`aws-lc-sys`) in the server binary, about 2 MB more, and a longer clean build.
  Building from source needs `cmake` and a C compiler on the build host (Linux x86_64 and aarch64 were measured).

- **prikk 0.55.0 re-baseline (the floor stays 0.54.0).** Nothing in 0.55.0 is required, so the floor does not move. Re-validated on 0.55.0: the suite (one test drifts, by design: see
  the `extract` entry below), the cost table's seven read verbs and `extract` (no ceiling tripped; memory figures moved by at most 1 MiB), and `sync accept`, which is about
  2.6 to 3.8 times faster for artifacts of many small patches and unchanged in memory. No default (object bound, deadline, ceilings) is changed by this release.

- **The `extract` driver knows prikk 0.55.0's two refusals.** `claim-parent-not-sealed` (a claim whose parent is accepted but not sealed yet; 0.54.x said
  `damaged-repository`) is its own outcome, `ClaimParentNotSealed`, with prikk's text kept verbatim; `destination-inside-repository` is a named driver bug
  (the driver never passes such a destination). The list of ids is 15; the floor stays 0.54.0, so the 0.54.x mapping stays. See `docs/extract.md`.

- **The `extract` driver and the `verify` line of prikk 0.54 (no page, no API yet).** planeter can now ask prikk for the files of a
  point of history (`prikk extract`) into a working directory it makes itself, outside the repository, and removes afterwards:
  prikk 0.54 does not refuse a destination inside the repository, so the driver never takes one from a caller. The extracted tree is
  treated as untrusted and is never read by the driver. prikk's `refusal-v1` document (13 ids) and `extract-report-v1` are read
  strictly; a claim whose parent is still pending is not reported as damage. `verify` now sees prikk's new `unreached objects`
  line and array (a warning, recorded and not shown). The memory cost of `extract` is measured and admitted like a read (about
  twice the largest file, up to 8.6 × for a file edited many times; admitted at 9 × the extraction bound + 8 MiB). See `docs/extract.md`.

- **The container image can no longer be shipped dead (D-51).** The release workflow now loads the image it built, runs it (`planeter`, `prikk`,
  `bwrap`, `prlimit`) and checks the release binary's glibc needs against the image's, in every mode, before anything is pushed or attested; a
  new check (`tools/glibc-check`) and `planeter-pin-check` enforce it.

- **The pushed image is checked to be the image that was run (D-51).** After each architecture's image is pushed, the release workflow reads the
  registry's own index, takes the `linux/<arch>` manifest and requires its config digest to equal the id of the image that was run; a mismatch
  fails the job before the digest is handed on. A new tool (`tools/image-identity`) does the reading and `planeter-pin-check` requires the step.

- **The Japanese draft is consistent with itself (D-50).** `管理者` now means only the administrator of a repository (the person who runs the
  server is `このサーバーを運用している人`), one word per kind of check, `ドキュメント` throughout. Still a draft; still not shipped.

## [0.4.0] — 2026-10-19 — the read-path resource model: memory-weighted admission, a per-call ceiling, children that die with the server

### Upgrading from 0.3.0

1. **`prlimit` (util-linux) is now a required program**, and planeter **refuses to start** without it (the
   container image has it). `timeout` (coreutils) is **no longer used**.
2. **New variable `PLANETER_PRIKK_MEMORY_BUDGET_MB`** (MiB): the memory budget of reads. Unset, it is a
   quarter of the memory the process may use (its cgroup limit, else physical memory), **at least 256 MiB and
   at most 8 GiB**; a value you set is never capped. The budget is split in a small light pool and a heavy
   pool; size it so that 7/8 of it is at least 4.1 × the largest repository you expect to `verify`
   (`docs/RELEASING.md`). The start-up log states the budget, its source and both pool sizes.
3. **Reads can now be answered `503 busy`** (no budget or slot within the bounded wait) **or `422 too_large`**
   (new error code: the read can never fit its pool of the budget, or the file is above its bound).
4. **`GET …/file` refuses files above 4 MiB** with `422 too_large`; **the raw route keeps its 25 MiB cap**
   (above it, `422 too_large` instead of `503 unavailable`).
5. **A killed server no longer leaves its prikk processes running** (`bwrap` is the server's direct child and
   dies with it).
6. **The sandbox wall-time bound is now a `SIGKILL` at the deadline** (no SIGTERM grace); the answer is the
   same `503`.

### Changes

- **Reads are admitted by estimated memory; `too_large`; `file` above 4 MiB is refused (RFC 011 D-1…D-4,
  D-6; IS-36). New variable, new error code, behaviour changes.** The prikk gate used to bound only the
  *number* of prikk processes, while a read's memory follows the repository's size (eight concurrent
  `verify` calls on a 1 GiB repository held 16 GB). It now also holds a **memory budget**:
  `PLANETER_PRIKK_MEMORY_BUDGET_MB` (MiB; default a quarter of the memory the process may use — its cgroup
  limit or physical memory — **at least 256 MiB and at most 8 GiB**; a value you set is never capped; the
  start-up log states the budget and its source). Each read is costed from the repository's store size and
  the verb, must fit **its pool of the budget** and a slot within the existing bounded wait, and runs under
  a memory ceiling of 1.5 × its cost (never above the budget). **The budget is split in two pools:** a
  small **light pool** (an eighth of the budget, at least 64 MiB, at most half of it) that only the
  cheapest reads draw from (`log`, refs, a small `show`; costs up to 32 MiB), and a **heavy pool** (the
  rest) for every other read — so a cheap read is never queued behind a large one that is waiting for
  memory; the start-up log states both sizes. **Answers:** a read that cannot fit its own pool (for a heavy
  read, the heavy pool: 7/8 of the budget) is **`422 too_large`**
  (new code: message "This is too large to serve here."; the UI shows the same, plainly); a wait that ends
  is `503 busy` as before; a call that hits its ceiling is `503 unavailable` and logs one line. Size your
  budget so that 7/8 of it is at least 4.1 × the largest repository you expect to `verify`. **The API's
  `file` view is now bounded at 4 MiB** and refuses a larger file with `422 too_large` (it had no bound
  before); **the raw route keeps its 25 MiB cap** (above it: `422 too_large` instead of `503
  unavailable`, with the hint "This server does not serve files that large; ask the operator."; the
  `file` and budget refusals keep "Download it from the content origin, or ask the operator to raise the
  read memory budget."). `raw` and the repository's page no longer report a **timeout as "not found"**: only a missing path is `404`. The repository page's `verify`
  badge is admitted separately, so a repository whose `verify` does not fit the budget still gets its page
  ("verify unavailable"). A repository whose store cannot be measured is `503` with a log line.
  The OpenAPI document gains the `422` response on every read operation.

- **A killed server no longer leaves its children running; `prlimit` is a new runtime prerequisite and
  `timeout` no longer is (RFC 011 D-2, D-5; IS-37).** Every prikk call now runs as `bwrap` directly under
  the server (the `timeout` hop is gone), so `--die-with-parent` ties the whole sandbox to the server: a
  `SIGKILL` of planeter removes `bwrap` and prikk within milliseconds, where before they ran to the end of
  the call (up to the 120 s bound). The wall-time bound is now kept by the server (`SIGKILL` at the
  deadline, same `503`; no SIGTERM grace). **New prerequisite:** `prlimit` (util-linux; in the container
  image and on every mainstream distribution) is checked at start and a missing one **refuses to start**
  with a message naming it. The mechanism for a per-call memory ceiling (`prlimit --data=<N> --`) and its
  honest error — a call that hits it is a `503 unavailable` that logs one line naming the verb and the
  ceiling, never a verification result — are the basis of the per-read ceiling described in the entry
  above. The image build now fails if `prlimit` is missing.

## [0.3.0] — 2026-10-17 — safe by default: non-blocking sign-in, a real API contract, isolated raw content

**Upgrading from 0.2.0**

- Needs **prikk ≥ 0.52.0** (the container image bakes 0.52.0; it baked 0.46.0).
- The declared minimum compiler rises from 1.85 to **1.88** (`cargo install planeter` on an older one is now refused up front).
- A non-loopback bind now needs a **distinct content host**: `PLANETER_CONTENT_ORIGIN` must name a different host from the application's, or planeter refuses to start (on a loopback bind it warns).
- An **unknown command-line argument exits 2** instead of starting the server (`--version`/`-V` and `--help`/`-h` are new).
- **API errors are JSON** (`{"code","message","hint"}`, were empty bodies), and ETags change once.
- File `content` is **`kind`-tagged** (`{"kind":"text","text":…}`), and a **missing file is `404`** (was `200`).
- New **caching and browser-policy headers** on every response (`Cache-Control`, `Vary`, `Permissions-Policy`, and HSTS behind trusted proxies).
- New variables: `PLANETER_AUTH_CONCURRENCY` and `PLANETER_AUTH_QUEUE_WAIT_SECS` (sign-in), and `PLANETER_PRIKK_CONCURRENCY` and `PLANETER_PRIKK_QUEUE_WAIT_SECS` (read path); defaults need no action.

- **The declared minimum compiler is now true and checked (IS-32). The minimum rises from 1.85 to
  1.88.** `rust-version` was `1.85`, but the code uses let-chains, which need Rust 1.88; nothing built on
  1.85 and no gate noticed, so `cargo install planeter` on an older compiler failed with a compiler error
  instead of a clear message. `rust-version` is now `1.88.0`, the lowest compiler that builds the
  workspace (measured), and a new CI job `msrv` runs `cargo check --workspace --locked` on exactly that
  version. `pin-check` fails if that job's compiler and `rust-version` differ. The release itself is still
  built with 1.99.0.

- **API contract refinements (IS-33). Breaking for any client of 0.2.0's file endpoint.**
  `GET …/file` now serializes `content` as an object tagged by `kind`: `{"kind":"text","text":…}`,
  `{"kind":"binary","blob_id":…,"size":…}`, `{"kind":"opaque","size":…}` (it was serde's
  `{"Text":…}` / `{"Binary":{…}}` / `"NotFound"`). **A path that is not in a readable repository is now
  `404 not_found`** (it was `200` with a "not found" content value). The raw route, asked on any host but
  the content origin's, answers `404` with the new code `raw_elsewhere` (it was the generic `not_found`,
  whose hint sent callers looking at the wrong thing); the OpenAPI document names the content origin in a
  `servers` entry on the raw operation. A wrong method is `405` `method_not_allowed` with `Allow: GET`
  (it was `invalid_request`). A view that cannot be serialized is a `500 internal`, no longer an ETag over
  `null`. The web pages are unchanged.

- **Raw content is gated by host, and isolation is enforced at start-up (IS-16; RFC 003 D-4).
  Breaking.** The raw route (`/api/v1/repos/{owner}/{name}/raw`) now answers only on the content
  origin's host; on any other host it is `404` `raw_elsewhere` (see the API contract entry). The effective host is
  `Host`, or the last `X-Forwarded-Host` only from a peer in `PLANETER_TRUSTED_PROXIES`. A different port
  on the same host is *not* a distinct origin. **A non-loopback bind whose content origin has the
  application's host (the default) now refuses to start**, with a message naming
  `PLANETER_CONTENT_ORIGIN`; on a loopback bind one warning is logged and nothing else changes. There is
  no override variable. A deployment that proxies a second host name to the same planeter and sets
  `PLANETER_CONTENT_ORIGIN` to it keeps working. `planeter --help` is now the one list of environment
  variables (the copy in `main.rs`'s header is gone, and a test keeps `--help` and the code in step).
  A `PLANETER_CONTENT_ORIGIN` without a host (not `scheme://host[:port]`) is refused at start.

- **A real API contract and safe cache headers (IS-28, IS-29; RFC 003 D-2, STD-3).** **Behaviour
  change: API error responses now carry a JSON body** `{"code", "message", "hint"}` with
  `Content-Type: application/json` (they were empty). Codes: `not_found` (a repository that is absent and
  one the caller may not see are byte-identical), `unavailable`, `busy` (with `Retry-After`),
  `invalid_request` (a malformed query; was an unstructured `400`), `method_not_allowed` (`405` with
  `Allow: GET`), `raw_elsewhere` (the raw route asked on a host other than the content origin's) and `internal`. Status
  codes are unchanged, and the one change to a success body is the file endpoint's `content` shape (see "API contract refinements" above). `GET /api/v1/openapi.json` is now a complete OpenAPI 3.0.3
  document (parameters, responses, schemas, security, the package version); `ETag` values are now a
  specified hash of the canonical JSON and **change once on upgrade**, then stay stable across restarts,
  releases of the compiler and key order. **Caching change:** every dynamic response is
  `Cache-Control: private, no-cache` with `Vary: Cookie, Authorization` (sign-in, sign-out and any
  response that sets a cookie: `no-store`); the stylesheet is `public, max-age=3600`; every response
  carries `Permissions-Policy: camera=(), microphone=(), geolocation=(), payment=(), usb=()`; with
  `PLANETER_TRUSTED_PROXIES` set (the app declared to sit behind TLS) responses also carry
  `Strict-Transport-Security: max-age=15552000` (no `includeSubDomains`, no `preload`). Unknown `/api/`
  paths now answer with the JSON `not_found`; other unknown paths are unchanged.

- **Sign-in work off the async workers, and constant-work sign-in (IS-24, IS-31).** Password
  verification, token and session checks, session writes and the SSO hand-shake now run on the blocking
  pool, so a sign-in flood can no longer stall the server. Password verification is bounded by its own
  gate: `PLANETER_AUTH_CONCURRENCY` (default `min(CPUs, 4)`) and `PLANETER_AUTH_QUEUE_WAIT_SECS`
  (default 5), past which the sign-in is refused with `503` and `Retry-After`. **Behaviour change
  (security fix):** sign-in for an unknown account (or one without a password) now takes as long as for a
  wrong password; before, it returned immediately, which let a client tell whether an account exists by
  timing. This weakness was present in 0.2.0.

- **One compiler, named runners, and a release dry run (RFC 010 D-5, IS-26).** CI and the manual
  supply-chain checkpoint now install the same pinned Rust toolchain (1.99.0 with rustfmt and clippy)
  that the release builds with; every workflow names its runner image (`ubuntu-24.04`) instead of
  `ubuntu-latest`. `pin-check` fails on a second toolchain version and on a `*-latest` runner. The
  release workflow can be dispatched as a dry run that builds everything and publishes nothing. The
  release `gates` job now installs rustfmt and clippy for the pinned toolchain (the action installs a
  minimal profile; a real tag would have failed `cargo fmt`).

- **Read-path concurrency (IS-4, RFC 003 D-8): an unauthenticated denial of service closed.** Every
  prikk call from the browse UI and the read API now runs on the blocking pool (`spawn_blocking`) behind
  one process-wide gate, so slow repositories no longer pin the async workers and stall sign-in and every
  other route. New `PLANETER_PRIKK_CONCURRENCY` (default `min(CPUs, 8)`) caps concurrent prikk
  subprocesses; `PLANETER_PRIKK_QUEUE_WAIT_SECS` (default 10) bounds the wait, past which the request
  is refused with `503` and `Retry-After` (existence-neutral, counted). A page's several prikk calls share
  one slot. No route, body, authorization or sandbox change.

- **`planeter --version` / `-V` and `--help` / `-h` (RFC 010 D-6, IS-1).** `--version` prints three lines
  (`planeter X.Y.Z`, `commit <sha or unknown>`, `prikk-floor X.Y.Z`) and exits 0 **without reading
  configuration or starting the server**; release builds report the tag's commit and `build-info.txt`
  carries the same lines. **Behaviour change:** any other argument is now refused with a one-line error,
  the usage and **exit 2**; before, an unrecognised argument started the server. A script that passed an
  argument and relied on the server starting must drop it.

- **Maintenance gates (RFC 010):** `tools/floor-check` (the three prikk floors must agree) and
  `tools/pin-check` (every action by commit SHA, base image by digest, toolchain by version) run in CI and
  in the release gates; a manual-only `supply-chain.yml` workflow records a deny/audit checkpoint. The
  build chain is pinned: actions by commit SHA with the tag in a comment, `debian:bookworm-slim` by digest,
  Rust 1.99.0 explicit in the release workflow. No product behaviour changes.
- **Security hygiene:** `ammonia` 4.1.4 → 4.2.3 and `yoke-derive` 0.8.3 → 0.8.4 (lock-only), clearing
  RUSTSEC-2021-0157 / -0158 and a yanked crate; the sanitizer's behaviour is pinned by regression tests.

- **prikk floor → 0.52.0** (the tested version): the PK-30 fix, the accept size bound, crash-state
  recovery, dependency-ordered `bundle import` / `sync accept` writes. The container image bakes
  prikk 0.52.0 (it baked 0.46.0). Requires **prikk ≥ 0.52.0**.
- The driver passes `bundle import --input <file>` (it passed the path positionally).
- `trust maintainer check` answers "not trusted" with exit 1 on prikk 0.52.0; the driver reads that as
  the answer when the `trust-check-v1` document says so, and still treats every other non-zero exit as
  a failure.
- The sandbox profile can carry prikk's incoming-artifact bounds (`PRIKK_EXCHANGE_MAX_BYTES`,
  `PRIKK_EXCHANGE_MAX_OBJECTS`, `PRIKK_BUNDLE_MAX_BYTES`, `PRIKK_BUNDLE_MAX_OBJECTS`); none is set yet.

- **Security hygiene: `ammonia` 4.2.3 → 4.2.4 (lock-only), RUSTSEC-2026-0373 (IS-38).** The advisory, published
  2026-10-16, is a missing case-insensitive match for the CSS `url(` function; it affects an `ammonia` builder
  configured to allow inline `style` with `filter_style_properties` and a restricted `url_schemes`. planeter
  calls `ammonia::clean` with the default configuration (which drops `style` entirely), so it was **not
  reachable** here; the lock is updated so the supply-chain gates stay green. No manifest change; sanitizer
  behaviour is pinned by new regression tests.

## [0.2.0] — the auth increment: trusted proxies, per-IP throttle, SSO

Shipped during the M2 hold (clone/push waits for prikk RFC 155 then 154, after prikk 0.49.0), after a
full documentation audit. Runtime prerequisites: prikk ≥ 0.46.0, bubblewrap, and `curl` if SSO is
enabled (the container image bundles all three).

- **Trusted reverse proxies** (`PLANETER_TRUSTED_PROXIES`): client IPs from `X-Forwarded-For` only
  behind declared proxies; a non-loopback bind is refused without them (planeter speaks plain HTTP
  behind TLS termination).
- **Per-client-IP login throttle** (20 failures across any accounts → 15-minute lock) alongside the
  per-account one.
- **SSO via OpenID Connect** (`PLANETER_OIDC_*`): authorization-code flow with PKCE, ID tokens verified
  against the provider's JWKS; provider traffic through the egress guard and a confined `curl` (new
  runtime prerequisite). Accounts are linked to `(issuer, subject)` administratively — no
  auto-provisioning.
- **Documentation**: the README describes the shipped product and how to install, run and deploy it;
  RFCs 001–003 are recorded as done; threat model v0.3 (OIDC status, residual-risk ids RR-10/RR-11);
  rustdoc builds warning-free.

## [0.1.1] — read side: browse UI, sign-in, egress guard

Work during the M2 hold (clone/push waits for prikk 0.48.0+).

- **Browse web UI**: repository home (directory listing, sanitized README, prikk-verified badge), tree,
  file (Markdown sanitized, text escaped, binary via the isolated content origin), history, change,
  refs, verify — the same read service and authorization gate as the API.
- **Sign-in / sign-out** with `HttpOnly`/`SameSite=Strict`/`Secure` session cookies, CSRF protection on
  every POST, and a per-account login throttle (5 failures → 15-minute lock). No MFA yet.
- **Egress guard**: the SSRF filter every outbound feature will route through (no callers yet).
- Threat model v0.2 records the implementation status of the auth, rendering and egress controls.

## [0.1.0] — M1: host + browse + auth

The first usable hosted forge over prikk (ROADMAP milestone M1 = A0 + RFC 002 + RFC 003).

### Hosting (RFC 001)
- Create and serve prikk repositories, laid out on disk by a stable opaque id so rename/transfer never
  moves bytes. Every prikk invocation runs in a **bubblewrap sandbox** (repo-dir-only writes, no
  network, wall-time bound, no operator keys).
- **Keyless forge:** planeter holds no history-signing key. The `forge-seal` cargo feature is reserved
  and off; CI proves no forge-signer symbol exists in the default build (ENF-2).
- Requires **prikk ≥ 0.46.0** (the version pin refuses older binaries).

### Authorization & authentication (RFC 002)
- A single pure, default-deny `authorize()`: visibility (public / internal / private), per-repo roles
  (read ⊂ write ⊂ maintain ⊂ admin) via direct, team, and org grants, credential scopes
  (`user-permissions ∩ scope`), protected refs, and no existence leak for hidden repositories.
- Local passwords hashed with **Argon2id**; scoped access tokens (SHA-256, constant-time compare);
  **ed25519** SSH public keys (fingerprints identical to `ssh-keygen -lf`). OIDC/SSO is a seam for a
  later release.
- Persistent **SQLite** for every store (`PLANETER_DB`).

### Browse (RFC 003)
- A GET read API (OpenAPI-described; `ETag`/`304`; bounded pages) over the honest view-models:
  history, change, file, **directory listing** (`prikk tree`), **raw file download** (`prikk cat`),
  refs, and verify status. Approved-but-unsealed changes are never shown as prikk-verified.
- Rendering safety: a strict HTML/Markdown sanitizer, a strict CSP, and raw bytes served only as
  inert downloads from an isolated content origin.

### Not in this release
- Clone/push (M2), review/merge (M3), CI (M4), packages (M5); blame/annotate (awaiting a prikk verb).
