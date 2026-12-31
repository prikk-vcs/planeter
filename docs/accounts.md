# Accounts: who has one, how they sign in, and what the person who runs the server can do about it (RFC 014, step 1)

An **account** is a person's place on a planeter server. This page says what an account is, what the person who runs the server (the **operator**) can do with accounts and tokens today, how a sign-in provider fits in, and, for a person who has an account, how to get a token and what it lets them do. It is written for two readers, in this order: the operator, then the person with an account. The decisions are in `rfcs/accepted/014-accounts-and-sign-in.md` (and its Amendment 1); what the sign-in provider told us is in `docs/src/planeter-idp-ledger.md` (rows ID-1 to ID-10); the facts about maintainer keys are in [`keys.md`](keys.md). Everything below is what is built. What is not built is in one paragraph at the end ("What is not here yet"), and nothing else on this page promises it.

**Every sentence in quotation marks or in a table below is the program's own sentence**, copied from its English message catalog and checked word for word by a test (`crates/planeter-web/tests/accounts_doc.rs`), so that this page cannot drift from what the commands print. A `{word}` in braces is filled in by the program when it speaks (`{handle}` is the account's handle, `{repo}` is `OWNER/NAME`, and so on).

planeter is a **relying party**: it asks a sign-in provider who a person is, and it is not one. It has no second factor, no email, no "forgot password" page, no password reset by mail and no account recovery flow. A person who cannot sign in is helped by the provider (when they sign in through it) or by the operator (when they have a local password).

## What an account is

* **A handle.** The account's identity and its namespace (`/alice/forge`). Lowercase ASCII letters, digits, `-`, `_` and `.`; it starts with a letter or digit; 1 to 39 characters; no `..` and no `.` at the end; not one of the words the server uses for its own pages; unique **without regard to case**, among accounts, organizations and repository owners together. **A handle is never changed and never reused**, even after the account is disabled (a handle someone else could take over would let them be mistaken for the person who had it).
* **A display name.** Text, 1 to 100 characters, shown beside the handle. It cannot hold a character that cannot be shown, such as a line break.
* **How it signs in.** A **local password**, a **linked identity at the sign-in provider**, or both. An account made without a password signs in only through a linked identity.
* **A state.** Active, or disabled (below).

**No email address is used to find, link or merge anyone.** An identity at the provider is linked to an account by the pair *(issuer, subject)*: the provider's address and the provider's own stable identifier for the person, and by nothing else. (An address a person can claim is exactly how accounts get taken over.)

**A handle is one name in one namespace (0.17.0).** An organization, a team or a repository owner cannot take a name that an account holds, whatever its case, and an account cannot take a name that one of them holds: **no two of the four tables (accounts, organizations' roles, teams, repository owners) hold the same lower-case form for different principals.** A principal is `(kind, spelling)`: an account is `('user', its handle)`, a role or a team is `('org', its spelling)`, a repository's owner is `(its kind, its spelling)`; one organization named by many rows is one principal, and **a repository owned by a person is the account's own** (an owner of kind `user` *is* the account whose handle is exactly that), so a person may place a repository under their own name. **Each writer checks the other tables in its own transaction** (the four writers: the account's creation, a repository's reservation, a team's creation and an organization's role) and answers a taken name with the sentence in the table below (*The handle {handle} is already in use…*) where a person or an operator can reach it. **Today a person or an operator reaches the account's creation** (refused when another principal holds the key); **a repository's reservation passes**, because an owner is always an account; **organizations have no lifecycle yet, so no page or command writes a role or a team**, and the store's refusal for those is tested and not reachable. **The lower-case form is stored** (`accounts.handle_key`, and since schema version 2 `org_roles.org_key`, `teams.org_key` and `repositories.owner_key`, each made by one function, `handle_key`; the database has no SQL fold left), and each question is answered from an index. A file that already held two principals under one key (made before the rule) is **kept as it is**: they keep working, nothing is renamed, and the next paragraph's command lists them.

Handles made before this rule existed keep working as they are. Two older handles that differ only by case (`Alice` and `alice`) are **reported, never renamed**: `planeter operator account list --check` lists them (below). **`account` is a word of the server** (the pages of a person's own account are under it), like `login` and `new`: a new handle `account` is refused, and an account that already has it keeps working, is **not renamed**, and is reported by the same command.

## For the person who runs the server

### How the commands are run

```
planeter operator account create|set-password|disable|enable|link-oidc|unlink-oidc|grant|revoke|list|show …
planeter operator token create|list|revoke …
```

Every command also takes `--lang en|ja` (the language of what it says; without it, the one `LC_ALL`, `LC_MESSAGES` or `LANG` names, else English).

* **They run beside a running server.** An account is a row of the server's database, not a repository, so **you do not stop the server** (`planeter operator key add` is different: it does, [`keys.md`](keys.md)). The server looks at accounts, sign-ins and tokens at every request, so what a command does is seen on the very next one. If the database stays busy for more than 5 seconds because another process is writing, the command says so and changes nothing; run it again.
* **They read `PLANETER_DB`** (the server's database, which must exist: start the server once first) and, for `link-oidc` and `unlink-oidc`, **`PLANETER_OIDC_ISSUER`**, to check that the identity names the provider this server is set up for. **`PLANETER_LOCAL_PASSWORDS`**, only to say, after a password was set, that password sign-in is off on this server (below). They read no other setting, and never the provider's client secret. Set them as the server's own settings are set.
* **A refusal changes nothing.** Each command is one step (one database transaction), so a change is never left half done.
* **Each success says what it did in the sentence the account's holder will see in their own log** (the account log, below), and then one line of what it means.
* **Exit codes.** `0` done. `1` refused, and nothing was changed (the account or the repository does not exist, the account is in the wrong state, a rule of the command). `2` the command line is not understood, a value is malformed, or no terminal is there to type a password on. `5` local files or the database (no database at `PLANETER_DB`; it cannot be opened; it stayed busy). **`3` and `4` are not used** (they are `key add`'s): `3` means "the server is running", and these commands do not need the server stopped; `4` means "something was changed and not finished", and each act here is one step, so a change is never left half done.

The help of each family is `planeter operator account --help` and `planeter operator token --help`. A command line that is not understood says "This command line is not understood. Run planeter operator account --help to see what it takes." (exit 2), and, for a token command, "This command line is not understood. Run planeter operator token --help to see what it takes."

### The commands, with an example of each

The examples were run against a scratch database; an output line that depends on the account or the day (a date, an id) will differ in yours.

**`account create HANDLE --name TEXT [--password-prompt | --password-fd N]`** makes an account. Without a password option the account has no password and signs in only through a linked identity.

```
$ planeter operator account create alice --name "Alice Example"
The account was created by this server's operator.
alice (Alice Example) has no password: it can sign in only through a linked identity.
```

With a password option the account is made with a password (see "Passwords", below); the line then says "{handle} ({name}) has a password."

**`account set-password HANDLE [--password-fd N]`** sets the account's password (it can be the first). It signs the account out everywhere; its tokens are not touched.

```
$ planeter operator account set-password alice --password-fd 3 3<password-file
A password was set by this server's operator.
It was signed out everywhere; its tokens are not touched.
```

**`account disable HANDLE --reason TEXT`** and **`account enable HANDLE`** (below, "Disable, never delete").

```
$ planeter operator account disable bob --reason "left the team"
The account was disabled by this server's operator: left the team
It was signed out everywhere at once and its tokens are refused. Nothing of the account was deleted: its repositories, proposals and comments stay.

$ planeter operator account enable bob
The account was enabled by this server's operator.
Its tokens work again until they expire. The sign-ins that ended do not return.
```

**`account link-oidc HANDLE --issuer URL --subject TEXT`** links the account to one identity at the provider this server is set up for; **`account unlink-oidc`** takes the same words and removes the link. The issuer must be the value of `PLANETER_OIDC_ISSUER`. An identity is linked to at most one account, and is never moved from another (unlink it there first).

```
$ planeter operator account link-oidc alice --issuer https://idp.example --subject 3f0c…
An identity at idp.example was linked to the account by this server's operator.
alice can now sign in through that provider.
```

**`account grant OWNER/NAME HANDLE --role read|write|maintain|admin`** gives the account exactly one role on a repository, and prints the display name it granted to, so that a mistyped handle is seen at once. **`account revoke OWNER/NAME HANDLE [--allow-no-admin]`** takes away the role the account has **of its own** on the repository. A repository's owner stays its administrator whatever grants are taken away, and the owner and an organization's administrators count when the "last administrator" is judged: the last one stays unless `--allow-no-admin` is given.

```
$ planeter operator account grant alice/forge bob --role read
The role "read" on alice/forge was given by this server's operator.
Bob B (bob) was given read on alice/forge: look at the repository and clone it
```

**`account list [--check]`** prints the accounts sorted by handle, never a hash or a secret. With `--check` it prints, instead, the handles that differ only by case, **the keys that more than one account, organization or repository owner hold (0.17.0)** and the handles that are words of the server (`account`, `login`, …): all are reported and never renamed. The second state is read and never written; it has its own sentence, *These handles are held by more than one account, organization or repository owner, and are the same when case is ignored. They keep working and were not renamed:*, then one line per key, `KEY: TABLE.COLUMN=SPELLING, …` (a repository's owner carries its kind in brackets: `repositories.owner[org]=ALICE`). **The server's start says it too**, in one line on its error stream (English only): `planeter: accounts: {n} handle key(s) are held by more than one account, organization or repository owner (the same when case is ignored); they keep working and are not renamed; `planeter operator account list --check` lists them`.

```
$ planeter operator account list
HANDLE | NAME | STATE | PASSWORD | IDENTITY | CREATED
alice | Alice Example | active | yes | no | 2026-11-26
bob | Bob Builder | active | no | no | 2026-11-26

$ planeter operator account list --check
No handles differ only by case.
```

**`account show HANDLE`** prints one account: its state, its identities, the roles it has of its own and **its last 50 events**.

```
$ planeter operator account show alice
Handle: alice
Name: Alice Example
State: active
Created: 2026-11-26
Password: yes, set on 2026-11-26
Identities linked: 0
Roles: none of its own
Last events:
  2026-11-26  A password was set by this server's operator.
  2026-11-26  The account was created by this server's operator.
```

**`token create HANDLE --name TEXT --scope read-only|write|full [--expires-days N] [--repos OWNER/NAME[,OWNER/NAME…]] [--out FILE]`**, **`token list HANDLE`** and **`token revoke HANDLE ID`**: tokens, below.

### Passwords

* **A password is never an argument and never an environment variable**, so it is never in the process list, the shell history or an environment dump. It is typed at the terminal **without echo, twice** (`--password-prompt` of `create`, and always for `set-password` without `--password-fd`), or read as **one line from an open file descriptor** for a script (`--password-fd N`: the script opens the file or the pipe on that number first). If a terminal stops echoing after an interrupted command, run `stty sane`.
* **The rule.** At least **12** and at most **128** characters, counted after the password is normalized (Unicode NFKC, so that the same password typed through two input methods is the same password); **not equal to the handle**; **not one of the most common passwords** (a list kept inside the program: nothing is fetched from anywhere). There are no rules about capitals or symbols (they teach people worse passwords). Every refusal says which rule failed, and nothing is changed.
* **Stored** only as an Argon2id hash. A password never appears in a log, an event or a message.
* **Why there is no reset by email.** planeter keeps and uses no email address, and a reset by mail would make the mailbox the real password. An operator who is asked for a new password runs `set-password`, which signs the account out everywhere. A person who signs in through the provider is helped by the provider.
* **A password change also stops a sign-in that is in progress.** The server opens a sign-in only for an account that is still as it was when the password was verified, so a password set by the operator or on the person's page, or a disable, made in that moment leaves no sign-in. A person's own change is made only while the password they typed as the current one is still the account's.
* **A local password account has no second factor.** planeter does not build one: a second factor is the provider's job, so an operator who wants one has the accounts sign in through a provider that has it, **and turns password sign-in off** (`PLANETER_LOCAL_PASSWORDS=off`, below), so that no password is left as a way in beside it.
* **While password sign-in is off**, `create --password-prompt` and `set-password` still work and say: "Password sign-in is off on this server (PLANETER_LOCAL_PASSWORDS=off): this password is kept, and cannot be used to sign in until it is turned on."

### Tokens

A token is what `planeter-client` presents instead of a password. The operator makes it for the account; the account's holder uses it.

* **Shown once.** By default the token is printed on **one line of standard output and nothing else goes there**, so that `TOKEN=$(planeter operator token create …)` works; what it is and when it ends go to standard error. With `--out FILE` it is written to a **new file made exclusively, with mode 0600** (an existing file is never overwritten), and not printed. Only its hash is kept: it cannot be shown again, and nobody can read it back, the operator included. Give a person the file or the line, and have them keep it private.
* **Scope, in words.** `read-only`: look at repositories and clone them, and nothing else. `write`: also propose work, but **not deliver a branch**. `full`: everything the account can do, including delivering a branch. A token never has more than the account has: its reach is the intersection of its scope and the account's own roles.
* **Expiry.** 1 to 365 days (`--expires-days`, default 90). **There is no token without an end.**
* **Repositories.** `--repos` limits the token to at most 20 repositories. Without it the token reaches every repository the account can.
* **Name.** 1 to 60 characters, to tell the account's tokens apart; a character that cannot be shown (a line break) is refused. **A name is used once among the account's tokens that have not expired**: a second token of that name is refused, so a command or a form sent twice makes one token. Tokens that already share a name are not touched, and the name of a token that has ended can be used again.
* **At most 200 tokens that have not expired** per account.
* **The operator's list shows more than the person's page.** `token list` shows a token that has ended too (so that the operator can see what an account once had); the page of the person shows only the tokens that have not ended.
* **Revoke and disable refuse a token at the very next request.** `token revoke HANDLE ID` refuses that token from then on. `account disable` refuses every token the account holds (and `account enable` makes them work again until they expire).
* **Recorded as the operator's.** A token made by this command is in the account's log as made by "this server's operator", so that its holder sees who made it. Tokens made before 0.10.0 are named "(created before 0.10.0)" and keep working.
* **A token cannot make or revoke tokens.** A token is made by these commands, or by the person it belongs to on their own page, `/account/tokens` (see "For a person with an account"); the page and the command use the same rules and the same sentences.

```
$ planeter operator token create alice --name laptop --scope write --expires-days 30
plt_…                                    (standard output: the token, on one line)
Access token "laptop" (write, all repositories the account can reach, until 2026-12-26) was created by this server's operator.
A token for alice (laptop) was created. Its id is 698cceeba173d9b8.
It can read and propose work, but it cannot deliver a branch.
It reaches every repository the account can reach.
It ends on 2026-12-26.
This is the only time the token is shown. Keep it somewhere private: it cannot be shown again.
                                         (the last six lines: standard error)

$ planeter operator token create alice --name ci --scope read-only --repos alice/forge --out ci-token
The token was written to ci-token (mode 0600). Give that path to planeter-client --token-file.

$ planeter operator token list alice
ID | NAME | SCOPE | REPOSITORIES | CREATED | LAST USED | EXPIRES
698cceeba173d9b8 | laptop | write | all | 2026-11-26 | never | 2026-12-26

$ planeter operator token revoke alice 698cceeba173d9b8
Access token "laptop" was revoked by this server's operator.
Token 698cceeba173d9b8 (laptop) of alice was revoked. It is refused from the next request.
```

### Disable, never delete

There is **no way to delete an account**, on purpose: deleting would orphan its repositories' namespace, its proposals and comments and its log, and would free its handle for someone else to take. **Disable** instead.

* `account disable HANDLE --reason TEXT` (1 to 200 characters, shown to the account's holder in their log and to the operator, **not to other people**) stops the account **at once**: it cannot sign in, it is **signed out everywhere**, and **every token it holds is refused**, each checked at the next request. A password sign-in on a disabled account answers exactly as a wrong password does (nothing tells a stranger which handles exist). A person who has just proved who they are **through the provider** is told plainly: "This account has been disabled. Ask the person who runs this server."
* **Nothing of the account is deleted**: its repositories, proposals and comments stay, and show its handle.
* **Repositories can be left without an administrator.** `disable` first names the repositories for which this account is the only administrator, and still goes ahead: "These repositories will have no administrator until you grant one: {repos}" (and, when the list is long, "… and {more} more"). Grant an administrator to each. `revoke` refuses to take the last administrator away unless `--allow-no-admin` is given.
* `account enable HANDLE` undoes it: the tokens work again until they expire; **the sign-ins that ended do not come back**, the person signs in again. A disable also stops a sign-in that was in progress, and **`enable` leaves no sign-in at all**.
* A disabled account cannot be given a role or a token: enable it first.

### Roles

A role is what an account may do on one repository. One plain sentence each (these are the words `grant` prints):

* **read**: look at the repository and clone it.
* **write**: also propose work.
* **maintain**: also ask for a delivery and review proposals.
* **admin**: also manage who has access.

**A role and a maintainer's signing key are different things.** Granting `maintain` lets a person ask for a delivery; it does not make their key trusted. Keys are the repository's, and the operator adds them ([`keys.md`](keys.md)).

### The account log

Every act of the commands above leaves an event in **the account's own log**, which its holder is meant to be able to read: an account created; a password set (and the sign-ins that ended with it); an identity linked or unlinked; an access token created or revoked; a role given or taken away; the account disabled (with the reason) or enabled. Each event says **who** did it, in these words: "you" (the account's holder), "this server's operator", or "the sign-in provider".

**The log is append-only in the engine (0.17.0).** Two triggers on `account_events` refuse an `UPDATE` and a `DELETE` of a row (`account_events is append-only`): no program of planeter writes either, and now the database says no too. **Someone who holds the file can still drop a trigger**: they are the engine's refusal for the program, not a guard against the file's owner.

**A log never holds a secret, a token, a hash or an address.** An event keeps data (a kind, a time, who, and a few facts: a role, a scope, a count, a repository), and the program writes the sentence from it in the reader's language. The operator reads it with `account show` (the last 50 events), and **the holder reads their own on their page, `/account/log`** (below).

The sentences, with the plural forms the language uses:

| the event | the sentence |
|---|---|
| created | The account was created by {by}. |
| password set | A password was set by {by}. |
| password changed by its holder (written by the password page, `/account/password`) | The password was changed by {by}. |
| sign-ins ended, said after another sentence (setting a password signs the account out) | {count} sign-in ended. ‖ {count} sign-ins ended. |
| sign-ins ended by someone (written by the sign-ins page, `/account/sessions`, when a person ends their own) | {count} sign-in was ended by {by}. ‖ {count} sign-ins were ended by {by}. |
| identity linked | An identity at {host} was linked to the account by {by}. |
| identity unlinked | An identity at {host} was unlinked from the account by {by}. |
| token created | Access token "{name}" ({scope}, {repositories}, until {date}) was created by {by}. |
| token revoked | Access token "{name}" was revoked by {by}. |
| role given | The role "{role}" on {repository} was given by {by}. |
| role taken away | The role "{role}" on {repository} was taken away by {by}. |
| disabled | The account was disabled by {by}: {reason} |
| enabled | The account was enabled by {by}. |
| a sign-in by a method the account had not used before (**nothing writes this one yet**) | The account signed in by a method it had not used before. |

When a stored fact cannot be read, the program says the plain form of the sentence and never shows raw stored text:

| the event | the plain sentence |
|---|---|
| identity linked | An identity was linked to the account by {by}. |
| identity unlinked | An identity was unlinked from the account by {by}. |
| token created | An access token was created by {by}. |
| token revoked | An access token was revoked by {by}. |
| role given | A role on a repository was given by {by}. |
| role taken away | A role on a repository was taken away by {by}. |
| disabled | The account was disabled by {by}. |

and the short names inside them: the repositories of a token are "{count} repository ‖ {count} repositories", or "all repositories the account can reach"; the roles are "read", "write", "maintain" and "admin" (the words of `--role`); {by} is "you", "this server's operator" or "the sign-in provider".

### What each command says when it worked

Each of these is printed after the sentence of the event (the account log's sentence, above). `{means}` is the one plain sentence of the role (above).

| the sentence | after |
|---|---|
| {handle} ({name}) has a password. | `create` with a password |
| {handle} ({name}) has no password: it can sign in only through a linked identity. | `create` without one |
| It was signed out everywhere; its tokens are not touched. | `set-password` |
| It was signed out everywhere at once and its tokens are refused. Nothing of the account was deleted: its repositories, proposals and comments stay. | `disable` |
| Its tokens work again until they expire. The sign-ins that ended do not return. | `enable` |
| {handle} can now sign in through that provider. | `link-oidc` |
| {handle} can no longer sign in through that identity. | `unlink-oidc` |
| {name} ({handle}) was given {role} on {repo}: {means} | `grant` |
| {name} ({handle}) no longer has the role {role} of its own on {repo}. | `revoke` |
| {repo} now has no administrator until you grant one. | `revoke --allow-no-admin` of the last one |
| These repositories will have no administrator until you grant one: {repos} | `disable`, before it goes ahead |
| These repositories will have no administrator until you grant one: {repos} and {more} more | the same, for a long list |
| A token for {handle} ({name}) was created. Its id is {id}. | `token create` |
| It is read-only: it can look at repositories and clone them, and nothing else. | the scope of a new token |
| It can read and propose work, but it cannot deliver a branch. | the scope of a new token |
| This token can do everything the account can, including delivering a branch. | the scope of a new token |
| It reaches every repository the account can reach. | the repositories of a new token |
| It reaches only these repositories: {repos}. | the repositories of a new token |
| It ends on {date}. | the end of a new token |
| This is the only time the token is shown. Keep it somewhere private: it cannot be shown again. | `token create` (not with `--out`) |
| The token was written to {file} (mode 0600). Give that path to planeter-client --token-file. | `token create --out` |
| Token {id} ({name}) of {handle} was revoked. It is refused from the next request. | `token revoke` |

### Every refusal, in its words

Each of these changes nothing. The exit code is the one of the table above (`1` unless it says `2`). The sentence is printed on standard error after "planeter operator:".

**The account commands**

| the sentence | when |
|---|---|
| The handle {handle} is not allowed. A handle is 1 to 39 characters: lowercase letters, digits, - _ and ., starting with a letter or digit, with no .. and no . at the end. | the handle does not follow the rule (exit 2) |
| A handle is written in lowercase letters, and {handle} has capitals. Write it in lowercase and run the command again. | capitals (exit 2) |
| {handle} is a word this server uses for its own pages. Choose another handle. | a reserved word |
| The handle {handle} is already in use (handles are compared without regard to case, and organizations and repository owners count). Choose another. | taken |
| A display name is required: --name TEXT, 1 to {max} characters. | no name (exit 2) |
| The display name is {length} characters long, and it can be at most {max}. Shorten it and run the command again. | too long (exit 2) |
| The display name has a character that cannot be shown, such as a line break. Write it as plain text and run the command again. | an unsafe name (exit 2) |
| The password is too short: use at least {min} characters. Nothing was changed. | the password rule |
| The password is too long: use at most {max} characters. Nothing was changed. | the password rule |
| The password is the same as the handle. Choose another. Nothing was changed. | the password rule |
| The password is one of the most common passwords. Choose another. Nothing was changed. | the password rule |
| The two entries are not the same. Nothing was changed; run the command again. | the two typed passwords differ |
| Standard input is not a terminal, so a password cannot be typed. Run the command in a terminal, or give the password on a file descriptor with --password-fd N. | no terminal (exit 2) |
| The file descriptor {fd} cannot be read as one line of password: {why}. Nothing was changed. | `--password-fd` |
| The terminal's echo could not be turned off ({why}), so no password was asked for. Use --password-fd N, or run the command where stty works. Nothing was changed. | no echo control (exit 2) |
| There is no account {handle}. Check the handle. | unknown handle |
| A reason is required: say why the account is disabled, in 1 to {max} characters. | `disable` without `--reason` (exit 2) |
| {handle} is already disabled. Nothing was changed. | `disable` twice |
| {handle} is not disabled. Nothing was changed. | `enable` on an active account |
| No sign-in provider is set up on this server (PLANETER_OIDC_ISSUER is not set), so there is no identity to link. Set it as the server does and run the command again. | `link-oidc` with no provider |
| {issuer} is not the sign-in provider this server is set up for. Use the value of PLANETER_OIDC_ISSUER. | `--issuer` is another provider |
| This identity is already linked to another account, and it is not moved. Unlink it there first. | `link-oidc` |
| This identity is not linked to {handle}. Nothing was changed. | `unlink-oidc` |
| This identity is already linked to {handle}. Nothing was changed. | `link-oidc` twice |
| The role must be read, write, maintain or admin. | `grant` (exit 2) |
| {handle} is disabled, so it cannot be given a role. Enable it first. | `grant` to a disabled account |
| That would leave {repo} with no administrator. Make another account an administrator first, or add --allow-no-admin to leave it without one. | `revoke` the last administrator |
| {handle} has no role of its own on {repo}, so there is nothing to take away. | `revoke` |
| {handle} already has the role {role} on {repo}. Nothing was changed. | `grant` twice |
| The database stayed busy for more than {seconds} seconds (another process is writing). Nothing was changed. Run the command again. | exit 5 |

**The token commands**

| the sentence | when |
|---|---|
| {handle} is disabled, so it cannot be given a token. Enable it first. | `create` for a disabled account |
| A name is required: --name TEXT, 1 to {max} characters, so that the token can be told from the others. | no name (exit 2) |
| The name is {length} characters long, and it can be at most {max}. Shorten it and run the command again. | too long (exit 2) |
| The name has a character that cannot be shown, such as a line break. Write it as plain text and run the command again. | an unsafe name (exit 2) |
| A token with this name already exists. Choose another name. | `create` with a name an unexpired token of the account has (the person's page says the same) |
| A scope is required: --scope read-only, write or full. | no scope (exit 2) |
| The scope must be read-only, write or full. | unknown scope (exit 2) |
| --expires-days must be a whole number of days from 1 to {max}. | exit 2 |
| A token can be limited to at most {max} repositories. | `--repos` (exit 2) |
| --repos needs one or more OWNER/NAME, separated by commas. | `--repos` (exit 2) |
| {handle} already has {max} tokens that have not expired. Revoke one first with planeter operator token revoke. | the bound |
| {file} already exists, and a token file is never overwritten. Choose a file that does not exist. Nothing was stored. | `--out` |
| The token could not be written to {file}: {why}. Nothing was stored. | `--out` (exit 5) |
| {handle} has no token {id}. Run planeter operator token list {handle} to see its tokens. | `revoke` |

A command that names a repository that does not exist (`grant`, `revoke`, `token create --repos`) says "There is no repository {repo}. Check the owner and the name."

**What the other lines of the output say.** A token list with nothing in it says "{handle} has no tokens." and an account list "There are no accounts."; a list longer than the program prints ends with "and {more} more of {total}".

### Sign-in providers

A server can offer **OpenID Connect sign-in** through one provider. Three settings turn it on (all three are needed) and one is optional:

| setting | what it is |
|---|---|
| `PLANETER_OIDC_ISSUER` | the provider's address (https) |
| `PLANETER_OIDC_CLIENT_ID` | the client id planeter has at the provider |
| `PLANETER_OIDC_REDIRECT_URI` | the address the provider sends the person back to |
| `PLANETER_OIDC_CLIENT_SECRET` | optional: the client secret, if the provider's client has one (it is never printed, logged or given to any command of this page) |

Three more are about how it behaves:

| setting | what it does |
|---|---|
| `PLANETER_OIDC_ALLOW_PRIVATE_ISSUER` | `on` or `off` (the default): see "A provider on a private address", below |
| `PLANETER_SESSION_HOURS` | how long a new sign-in lasts: 1 to 720 hours, default 168 (seven days); see "How long a sign-in lasts", below |
| `PLANETER_LOCAL_PASSWORDS` | `on` (the default) or `off`: whether a local password can sign anyone in; `off` needs a provider; see "Password sign-in off", below |

**What a provider link is.** A person signs in through the provider, and planeter finds the account **linked to that provider's identity** `(issuer, subject)`. An identity that is linked to no account is refused ("This single sign-on identity is not linked to a planeter account. Ask the person who runs this server."): the operator links it with `account link-oidc`. planeter makes no account for an unknown identity, and links nothing by name or by email.

**A wrong setting refuses the start**, with one of these sentences (never clamped and never ignored), and a right one prints a line at start-up:

| the sentence | when |
|---|---|
| PLANETER_OIDC_ALLOW_PRIVATE_ISSUER must be on or off, and it is {value}. Set it to on, or remove it. | any other value |
| PLANETER_OIDC_ALLOW_PRIVATE_ISSUER=on needs a sign-in provider. Set PLANETER_OIDC_ISSUER, or remove this setting. | on, with no issuer |
| PLANETER_OIDC_ISSUER {issuer} has no host that can be allowed. Check the address. | on, with an issuer that is not an https address with a host |
| PLANETER_SESSION_HOURS must be a whole number of hours from {min} to {max}, and it is {value}. Set a number in that range, or remove it. | outside 1 to 720 |
| PLANETER_LOCAL_PASSWORDS must be on or off, and it is {value}. Set it to on or off, or remove it. | any other value |
| PLANETER_LOCAL_PASSWORDS=off needs a sign-in provider, or nobody could sign in. Set PLANETER_OIDC_ISSUER, or remove this setting. | off, with no issuer |

| the start-up line | when |
|---|---|
| The sign-in provider's host {host} is allowed to be on a private address (PLANETER_OIDC_ALLOW_PRIVATE_ISSUER=on). Every other outbound address is checked as before. | the allowance is on; {host} is the issuer's host, with `:port` when the port is not 443 |
| Sign-ins last {count} hour. ‖ Sign-ins last {count} hours. | always |
| {count} sign-in from before this version ended: a sign-in is now kept in a form that cannot be used from the file. ‖ {count} sign-ins from before this version ended: a sign-in is now kept in a form that cannot be used from the file. | the first start after an upgrade from 0.11.0 or earlier, when the old table held any (said once; a count, nothing else) |
| Rewriting the database file once, to remove the old sign-in values from it: it is {size} now. This takes a while for a large file; do not stop the server. | the first start after an upgrade from 0.11.0 or earlier, when the old table was dropped (now, or at an earlier start whose rewrite did not finish); {size} is the database file and its log, in whole MiB or GiB |
| The database file was rewritten in {seconds} s: it was {before} and is {after}. | the rewrite ended |
| The database file was rewritten, but its write-ahead log (the -wal file) could not be emptied now, because another program is reading it. The next start finishes it. | the rewrite ended, but another program held the write-ahead log, the `-wal` file beside the database (the old values may still be in it until the next start; nothing else is needed) |
| The first start of this version rewrites the database file once, and that needs {needed} of free room in {place}; {found} is free. Free some room and start again. Nothing was changed. | **the start is refused** (exit status 1) before anything is dropped or changed: the disk has less free than twice the file and its write-ahead log, and a sixteenth more, or the directory SQLite keeps its temporary files in (`SQLITE_TMPDIR`, `TMPDIR`, else `/var/tmp`) is on another filesystem with less than the file's size free |
| The database was brought up to date, to schema version {to}, in {seconds} s. | **0.15.0:** the server's start, **and every operator command (`key add`, `account …`, `token …`)**, when it opened a database file from before and brought it up to date; said once (a command says it on its error stream, before its own output), **before** the lines about the accounts. A new file and a file that is already current say nothing |
| This database was made by planeter {program} (schema version {found}); this planeter knows schema version {known}. Use planeter {program} or a later one, or restore a backup taken before this database was used with it. Nothing was changed. | **the start (or the command) is refused** (exit status 1 for the server, 5 for a command) before anything is changed: the file was brought to a schema version this planeter does not know by the planeter whose version {program} names |
| Bringing the database up to date needs {needed} of free room in {place}; {found} is free. Free some room and try again. Nothing was changed. | **the start (or the command) is refused** before anything is changed: the disk has less free than the migration can write: 2 MiB, and three pages of the file for each account or token row the migration has to give a new value (at most twice the file and its log besides), or, for schema version 2, about twice the rows of the three tables and a margin; **on a file that still has the old sign-in table (or the marker of a rewrite that did not finish) the figure also holds the rewrite's room above, for the server's start and for `planeter operator database upgrade` alike** (0.17.0: the command drops the old table, and the server's first start after it does the rewrite). Not the rewrite's sentence above, which says it is about the one-time rewrite of the file |
| This database needs an upgrade that an older planeter cannot undo. Take a copy of it first, then run: planeter operator database upgrade --yes. Nothing was changed. | **0.17.0: the start is refused** (exit status 1; a command exits 5) before anything is changed; **in Japanese: 「このデータベースには、古い planeter では元に戻せないアップグレードが必要です。先にデータベースのコピーを取ってから、次を実行してください: planeter operator database upgrade --yes。何も変えていません。」** (the language of the environment picks one): the file has an upgrade pending that no program's start runs, because an older planeter could not open the file after it. The command named in it is the only way to run it; take a copy first |

| Another program is bringing this database up to date. Try again in a moment. Nothing was changed. | **the start (or the command) is refused** before anything is changed: another program, a second server or a command, held the database's write lock for the whole wait |
| Password sign-in is off (PLANETER_LOCAL_PASSWORDS=off): people sign in through the sign-in provider only. Passwords already set are kept. | `PLANETER_LOCAL_PASSWORDS=off` |

#### What the provider told us, what was measured, and what planeter does about it

This is the provider planeter prefers, sui-id. Two kinds of fact follow: what its architect **told** us from its source, and what planeter **measured** (the ledger's rows ID-1 to ID-12 hold each fact with its status and its limits). planeter's sign-in code was tested with sui-id 0.92.0 on 2026-11-27. That sentence has limits, and they are part of it: the test ran planeter's own provider code, in process, against a local build of that one release behind a throw-away certificate authority, **not through a running planeter server** (its pages, its cookies and the confined `curl` were not exercised; for a private certificate authority, see *A provider on a private address*, below); it says nothing about any other release; and **not shown** were: that a deleted person's identifier is never reused, the values of `acr` and `amr` for a second factor (none was set up), that a new key is published "not before" it becomes the signer, the provider's promise of stability and its embeddable form. A provider other than sui-id works if it speaks OpenID Connect the same way; planeter claims nothing about one it has not tested. **One later release was run once through a running server, and in a browser its sign-in did not complete at the first try:** it has a section of its own below; read it before you rely on the rest.

**What the nine checks showed**, each against sui-id 0.92.0:

* **Discovery.** The provider's address is exactly the one configured, every endpoint is on the same host and port, the only signing algorithm is EdDSA and the only proof-key method is S256.
* **The sign-in flow.** The authorization-code flow with a proof key (S256) completes for a public client (no secret) and for a confidential client (its secret in the `Authorization` header, never in the body); the ID token's signature, issuer, audience, expiry and `nonce` are checked as planeter checks them.
* **The claims.** The ID token carries exactly `acr`, `amr`, `aud`, `email`, `email_verified`, `exp`, `iat`, `iss`, `jti`, `nonce` and `sub` (the two email claims only for a person who has an email), and **no name and no `preferred_username`**; the `sub` is a lowercase, hyphenated random identifier of 36 characters, **the same on a second sign-in**; `email_verified` is false; planeter asked for no userinfo.
* **Codes and checks that must fail.** A replayed code, a code older than 60 seconds and a wrong code verifier are refused by the provider (a wrong verifier also spends the code); planeter refuses a wrong or replayed `state`, a code from another flow and a wrong `nonce`.
* **`prompt=login`.** With a live sign-in at the provider, a request that sent `prompt=login` and `max_age=0` got a code at once with no new sign-in, and the ID token has no `auth_time`. planeter sends neither and its claim stays "a sign-in to planeter within 15 minutes".
* **Key rotation.** The key set is served with `Cache-Control: public, max-age=300`; after a rotation every earlier key stays in it and the new key is there at once; a sign-in signed by the new key succeeds through planeter's one `no-cache` refresh, and **fails without it** behind a cache that serves the old set.
* **A provider that is slow, down, stopped or wrong.** A token endpoint slower than planeter's 15-second limit, a provider that is down, a stopped provider process, a discovery document that is not JSON and one that names another issuer each end in a refused sign-in and an error, never a signed-in person and never a wait of more than 25 seconds.
* **Offboarding.** After the person was disabled at the provider, a new sign-in there, a code issued before, the person's own sign-in at the provider and a refresh token (planeter uses none) were all refused; **a planeter sign-in made before stays valid until its own length ends**, because planeter does not ask the provider again.
* **Cost.** Three requests per sign-in (discovery, token, key set), one when the first two are remembered; the whole of planeter's part took 30 milliseconds against a local provider.

How each told fact stands, and what planeter does about it:

* **ID-1. Measured.** The provider's `email_verified` is false. planeter's provider code returns an email **only when the provider says `email_verified` is exactly true** (anything else, including the text "true", is dropped there), so planeter keeps **none** from this provider, which is the safe result. The rule is in that code, not left to whoever calls it.
* **ID-2. Measured.** The ID token carries no `name` and no `preferred_username` (those live at the userinfo endpoint), and its only algorithm is EdDSA. So planeter **reads neither**, asks for **no userinfo**, and the person's name and handle are the ones the operator typed. Nothing the provider says about a name can reach a page.
* **ID-3. Measured.** `acr` and `amr` say which factors were used, not when; planeter does not use them to judge how recent a sign-in was.
* **ID-4. Measured.** The provider **silently ignores `prompt` and `max_age`**, so planeter **sends neither**, and never reads a successful answer as proof of a recent sign-in.
* **ID-5. Measured.** The provider has no logout notification. Disabling a person at the provider ends their sign-ins *there*; planeter is not told. **A planeter sign-in outlives the provider's, so the operator disables a person in both places** (below).
* **ID-6. Measured**, except "never reused", which was not shown. The `sub` is a random identifier; planeter stores it, with the issuer, as the identity. Everything else the provider says about a person is untrusted text, and is not read (ID-2).
* **ID-7. Measured**, except "not before", which was not shown. The provider keeps its previous signing key in its key set until an administrator deletes it, and publishes a new key when it becomes the signer. planeter fetches the key set again once when it meets an unknown key, and **sends that request with `Cache-Control: no-cache`** so that a shared cache cannot answer with the old copy.
* **ID-8. Told.** Nothing at the provider is under a stability promise before its 1.0, and no production-readiness milestone has started. planeter does not call it production-ready.
* **ID-9. Told.** An embeddable form of the provider is a contract with no code. planeter does not embed an identity provider.
* **ID-10. Done.** The interoperability test ran against a **tagged release**, with the two added checks (`prompt=login` is not read as a recent sign-in; a person disabled at the provider: the planeter sign-in continues until its length ends, as above).
* **ID-11.** The measurement itself: the nine checks above, their evidence and their limits, which travel with the sentence at the top of this section.
* **ID-12.** Three differences from what planeter had assumed (next), and the email rule of ID-1.

#### sui-id 0.96.0 through a running server

Run once, on 2026-12-04: sui-id 0.96.0 (tag `0.96.0`, commit `4ec647e`, built from source) with a confidential client, and planeter's container image built from `main` (planeter 0.11.0, commit `49e75c8`) on rootless Podman 6.2.1, both behind TLS with a throw-away certificate authority added to the image's store (*A provider on a private address*, below). What ran:

**With a client that keeps cookies and follows redirects, but applies none of a browser's cookie or content-security rules**, all of this worked:

* a linked account signed in through the provider and reached `/account`;
* it made a token on the tokens page, and with the token it made a private repository (201) and read it back (200); without the token the same two requests got 403 and 404;
* the password page said that it does not apply;
* the sign-ins page listed the sign-in, and signing out ended it (the old cookie value, played again, was refused);
* an identity linked to no account was refused (401, with the sentence above).

**The ID token of sui-id 0.96.0 carries `auth_time`** (0.92.0's did not, above). planeter does not read it: its "recent sign-in" of 15 minutes is a sign-in **to planeter**. With the sign-in at the provider moved 20 minutes into the past, a new sign-in to planeter asked for no password at the provider, the token said the provider's sign-in was 20 minutes old, and planeter offered the form to make a token. (sui-id's own change notes say that 0.96.0 honours `prompt` and `max_age`; that was not measured, and planeter sends neither.)

**In a browser (headless Chromium 158; no other browser was tried with sui-id) it did not go as well:**

* **The first sign-in stops on the provider's page.** sui-id 0.96.0 sends `Content-Security-Policy: form-action 'self'`, and Chromium applies it to the redirect that follows the provider's password form, so the browser is not sent back to planeter. Choosing the provider sign-in on planeter's page again, with the person by then signed in at the provider, completed the sign-in. This is the provider's, and nothing in planeter changes it. sui-id has since confirmed the stop on its page and says it will change it in a later release (ledger ID-15); that has not been measured here.
* **With the provider on another site, planeter refused the redirect that a provider's own page starts.** This was seen in an experiment in which the browser was told to ignore that header. With the two hosts on different sites (`idp.test`, `forge.test`) the browser did not send planeter's `SameSite=Strict` cookie with the redirect back, and planeter answered 400 ("The sign-in could not be matched to the request that started it."). With both hosts on one site (`idp.rig.test`, `forge.rig.test`) the same sign-in completed. **That was planeter's fault, in the releases from 0.2.0 to 0.11.0, and it is fixed since this run:** the one-time cookie of a provider sign-in is `SameSite=Lax`, and the answer to the provider's redirect is a page of planeter's own that moves on by itself ("You are signed in."). The fix is shown in headless Chromium **with a stand-in provider** whose sign-in is a password page, on another site and on one site, at the first try (`tools/browser-gate`, which planeter's checks run on every change). The case with the provider on another site was also run once in headless Firefox 161, with the fix, and passed; Firefox was not tried without it. **It was not run with sui-id again.**

**A provider sign-in that is still live also satisfies "sign in again".** When planeter asks for a recent sign-in (to make a token), a person who is still signed in at the provider is sent straight back without a password: planeter sends neither `prompt` nor `max_age` and reads no `auth_time`.

**The limits of this run** (ledger ID-14): it was run once; with sui-id, only the client above and headless Chromium; **not measured** were other browsers, `prompt`, `max_age`, consent, a second factor, key rotation, and deleting or disabling a person. It is not a statement that planeter is tested with this release.

#### If you use sui-id

Three facts about the release that was tested, sui-id 0.92.0, that an operator of planeter meets:

* **Its first-run commands are not the ones in its later, unreleased documents.** The 0.92.0 program makes its starter configuration with `sui-id --print-sample-config` and issues a registration token with `sui-id admin issue-registration-token`; the commands `sui-id init`, `sui-id config sample` and `sui-id admin registration-token issue` are not in it. Follow the documents that come with the release you run.
* **Its console cannot make a public client.** Leaving the "Confidential client" box unchecked still makes a confidential client (a form with an unchecked box sends nothing, and the console reads that as "yes"). planeter works with either kind: register a confidential client and set its secret in `PLANETER_OIDC_CLIENT_SECRET` (the settings table, above).
* **Its login form allows ten posts a minute from one address.** Behind a reverse proxy that is not listed in its `trusted_proxies` setting, everyone shares the proxy's address, so ten sign-ins a minute is the limit for all of them together.

#### A provider on a private address

planeter refuses to connect to a loopback, private, link-local or carrier-grade-NAT address for any request it makes on its own, and no setting loosens that, **except one**. A provider on the same host or network would otherwise be unreachable, so:

`PLANETER_OIDC_ALLOW_PRIVATE_ISSUER=on` lets **the issuer's host and port, that one authority and nothing else on that machine**, be on a private address. **The same host on another port is another service and stays refused.**

* **The risk.** You set the issuer, and a private service at that host and port is then reachable by planeter's provider calls. So the setting belongs on an authority you trust to be the provider and nothing else. A server that is not the provider, but listens on the same host and port, would be called as if it were.
* **What it does not change.** The address must be **https** (a plain `http` provider is refused); **every other host is judged as before**; every endpoint the provider's discovery document names (authorization, token and key set) must be on **that host and that port**, or the sign-in is refused; the address that was checked is the address connected to (nothing is re-resolved in between); **redirects are not followed**.
* **A private certificate authority.** A private-address provider usually has a private certificate. planeter has no setting for one more trusted authority, **and needs none: an authority added to the system's own store is honoured.** Its confined `curl` is given the system's certificate directories (`/etc/ssl`, `/etc/ca-certificates`, `/etc/pki`). In the container image, add it like this, and run your image in place of the project's:

  ```dockerfile
  FROM ghcr.io/prikk-vcs/planeter:<version>
  USER root
  COPY ca.pem /usr/local/share/ca-certificates/NAME.crt
  RUN update-ca-certificates
  USER planeter
  ```

  Measured on 2026-12-03 on the project's image as built (Debian 13, rootless Podman), against a stand-in provider (not sui-id) on a private address with the setting above: **with the authority added**, the server fetched discovery, called the token endpoint and fetched the key set (no sign-in was completed: the stand-in's token is not signed); **without it**, `GET /login/oidc` answered 502 and the log said `curl: (60) SSL certificate problem: unable to get local issuer certificate`. Outside the container, use your distribution's own tool; that was not measured. (planeter 0.11.0 and earlier could not start `curl` on Debian- and Ubuntu-based x86_64 systems at all: see the changelog.)
* The start-up line (above) says that the allowance is on and for which host and port.

#### Password sign-in off

`PLANETER_LOCAL_PASSWORDS=off` (default `on`) turns off the one way in that has no second factor. **With a provider configured and it left on, a person who has a local password can still sign in with it**, beside the provider, whatever the provider asks of them. With it `off`:

* **The sign-in page offers the provider only**: no handle or password fields, and one sentence says why: "Password sign-in is turned off on this server. Sign in through the sign-in provider."
* **A password attempt is answered as a wrong password is**, for every account: the same refusal, the same page, and the same single verification of work, so nothing says whether an account exists, has a password, or that passwords are off.
* **Nothing stored is touched.** No password hash is changed or deleted, so turning it back on restores every password; sign-ins and tokens that exist are unaffected, and the provider's sign-in works as before. **A sign-in made with a password before it went `off` stays valid**: to end it at once, run `account disable` and then `account enable` for that account, or `account set-password` (which signs the account out everywhere); otherwise it ends when its time is over, at most `PLANETER_SESSION_HOURS` hours after it was made.
* **The start-up line** says it is off (above). `off` **without a provider refuses the start** (above): it would leave nobody able to sign in. Any value but `on` and `off` refuses it too.
* **The commands still set passwords** and say, in one sentence, that they cannot be used to sign in while it is off (above).

**The risk.** With it off and the provider down or unreachable, **nobody can sign in through the web**. The way back is the operator's: restart the server with the setting `on` (or removed); the passwords are all still there. It is recommended with a provider.

#### How long a sign-in lasts

A planeter sign-in is independent of the provider's after it is made. `PLANETER_SESSION_HOURS` sets how long a **new** sign-in lasts, at both ways of signing in (a password and the provider), in the server and in the cookie together: 1 to 720 hours, **default 168 (seven days)**. A sign-in that exists keeps the length it was made with. **With a provider, 24 or fewer is recommended**: it is the longest a person stays signed in to planeter after being removed at the provider, unless you disable them here.

**What the server keeps of a sign-in.** Only a hash of the cookie's value, never the value: a copy of the database file cannot be used to sign in as anyone. Each sign-in also has a public handle (it names the sign-in on a person's own page, `/account/sessions`, and it cannot be used to sign in) and the time it was last used, written at most once an hour. **An account has at most 50 sign-ins that are still valid: the 51st ends the oldest.** A sign-in ends when its time is up, when the person signs out (that one), and **at once, in the same step as its cause,** when the operator disables the account or sets its password (all of them), or when the person changes their own password on their page (all but the one they are using). **At the first start of a version that keeps sign-ins this way, every earlier sign-in ends** (the start-up line "{count} sign-ins from before this version ended" says how many, once), and everybody signs in once more. **Any command of the new version, not only the server, cuts the old table when it first opens the database, so stop the old server before you run the new version's commands for the first time;** the line that counts the sign-ins is printed by the server's own first start only. **That first start also rewrites the whole database file once** (`VACUUM`), so that the old cookie values are in no file, not even in the file's free pages or its log: it needs **a little more than twice the file's size free** on the disk (twice the file and its write-ahead log, and a sixteenth more), it says how long it took, and **a disk with less room refuses the start with one sentence and changes nothing** (free room and start again). A rewrite that fails or is killed is not forgotten: every start finishes it, and only the server's own start does.

**A person disabled at the provider keeps their planeter sign-in until it ends. So the operator disables them in both places**: at the provider, and here with `account disable` (which ends their sign-ins at once and refuses their tokens). planeter does not check, from time to time, that a person still exists at the provider (below).

## For a person with an account

* **Make your own token on your page.** Sign in with a browser and open **Your account**, then **Tokens** (`/account/tokens`). The page lists the tokens you have that have not ended: name, scope, when it was made, about when it was last used (to the hour) and when it ends, each with **Revoke**. To make one, give it a **name** (1 to 60 characters; two of your tokens cannot share one), a **scope** and a number of **days** (1 to 365; 90 is offered): **a token always ends**. It reaches everything you can reach, narrowed by its scope; it is not limited to chosen repositories (that is not built yet). Making a token needs **a sign-in made within the last 15 minutes**: with an older one the page shows no form, says "To make a token, sign in again. It must be within the last 15 minutes of a sign-in." and has a link, **Sign in again**, that brings you back to the page. That check proves that a sign-in happened in planeter within 15 minutes, which defeats a stolen old sign-in; it does not prove that your provider asked for your password again. You can make **at most 10 tokens an hour** (an attempt that is refused counts), and have at most 200 that have not ended.
* **The token is shown once.** It appears in the answer to the form, in a box you can select, with "It cannot be shown again; keep it somewhere private." Reload nothing: sending the form again is refused ("A token with this name already exists."), because the name is used. The page sends no token again, keeps no copy, and the server stores only a hash. **A token cannot open this page or make another token**: the pages are for a person with a browser. Revoking needs no new sign-in, and takes effect at the next request of the token; revoking a token that is not yours, that has ended or that does not exist does the same as a revoke that worked, and changes nothing.
* **Your operator can still make one for you** (`planeter operator token create`), for the cases where you have no browser: ask the person who runs the server, say the scope you need and, if you want it limited, the repositories. They give you a file (or a line), once. **Keep it private**: anyone who has it can do what it allows, as you.
* **Use it with `planeter-client`:** give the path of the file to `--token-file FILE` (or put the token in `PLANETER_TOKEN`; never on the command line). The client refuses a token file that others can read: `chmod 600` it. See [`client.md`](client.md), "The token".
* **What each scope lets the token do.** `read-only`: look at repositories and clone them. `write`: also propose work. `full`: everything your account can do, including delivering a branch. **A `write` token cannot deliver**, whoever you are; a delivery needs a `full` token of an account with the `maintain` role (or `admin`) on the repository ([`deliveries.md`](deliveries.md)). A token never reaches further than your own roles do.
* **It ends.** Every token has an end (up to 365 days, 90 by default). When it ends, or when the operator revokes it, the client's next request is refused and you ask for another. If your account is disabled, your tokens are refused until it is enabled again, and a sign-in through the provider shows: "This account has been disabled. Ask the person who runs this server."
* **Change your password on your page.** Open **Password** (`/account/password`). The link is shown only when your account has a password and this server uses passwords to sign in; when it does not apply the page is still there and says so: "This server does not use passwords to sign in." or "This account signs in through the sign-in provider, so it has no password to change here. If you need one, ask the person who runs this server." The form has three fields: your **current password**, the **new password** and the **new password again** (paste works; nothing is blocked and no script runs). The new password follows the rules the operator's command follows (12 to 128 characters, not your username, not one of the most common passwords), and each refusal says which. A wrong current password changes nothing and says "The current password is not right." When it works the page says "Your password was changed. {count} other sign-in ended. Your tokens are not touched." ‖ "Your password was changed. {count} other sign-ins ended. Your tokens are not touched." **The change ends every other sign-in of your account and keeps the one you are using**; your tokens are not touched. (The operator's `account set-password` still ends all of an account's sign-ins.) No recent sign-in is needed: your current password is the proof.
* **The password form's limit, and what a wrong current password does not do.** You can use the form **at most 10 times an hour** (a refused use counts); the next one is refused with a wait: "You have used this form {max} times in the last hour. Try again in {count} minute." ‖ "You have used this form {max} times in the last hour. Try again in {count} minutes." **A wrong current password is not a failed sign-in:** it does not count towards the lock that follows several wrong passwords at the sign-in page. The page is reached only by a browser that is already signed in, so the ten an hour are what bound a guesser who has taken a sign-in, and counting those guesses towards the sign-in lock would let that person lock **you** out of signing in.
* **See your sign-ins and end them.** Open **Sign-ins** (`/account/sessions`). The table lists the sign-ins of your account that have not ended, newest first (at most 50): **when it started, about when it was last used (to the hour), when it ends**, and which one is the one you are using, said in words: "This is the sign-in you are using now." Each of the others has **End**, and **End all other sign-ins** is there when there is another. There is no confirmation: signing in again is the undo. **Nothing else is kept about a sign-in**: no browser, no address, no place. The sign-in you are using has no End: **Sign out** in the header is that. Ending a sign-in that is not yours, that has ended already, or that does not exist does what ending one of yours does (the list is shown again) and changes nothing; each sign-in you end is in your log.
* **Read your log.** Open **Log** (`/account/log`). It lists the newest 50 events of your account, newest first, each in the sentence of "The account log" above, with its date and who did it ("you", "this server's operator" or "the sign-in provider"). There is no paging: "Only the newest {max} events are shown. Older events are kept, and the person who runs this server can read them." It never holds a password, a token, an id or an address. The tokens you make and revoke, your password changes and the sign-ins you end are in it, as done by you.
* **A link from another site arrives signed in, after a moment.** A browser that says which site a navigation came from (the `Sec-Fetch-*` headers: Chrome and the browsers built on it; **measured in Chromium only, not in Firefox or Safari**) is shown a small page for an instant, "One moment", with a link, "Continue to the page", that it follows by itself and that goes to the same address; the second arrival is the browser's own, so it carries planeter's sign-in cookie (`SameSite=Strict`) and a private repository of yours opens. Three things to know. **A second link from another site within ten seconds of the first is not given that page**: it arrives as the first did before this change, signed out, so a private repository of yours answers that it is not there; reloading does not help, typing the address or following any link on planeter's own pages does, and a few seconds later the link works. **A browser that sends no such headers** **still arrives signed out**, as before; the page has a link to follow by hand. And such an arrival replaces the value planeter's forms are checked against: **a form you had open in another tab may then be refused**, and reloading that page fixes it. Only an address on planeter's own pages is followed; an address that does not look like one (a double slash, a backslash, a control character, more than 2,048 bytes) is not given the page.
* **Who to ask.** The person who runs the server, for a password, a role, a link to your identity at the provider, or anything about a disabled account. If you sign in through the provider and cannot sign in, the provider's own help comes first. If the sign-in page shows only the provider's link and says "Password sign-in is turned off on this server. Sign in through the sign-in provider.", your password is not used on this server, and the provider is the way in.

## What is not here yet

Accounts and tokens made by the operator exist. Pages where a person makes and revokes their own tokens exist. Pages where a person changes their password, sees and ends their sign-ins and reads their own log exist. **Not built:** a token limited to chosen repositories (it needs a page that lists the repositories a person can reach); provisioning (an account made on first sign-in) and a collaborators page for a repository's administrators (step 3); a **second factor** (that is the provider's job, and planeter will not build one); **email recovery** (never in planeter); a **periodic check that a person still exists at the provider** (an open question of the owner's; until it is decided, a short sign-in length and disabling in both places are the way); the lifecycle of **organizations** (RFC 015, later); and **deleting an account** (never: disable). A setting for a private certificate authority of the provider is not built either (above).
