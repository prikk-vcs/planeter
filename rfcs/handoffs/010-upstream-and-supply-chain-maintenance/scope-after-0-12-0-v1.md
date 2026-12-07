# After 0.12.0: the scope of 0.12.1 and of 0.13.0 (v1)

| | |
|---|---|
| Document | What goes into the next two releases, what stays out and why. **A scope for the owner's decision, not a handoff.** The handoffs follow when the owner has decided. |
| Status | Written 2026-12-07 (SCHEDULE D-186). **Authorized by the owner on 2026-12-07 (D-187): all three recommendations accepted.** |
| Basis | The owner's direction of 2026-12-04 (D-168, D-169: storage first, then PostgreSQL, both before RFC 014 step 3); RFC 016; STATUS's open rows; the 0.12.0 finish (D-182…D-185) and what it taught. |

## The philosophy, as it decides here
*Finally clean, safe, secure, robust and sophisticated; an interface must not confuse; less is more; every sentence in two languages and reachable by everyone; long-term stability; the development machine is not overheated by us.* Applied:
1. **A patch fixes what is wrong in what was released, and nothing else.** No feature, no schema change, no new floor.
2. **A confusing page is a fault, not a detail.** A person looking at their own sign-ins and being told a time before it began is the product telling them something untrue; it is mended, not noted.
3. **A refactor of the thing every request stands on changes no behaviour, and ships alone.** If 0.13.0 fails, it fails alone.
4. **Every release is shown to work by a look at the real thing** (the lesson of IS-87 and IS-95, and of 0.12.0, whose upgrade look was written on the last day). From now **the looks are tools in the tree, run at the candidate, not scripts made at the end.**
5. **Fewer moving parts at once.** One prerequisite moves in a release, not two; a floor of prikk moves when we need something of it, not each time prikk releases.
6. **The machine:** a release's heavy evidence is the release tier once; the rest is CI and capped looks (the rule of D-182).

## 0.12.1 — *what 0.12.0 left rough, mended* (a patch)
**Why a patch and why now.** 0.12.0's account pages are what a person meets first, and four things on them are rough; a link from another site shows a person their own private repository as "not found"; the first start of 0.12.0 can run a database out of disk with no warning. All of these are in what we shipped; none belongs in a storage refactor.

**In (each with the real look that proves it):**
1. **IS-110, the four display details.** The header shows the name, the handle and "Your account" as three things; the scope buttons sit on their labels' line; the log's time does not wrap; **a last-used time says the hour it was in, not a time that can precede the start** (`signins.used`, `tokens.used`: "in the hour from {time}" and its Japanese). *Look:* the same 14 pages in the browser, English and Japanese, by keyboard once; at 320 px and with the browser's text enlarged to 200 % (accessibility, RFC 012).
2. **IS-97 and IS-99, a link from another site.** *Design (mine, an RFC 014 amendment written before the handoff):* the session and CSRF cookies **stay `Strict`**. A **navigation** that another site started (`Sec-Fetch-Site: cross-site`, `Sec-Fetch-Mode: navigate`, `Sec-Fetch-Dest: document`, a `GET`) that arrives without the session cookie is answered with **a page of planeter's own that sends nothing, sets no cookie and moves on by `<meta http-equiv="refresh">`** — the mechanism of the provider callback (Amendment 3), already seen in a real browser. The next request starts on planeter's own page, so the browser sends the `Strict` cookie: the signed-in person lands where they were going; a signed-out one meets the same page as before, one hop later. **Nothing is weakened** (no cookie becomes `Lax`; no state changes on a `GET`); the hop page says nothing about the target (a private repository and one that is not there give the same hop); **the hop sets no CSRF cookie, so the one already in the browser is no longer replaced (IS-99 ends with it)**. Browsers that do not send the `Sec-Fetch-*` headers get what they get today. *Look:* `tools/browser-gate`, which already has a second site: a link from it to a private repository, signed in and signed out, in real Chrome (CI), and a form open in another tab still accepted after the arrival.
3. **IS-111, the first start's rewrite said and made safe.** Before it drops anything, the first start of a version that rewrites the file **checks that the disk has room for it** (at least the file's size, as the notes advise) and, if not, **refuses to start with one sentence and nothing changed**; it **prints one line when it rewrites** and one when it is done. *Look:* a copy of a larger database (hundreds of MiB) on a small tmpfs: refused with nothing changed; on enough room: the lines and the time, measured once, capped. *Note:* reading free disk needs `libc` (already in the lock) as a direct dependency declared at the root (IS-89): **I approve it for this use, in one small function, and the team reports its tree.**
4. **IS-86, the client's remedy by quota.** One sentence per quota, chosen by the answer's `quota`, in English and Japanese. *Look:* each of the three quota refusals against a real server, the sentence read.
5. **Documents:** RELEASING's tag-commit rule names gate scripts that CI and the review tier also run; RELEASING's list of test files `planeter-web` leaves out is four; `docs/accounts.md` says what 0.12.1 changed for a link from another site.
6. **A measured run with sui-id 0.97.1 (IS-109), no code:** the owner's sui-id installed from its release; planeter's account pages and a first sign-in in real Chromium, with a second factor and on the consent page, **declined and approved**. **Firefox and Safari are not on this machine: the report says so, and the owner may run the same script elsewhere.** The result is a ledger row (ID-17) and a reply to sui-id (they asked for it).
7. **The looks as tools:** the upgrade look (`t7a`) and the pages look (`t7b`) of 0.12.0 become `tools/upgrade-look/` and are run in CI where CI can (the pages on the built image), and by hand on the candidate binary otherwise. **The next releases' upgrade looks start from them.**

**Out, and where each goes:** IS-101 (views that say nothing about a failed check: a design with a cost, not a patch); IS-96 (a provider recency: an OIDC change, with 0.14 or later, designed first); IS-85 (the client's size sentences: to be measured first); prikk 0.64.0 as the floor (no need yet: below); IS-91 (a seccomp profile of our own: its own release); anything that adds a setting or a page.

**Evidence and size:** the **release tier once** (product code changes: templates, a middleware, a start-up check, client words), CI on every commit, the rehearsal **not** needed (no change to the release chain); the Japanese: about ten messages, one reading by me. **No schema change; no floor change; the notes say "no action needed to upgrade".**

## 0.13.0 — *the storage under everything, rebuilt behind one interface, with no change of what anything does* (RFC 016 stage 1, SQLite only)
**Why this and why before PostgreSQL and step 3** (the owner's, D-168/D-169): every table step 3 adds would otherwise be ported twice, and a second engine is what proves the interface. **The main risk is a race that the single lock hid** (RFC 016 Threats): so the work is **ordered so that each step can be stopped**, and **the lock is not removed in this release**.

**In, in this order, each step its own reviewed package:**
1. **The audit (no code):** every place that holds the lock over more than one statement or reads and then writes (`change.rs` and the rest), each with its atomic operation named; the call inventory of D-6 (which database call runs on which thread). **Reviewed by me before any code: it decides what the interface must contain.**
2. **The interface of whole operations and the engine crate** (`planeter-store` the interface and records, `planeter-store-sqlite` the engine; the account, token, session and event records move down from `planeter-auth`; no crate but the engine names `rusqlite`; the layering gate enforces it, and **a layering test is added first, red**).
3. **The conformance suite** (D-4) with two callers racing, on SQLite, in CI; **the in-memory implementations retired where in-memory SQLite serves**.
4. **Versioned, forward-only, small, re-runnable migrations** (D-5): the first adopts every database an earlier release made; a server **refuses a database newer than it knows**, in a sentence. *This is the step that touches every installation:* **the upgrade look runs on real data from 0.12.1 before the candidate is asked for**, and the notes' backup instruction is the first line.
5. **Nothing else:** **more than one connection is not in 0.13.0.** It is stage 1's own last step, to be measured before and after and shipped only once the audit's sequences are atomic without the lock; **it is a release of its own (number unpromised), or it waits for the audit to say it is worth it.**

**Out:** PostgreSQL (stage 2: own release; its dependency tree is reported first), MariaDB, several instances, RFC 014 step 3, anything a person can see. **The notes of 0.13.0 say: "nothing changes for you; back up first" — and the look proves it.**

**Evidence:** the audit; the conformance suite red-green with a planted race; the upgrade look from 0.12.1 and from 0.12.0 (two paths) on real data; **page-by-page equality** (the pages and API of a seeded installation before and after: byte-identical bodies for the same requests, apart from what a clock or a random id makes); the release tier; a rehearsal only if the release chain changes (it should not).

## After these, in this order of intent (no numbers promised)
PostgreSQL (RFC 016 stage 2) → MariaDB → RFC 014 step 3 (provisioning, a collaborators page) → IS-96 with IS-101 as one design pass on "what a signed-in person and a failed repository are told" → a seccomp profile of our own (IS-91) → several instances. **The prikk floor moves** when planeter needs something of prikk or when 0.63.0 falls out of prikk's care: **0.64.0's gifts are not needed** (the lock id is read by words too; the checkout lock and the mode fix are in commands we do not run; a partial restore refused by `verify` is good but is in what prikk does for itself). **In 0.12.1 and 0.13.0 the notes say: 0.64.0 is tried in CI; do not take it as a reason to upgrade.**

## Questions for the owner
1. **Is 0.12.1 as a patch right, with the cross-site hop (item 2) inside it?** It is the one item that touches how a sign-in is used; it keeps every cookie `Strict` and every `GET` read-only. If you would rather not touch it in a patch, it goes to 0.14 and 0.12.1 is items 1, 3, 4, 5, 6, 7.
2. **Is "0.13.0 = stage 1 without more than one connection" right?** It keeps the riskiest step apart; the price is one more release before PostgreSQL.
3. **Do you accept one more release tier for 0.12.1 (about 105 minutes of capped, niced work) and one for 0.13.0?** The alternative is to fold 0.12.1 into 0.13.0: fewer tiers, but then a storage release carries fixes it does not need.

My recommendation: **yes, yes, yes.** Time: 0.12.1 is days of work with the looks as tools; 0.13.0 is weeks, and its audit is the step to watch.
