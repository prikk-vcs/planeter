# planeter — dependency policy and supply-chain ledger

| | |
|---|---|
| Document | The rules that produced planeter's dependency tree, and the record of every supply-chain decision (accepted with its measured cost, rejected with its reason), so settled battles are not re-fought and new ones are decided the same way. |
| As of | 2026-10-29 (lock: 189 crates; −25 for the `aws_lc_rs` backend, see the ledger; no advisory ignore) |
| Basis | RFC 010 (D-3 supply-chain gate at project events, D-4 triage ladder, D-5 pinned build chain); RFC 001 (the sandboxed-subprocess pattern), threat model `T-11` (supply chain) and `C-8` (egress), `deny.toml`, `.cargo/audit.toml`, the 0.1.0–0.2.0 review packages |

## Rules

1. **Measure before commit.** Any manifest change is a visible, separate step: build with the candidate,
   count the lock (`grep -c 'name = ' Cargo.lock`), run `cargo deny check` and `cargo audit`, and report
   the delta *before* the commit that adopts it, in the form "N → M crates (+K); deny: …; audit: …;
   new licenses: …". A scratch measurement never rides inside a larger command.
2. **Licenses are an allow-list** (`deny.toml`): Apache-2.0, MIT, Apache-2.0 WITH LLVM-exception,
   Unicode-3.0, MPL-2.0 (file-level copyleft; enters via ammonia's CSS parser), BSD-3-Clause (axum's
   `matchit`), ISC (`aws-lc-rs`, `aws-lc-sys`, `untrusted`, `simple_asn1`); Zlib for the crate `foldhash` only (`rusqlite` → `hashlink` → `hashbrown`; permissive, OSI-approved, compatible with Apache-2.0; an exception, D-74). Adding one is a decision request to the owner with the
   crate, the path by which it enters, and why the license is compatible with Apache-2.0.
3. **Advisories are not ignored, except scoped and justified in both files** (`deny.toml` with a
   `reason`, `.cargo/audit.toml`). **There is no standing ignore** (since 2026-10-29): the one that
   existed, RUSTSEC-2023-0071 (Marvin, `rsa`), was retired by removing the crate from the tree, not by
   arguing about reachability (see "Supply-chain triage record"). An ignore is re-examined at every
   dependency change that touches its path.
4. **Prefer a confined subprocess to an in-process client** when the capability is a whole protocol
   stack: prikk (the VCS) and curl (outbound HTTPS) run under bubblewrap with `--unshare-all --clearenv`,
   read-only system view, and only the mounts they need. An in-process TLS/SSH/HTTP stack is adopted
   only when the subprocess pattern cannot express the requirement.
5. **Keyless, unsafe-free, gated.** `#![forbid(unsafe_code)]` in every crate except `planeter-store`, which has one `unsafe` block (`space.rs`, the free room of a filesystem, IS-111; the crate root `deny`s it and `tests/unsafe_scan.rs` keeps it one); no crate may bring a
   signing path for prikk history (ENF-2 checks the built artifacts); the layering gate refuses a lower
   crate depending on an upper one.
6. **`--locked` everywhere**; the lock is committed; a stale lock in a push is a bug (it happened once).
7. **A dependency is declared once, in the root `Cargo.toml`'s `[workspace.dependencies]`** (every member's, of every kind, external and internal; a
   member says `workspace = true`). The root holds the source and version (and `path` for an internal crate) and `default-features`; where any user
   turns default features off, the root says `default-features = false`. A member names the features it needs. **The one exception:** a feature that is
   a decision of the project and not a crate's need is named at the root, with the comment that records the decision (`rusqlite`'s bundled SQLite; the
   `aws_lc_rs` backend of `jsonwebtoken` and `rustls`, and `ureq`'s provider and roots, D-50). `pin-check` refuses a member entry with a `version`,
   `path` or `git` of its own, naming the file and line. It also fails when an internal crate's `version` at the root is not
   `[workspace.package]`'s (IS-103). **No dependency is renamed** (`package = …`): the layering gate finds a dependency by its name and refuses
   a rename in the root `Cargo.toml`.

## When the gates run (RFC 010 D-3)

`cargo deny check` and `cargo audit` must exit 0 at each **project event**, not on a clock:

- **(a)** every push and pull request (`ci.yml`, job `supply-chain`);
- **(b)** every release (the `gates` job of `release.yml`);
- **(c)** every prikk re-baseline;
- **(d)** every RFC disposition checkpoint (accepted, done, superseded, withdrawn, deferred), where the
  architect runs both against a freshly fetched advisory database;
- **(e)** whenever the owner asks.

A checkpoint may leave a durable CI record with the manually dispatched `supply-chain.yml`
(`workflow_dispatch` only: no schedule, no secrets, `contents: read`). The result is one line in STATUS;
red becomes an issue-register entry. This detects an advisory at the next event, not during a quiet period.

## The build chain is pinned and checked (RFC 010 D-2, D-5)

`tools/floor-check` fails unless `MIN_PRIKK_VERSION`, `PRIKK_VERSION` in `release.yml` and in `ci.yml` (the prikk the client's tests install)
and `ARG PRIKK_VERSION` in the `Dockerfile` are one `X.Y.Z`. **The prikk binary is pinned by checksum (IS-102):** see "The prikk archives"
below. The base image of the `Dockerfile` is `debian:trixie-slim` by digest (D-51), and the
release workflow runs the image and checks the binary's glibc needs against it before any push (`tools/glibc-check`). `tools/pin-check` fails on any workflow `uses:` that
is not a 40-hex commit SHA, any `image:` or Dockerfile `FROM` without a digest, and any toolchain named by
channel. It also fails when the `toolchain:` inputs across the workflows are not one and the same version
(CI, the manual checkpoint and the release build with **one compiler**, `1.99.1`), and when a `runs-on` or
matrix `os` names a moving label (`*-latest`): runners are named (`ubuntu-24.04`,
`ubuntu-24.04-arm`). **The declared minimum compiler** (`rust-version` in the root `Cargo.toml`, `1.89.0`,
IS-32) means: the lowest stable compiler that builds the whole workspace with `--locked`. The language needs 1.88 (let-chains; measured: 1.85 and 1.87
fail on them); since 2026-11-13 a dependency sets the floor: `rusqlite` 0.41 declares 1.89.0 (measured: `cargo +1.89.0 check --workspace --locked` passes, 1.88.0 is refused up front). It is proved by the `msrv` job of `ci.yml`, which runs `cargo check --workspace
--locked` on exactly that compiler. That job is the one named exception to "one compiler": `pin-check`
fails unless its `toolchain:` equals `rust-version`, and fails if a declared minimum has no `msrv` job.
Raising the minimum is a reviewed change to `rust-version` and the job together; nothing is rewritten to
make an older compiler work. Both gates run in `ci.yml` and in the release `gates` job. **A pin is changed only by
a reviewed change that names the upstream diff**; `docs/RELEASING.md` has the pre-tag review step and the
release dry run and the rehearsal. **The gate tools are pinned too (IS-58, 2026-11-14):** `cargo-deny` and `cargo-audit` are installed
by the three workflows as `cargo install <tool> --version X.Y.Z --locked`, one command each, the same versions everywhere, and `pin-check`
fails on any other `cargo install` in a workflow. They used to be "current on purpose, so they can read the advisory database"; the cost of
that was a tool update that could change a gate's verdict silently, whereas an old tool that cannot read a new database fails **loudly**
(the gate goes red; `.git-exclude/review-requests/gate-tools-pin-review-request.md` shows it on `cargo-audit` 0.21.2: "unsupported CVSS version: 4.0", exit 1). A pin moves at the
pins review of each release, with the tool's release notes read, its advisories read, and both versions run against a fresh database. Deliberately
out of the gate's scope: the content of a named runner image, which GitHub updates in place, and the tools' own dependencies (covered by `--locked`,
the tool's own lock).

### The prikk archives (IS-102)

`prikk.sha256`, at the repository's root, holds the expected SHA-256 of **every prikk release archive this repository downloads** (Linux x86_64 and
aarch64, macOS arm64, Windows x86_64) and says for which version (`# prikk X.Y.Z`). `ci.yml` and the `Dockerfile` (and, through the image,
`release.yml`) check each download against it before unpacking; the `.sha256` published beside the asset is no longer asked, because it finds a
damaged download and not a replaced one. `pin-check` fails on a download of prikk that is not checked this way, on an archive with no value, and on a
list made for another version than `PRIKK_VERSION`. The values are in that file and nowhere else.

**When `PRIKK_VERSION` moves, the list moves in the same change.** For each archive: download it, compute `sha256sum`, and compare the result with
two statements of the release itself, the `.sha256` beside the asset and the asset's `digest` in GitHub's API
(`gh release view X.Y.Z --repo prikk-vcs/prikk --json assets`). All three must be equal. This is trust on first use: it holds that what we build
with is what the release carried on the day the values were written, not who built it.

| version | written | how | build attestation |
|---|---|---|---|
| 0.63.0 | 2026-12-05 | the four archives downloaded; `sha256sum`, the published `.sha256` and GitHub's asset digest equal for each | **none**: GitHub's attestation API answers 404 for each of the four digests. The release is not marked immutable, so its assets can be replaced |
| 0.69.0 | 2026-12-20 | the four archives downloaded; `sha256sum`, the published `.sha256` and GitHub's asset digest equal for each | **none**: GitHub's attestation API answers 404 for each of the four digests. The release is not marked immutable (`isImmutable: false`), so its assets can be replaced. **Not the release's floor: replaced by 0.70.0 before the tag** (a floor for a while in this history) |
| 0.70.0 | 2026-12-26 | the four archives downloaded; `sha256sum`, the published `.sha256` and GitHub's asset digest equal for each | **none**: GitHub's attestation API answers 404 for each of the four digests. The release is not marked immutable (`isImmutable: false`), so its assets can be replaced. **Not the release's floor: replaced by 0.71.0 before the tag** (the floor of 0.14.0 and 0.15.0) |
| 0.71.0 | 2026-12-28 | the four archives downloaded; `sha256sum`, the published `.sha256` and GitHub's asset digest equal for each | **none**: GitHub's attestation API answers 404 for each of the four digests. The release is not marked immutable (`isImmutable: false`), so its assets can be replaced |

### The release chain trusts GitHub-owned actions only (RFC 010 D-11)

The five third-party pins that lagged upstream (IS-35: `docker/setup-qemu`, `setup-buildx`, `login`,
`build-push-action`, and `attest-build-provenance` two majors behind) and the single-maintainer
`dtolnay/rust-toolchain` were **retired, not updated**: the toolchain is installed by the runner's `rustup`,
the image is built natively per architecture with the runner's `docker`/`buildx` and a BuildKit image pinned by
digest (`moby/buildkit` v0.34.2), the registry login is `docker login --password-stdin`, and attestation is
`actions/attest` v4.2.2 (SHA `1e69f48a…`, `create-storage-record: false`). What is left outside the
repository: GitHub's `actions/checkout`, `upload-artifact`, `download-artifact`, `attest`, one BuildKit image, the
base image and the runners' own tools. `pin-check` enforces the shape: no `uses:` outside `actions/`; an
undigested `docker buildx create` image, `docker run` or `docker pull` fails; a `docker login` must read the
token with `--password-stdin` and run only on a tag push or in a rehearsal; no `secrets.*`/`github.token`
expression inside a script. Updating a remaining pin follows RFC 010 D-9 (see `docs/RELEASING.md`).

### The rehearsal cannot reach the real package (RFC 010 D-10)

`release.yml` has a `rehearsal` dispatch mode that logs in to ghcr, pushes and attests, but only to
`ghcr.io/prikk-vcs/planeter-rehearsal:rehearsal` (and, for the tarballs, attests copies named
`rehearsal-<name>`). `pin-check` makes that structural by failing when: a step naming the real image
`ghcr.io/prikk-vcs/planeter` lacks `github.event_name == 'push'` in its (or its job's) `if`; a step names both
the real image and the rehearsal package; a step naming the rehearsal package, or conditioned on
`rehearsal`, lacks `inputs.mode == 'rehearsal'` or can also run on a tag push (`github.event_name == 'push'`
or `||` in its `if`); a rehearsal step pushes anywhere but the rehearsal package; or a rehearsal step names
a `gh release`, `git tag`/`git push`, `cargo publish`/`login` or crates.io command or action. Each rule has a
planted-failure test. **Footprint of a rehearsal (owner-accepted, O-5):** one additional private package,
and attestation records for the rehearsal artifacts that live in the public transparency log permanently,
labelled `rehearsal` in their subject name. Its run id is recorded with any change to the release chain.

## Ledger — accepted

| Date | Crate(s) | Cost (runtime crates) | Notes |
|---|---|---|---|
| 2026-09-16 | `serde`, `serde_json` (driver JSON) | baseline 22 | RFC 001 |
| 2026-09-16 | `ammonia`, `pulldown-cmark`, `axum` 0.8, `tokio` | 22 → 114 | the correct-sanitizer cost (html5ever, `url`→`idna`→`icu`); owner-approved standard stack |
| 2026-09-23 | `argon2`, `sha2`, `subtle`, `base64ct` | +15 | auth crypto behind the RFC 002 seams |
| 2026-09-23 | `rusqlite` (bundled) | +16 | persistent store, one shared `SqliteDb` |
| 2026-09-23 | `askama` 0.13 | +6 | compile-time, auto-escaping templates for the browse UI |
| 2026-09-24 | `jsonwebtoken` 10 (`rust_crypto`, no default features) | 151 → 200 (+49) | OIDC verification; no `ring`/`aws-lc`; RUSTSEC-2023-0071 scoped ignore (rule 3) |
| 2026-09-24 | `jsonwebtoken` `use_pem` (dev-dependency only) | +11 test-only (lock 211) | parses the ES256 fixture key in tests; brings `simple_asn1` (ISC) |
| 2026-10-15 | `ammonia` 4.1.4 → 4.2.3, `yoke-derive` 0.8.3 → 0.8.4 (advisory fix, **lock-only**) | 211 → 211 (+0); 12 version bumps (`ammonia`, `cssparser`, `html5ever`, `markup5ever`, `phf`, `phf_codegen`, `phf_generator`, `phf_shared`, `string_cache`, `string_cache_codegen`, `web_atoms`, `yoke-derive`); deny: advisories, bans, licenses, sources ok; audit: 0 vulnerabilities; new licenses: none | RUSTSEC-2021-0157/-0158 and a yanked crate; `Cargo.toml` unchanged (`ammonia = "4"`), no ignore added; sanitizer behaviour pinned by `planeter-web/tests/sanitize_advisories.rs` on both versions |
| 2026-10-18 | `ammonia` 4.2.3 → 4.2.4 (advisory fix, **lock-only**) | 213 → 213 (+0); one version bump (`ammonia`: version and checksum lines only; no other crate moved); deny: advisories, bans, licenses, sources ok on a freshly fetched database; audit: 0 vulnerabilities (database `999ec89`, 1,338 advisories); new licenses: none | RUSTSEC-2026-0373 (`url(` matched case-sensitively under `filter_style_properties`); not reachable under `ammonia::clean` defaults; `Cargo.toml` unchanged, no ignore added; regression tests in `planeter-web/tests/sanitize_advisories.rs`. (The 211 → 213 since 2026-10-15 is the two `tools/*` workspace crates, not a dependency.) |
| 2026-10-23 | `askama` 0.13 default features trimmed (`default-features = false`, `features = ["derive", "std"]`), **manifest change** | 213 → 212 (−1: `basic-toml`; the `serde`/`serde_derive` edges only `askama_derive` and `askama_parser` held are dropped, `serde` stays for other crates); deny: advisories ok on a freshly fetched database; audit: no `basic-toml` warning | RUSTSEC-2026-0374 (`basic-toml` unmaintained, reached through `askama_derive`'s optional `config` feature, which `planeter-web` does not use: no `askama.toml`). RFC 010 D-4 rung 2, so no ignore; the comment on the dependency line says to re-enable `config` only if an `askama.toml` is needed and the advisory is resolved. Evidence: the whole test suite and the compile (no template uses a feature the trim removed) |
| 2026-10-21 | `tokio` `signal` feature in the `planeter` binary (graceful shutdown, RFC 004 part 2 T0b), **manifest change** | 212 → 214 (+2: `signal-hook-registry` 1.4.8, `errno` 0.3.14; `libc` and `windows-sys` were already there) | measured before adoption: deny 0 (advisories, bans, licenses, sources ok), audit 0 (214 crates, 1,348 advisories); both crates `MIT OR Apache-2.0`; `signal-hook-registry` is the signal registry tokio itself builds on (`vorner/signal-hook`), a 21 KB crate (48 KB of source) that uses `unsafe` internally, as installing a signal handler requires (planeter's own crates stay `forbid(unsafe_code)`); `errno` 12 KB, a handful of `unsafe` blocks around `errno` access; no `libc`-free safe alternative exists, and a hand-written one would need `unsafe` in planeter |
| 2026-10-21 | `futures-core` as a direct dependency of `planeter-web` (the `Stream` trait of the spool-file body), **manifest change** | 214 → 214 (+0: already in the lock through `axum`) | a body that reads the artifact in chunks needs the trait's name; no new crate |
| 2026-10-29 | `jsonwebtoken` 10.3.0 → 11.1.0, backend `rust_crypto` → `aws_lc_rs` (`planeter-auth`; the `planeter-web` dev-dependency too), **manifest change** (D-50) | 214 → 189 (−25: 36 crates out — `rsa`, `crypto-bigint`, `p256`, `p384`, `ecdsa`, `elliptic-curve`, `primeorder`, `ed25519-dalek` and the rest of that tree, and `jsonwebtoken` 10.3.0 itself — and 11 in: `aws-lc-rs` 1.19.0, `aws-lc-sys` 0.47.0, `untrusted`, `cmake`, `dunce`, `fs_extra`, `jobserver`, `zeroize_derive`, `getrandom` 0.4.3, `r-efi`, `jsonwebtoken` 11.1.0); deny: advisories, bans, licenses, sources ok with **no ignore** (fresh database); audit: 0 vulnerabilities (189 crates); new licenses: none needing a new allow (MIT-0, CC0-1.0 and LGPL-2.1-or-later occur only as one choice of an OR expression) | retires RUSTSEC-2023-0071 (ignore removed) and RUSTSEC-2026-0387 by removing the crates; adds a C library (`aws-lc-sys`, built with `cmake` and `cc`) to the server; binary +2 MB |
| 2026-11-22 | `url` 2.5.8 → 2.5.9 and `form_urlencoded` 1.2.2 → 1.2.3 (advisory fix, **lock-only**) | 214 → 214 (+0); two version bumps (`url` and `form_urlencoded`: version and checksum lines only; `form_urlencoded` because `url` 2.5.9 requires `^1.2.3`; same repository, published the same day; no other crate moved); deny: advisories, bans, licenses, sources ok on a freshly fetched database (HEAD `248aea09`); audit: 0 vulnerabilities (database `248aea09`, 1,560 advisories; 1 vulnerability found on the lock before); new licenses: none (`form_urlencoded` is MIT OR Apache-2.0, as `url`) | RUSTSEC-2026-0592 (`Url::origin()` overflowed the stack on nested `blob:` URLs; patched in 2.5.9); not reachable: no crate in the tree calls `Url::origin()` (see the triage record); `Cargo.toml` unchanged, no ignore added |
| 2026-11-25 | `icu_normalizer` 2.1.1 as a direct dependency of `planeter-auth` (`default-features = false`, `features = ["compiled_data"]`; RFC 014 D-4: Unicode NFKC before a password is counted, checked and hashed), **manifest change** | 214 → 214 (+0: already in the lock through `url` → `idna` → `idna_adapter`; `cargo tree -p planeter-auth` gains the subtree, the lock gains one line, the dependency edge of `planeter-auth`); the default features (`utf8_iter`, `utf16_iter`) would have added three crates (`utf16_iter`, `utf_types`, `write16`) and are off; licence Unicode-3.0 (already on the allow-list); deny: advisories, bans, licenses, sources ok | measured before adoption (the lock, `cargo tree` before and after, `cargo deny check`); the normalizer is the one `idna` already uses, so no second Unicode implementation enters the tree |
| 2026-11-25 | **data, not a crate:** `crates/planeter-auth/data/common-passwords.txt` (RFC 014 D-4, compiled in with `include_str!`, no network) | 1,197 entries, 19 KB | **source:** SecLists, `Passwords/Common-Credentials/100k-most-used-passwords-NCSC.txt` at commit `1a7bb9127eca9e6ff2fc0301c597fe6e16a0cb56` (2025-11-19), fetched 2026-11-25, sha256 `c2e56968…c576e0` as fetched; **licence:** MIT (the SecLists repository). **Provenance caveat, stated:** the file is the UK NCSC's list of the 100,000 most-used breached passwords, and the NCSC's own copy is no longer served (404 on 2026-11-25), so I could not re-read its licence at the source (I recall it as the Open Government Licence, and have not shown it); what is recorded is the licence of the repository that distributes the file. Kept: entries of 12 or more characters after NFKC and lowercasing, without duplicates (a shorter entry can never be a valid password, so it could never matter). Refreshing it is a reviewed change of the file |
| 2026-12-03 | `pin-project-lite` 0.2.17 → 0.2.19 (a yanked crate, **lock-only**) | 214 → 214 (+0); one version bump (`pin-project-lite`: version and checksum lines only; no other crate moved); deny: advisories, bans, licenses, sources ok on a freshly fetched database (HEAD `95ffa3a6`, 2026-12-03; `cargo-deny 0.20.2`); audit: 0 vulnerabilities (database `95ffa3a6`, 1,596 advisories; `cargo-audit 0.23.0`); new licenses: none (`MIT OR Apache-2.0`, as before) | `cargo deny` said `error[yanked]` for 0.2.17: every version through 0.2.18 is yanked on crates.io and 0.2.19 (published 2026-12-02, one day before this update; the policy has no minimum age and the yank of everything older leaves no other choice) is the only version that is not. Its notes describe macro-parsing fixes (code that `pin-project` rejects, a drop-guarantee case, checks that could be bypassed). **Reachability:** only as a build-time macro of our dependencies (`cargo tree -i pin-project-lite`: `axum`, `axum-core`, `futures-util`, `http-body-util`, `hyper`, `hyper-util`, `tokio`, `tower`); no crate of ours names it, and the tree has the same shape before and after. `Cargo.toml` unchanged, no ignore added |
| 2026-12-08 | `serde_json` 1.0.151 → 1.0.157 (two advisories published after 0.12.0, **lock-only**) | 214 → 214 (+0); one version bump (`serde_json`: version and checksum lines only; no other crate moved; `Cargo.toml` unchanged, no ignore added); deny: advisories, bans, licenses, sources ok on a freshly fetched database (HEAD `b5747e8`, 2026-12-07 23:07 +0100; `cargo-deny 0.20.2`); audit: 0 vulnerabilities (same database, 1,627 advisories; `cargo-audit 0.22.2` on the development machine, CI pins 0.23.0); new licenses: none (`MIT OR Apache-2.0`, as before) | RUSTSEC-2026-0649 (deserializing a `RawValue` from a `Map` skips JSON validation) and RUSTSEC-2026-0650 (a crafted input with `RawValue` parsed into a `Value` bypasses the nesting limit of 128 and can overflow the stack); both fixed in 1.0.157 (a patch release inside `"1"`; 1.0.152 to 1.0.155 lie between). **Reachability (read, `grep` of every `serde_json::from_*` outside tests):** no `RawValue` anywhere in our code, so -0649 has no path; the request bodies of the server are read into typed structs (`CloseBody`, `NewWire`, `ConfirmWire`, `MetaWire`, the review bodies), never a `Value`; a `Value` is parsed from the sign-in provider's answers (`planeter-auth/src/oidc.rs`) and from prikk's own output (`planeter-prikk/src/cli.rs`, our own subprocess), and the client reads the answers of the server its user named. So -0650's residual is a stack overflow by a hostile provider or a hostile server, not by a request to this server. 0.12.0 as released carries it (IS-113); the notes of 0.12.1 say so |
| 2026-12-08 | `libc` 0.2.189 as a direct dependency of `planeter-store` (`cfg(unix)`; the one `statvfs` call that asks the filesystem for its free room before the first start of 0.12 rewrites the database file, IS-111), **manifest change** | 214 → 214 (+0: `libc` is already in the lock through `tokio`, `mio`, `socket2`, `getrandom`, `signal-hook-registry`, `errno`, `parking_lot_core`; the lock gains one edge, `planeter-store` → `libc`, and no crate or version moves) | the free-room check is the reason (`VACUUM` may need twice the file; a short disk must say so before anything is dropped, not fail in the middle); a `df` subprocess was the alternative and is worse (a program the server must find, output it must parse). **One `unsafe` block** in the workspace, in `planeter-store/src/space.rs`, held to one by `crates/planeter-store/tests/unsafe_scan.rs` (no `unsafe` elsewhere under `crates/*/src`, every other crate root keeps `#![forbid(unsafe_code)]`, `planeter-store`'s root has `#![deny(unsafe_code)]` with one `#[allow]` on the one function). No new licence (`MIT OR Apache-2.0`), no new crate to review |
| 2026-12-12 | `serde`, `serde_core`, `serde_derive` 1.0.229 → 1.0.230 (three yanked crates, **lock-only**) | 214 → 214 (+0); three version bumps (version and checksum lines only; no other crate moved); deny: advisories, bans, licenses, sources ok on a freshly fetched database (HEAD `9af89d8`, 2026-12-11; `cargo-deny 0.20.2`); audit: 0 vulnerabilities (same database, 1,641 advisories; `cargo-audit 0.22.2` on the development machine, CI pins 0.23.0); new licenses: none (`MIT OR Apache-2.0`, as before) | `cargo deny` said `error[yanked]` for all three. Yanked by their maintainer on 2026-12-08 because `serde_core` declared an older Rust than the `serde_derive` it pins can build with ([serde-rs/serde#3088](https://github.com/serde-rs/serde/issues/3088), [#3141](https://github.com/serde-rs/serde/issues/3141)); **not a security yank**. Our minimum compiler, 1.89.0, is above both. 1.0.230 also drops `#[automatically_derived]` on inherent impls. **Reachability:** run-time or build-time dependencies of much of the tree (`cargo tree -i serde_core`: `axum`, `serde`, `serde_json`, `serde_path_to_error`); `cargo tree` for the workspace has the same shape before and after, the three version numbers apart. `Cargo.toml` unchanged, no ignore added |

## Supply-chain triage record

| Advisory | Crate path | Reachable? How shown | Decision | Evidence |
|---|---|---|---|---|
| RUSTSEC-2023-0071 (`rsa`, Marvin timing side channel on private-key operations) | `jsonwebtoken` `rust_crypto` → `rsa` | Not by planeter's code: verification only; no RSA private key exists in the process (pinned by `crates/planeter-auth/tests/no_signing_in_production.rs`) | Was ignored (owner, 2026-09-24); **retired 2026-10-29 (D-50)** by removing the crate | `Cargo.lock` has no `rsa`; `cargo deny` and `cargo audit` exit 0 with no ignore |
| RUSTSEC-2026-0387 (`crypto-bigint` 0.5.5, timing variability on secret integers) | `jsonwebtoken` `rust_crypto` → `p256`/`p384` → `elliptic-curve` → `crypto-bigint` | Only on ES256/ES384 *verification* with public keys; no private key in the process | **Backend switched**, not ignored (D-50): the crate leaves the tree | `Cargo.lock` has no `crypto-bigint`; `cargo deny` and `cargo audit` exit 0; the 30-row algorithm matrix (`crates/planeter-auth/tests/oidc_algorithms.rs`) behaves the same on both backends |
| RUSTSEC-2026-0533 (`ammonia` 4.2.4, mutation XSS: MathML text integration points and SVG `foreignObject` handled wrongly) | `planeter-web` → `ammonia` (`sanitize.rs`: `ammonia::clean`, the library's default configuration) | **Not exposed:** the advisory needs a raw-text tag (`title`, `textarea`, `xmp`, `iframe`, `noembed`, `noframes`, `plaintext`, `noscript`, `style`, `script`) allowed together with `math`/`svg`; the 75 default tags contain none of them (`style` and `script` are clean-content tags, removed with their content). The regression test `sanitize_advisories.rs` passes on 4.2.4 as well | **Updated, not ignored** (2026-11-14): `ammonia` 4.2.5 (lock only; 214 → 214 crates; no new licence) | `.git-exclude/review-requests/advisory-ammonia-review-request.md` |
| RUSTSEC-2026-0459 (`libsqlite3-sys` 0.30.1, bundled SQLite < 3.54.0 can return uninitialised page-cache memory when a database is opened together with a `-wal` sibling of a different page size) | `planeter-auth`, `planeter-store` → `rusqlite` 0.32 (`bundled`) | Not from a request: the only open of a path in production is `crates/planeter/src/main.rs` → `SqliteDb::open(PLANETER_DB)`, a file the operator names in a directory the server owns; an attacker would already need write access there (all other opens are `:memory:` or tests) | **Upgraded, not ignored** (2026-11-13, by the owner's standing rule 3): `rusqlite` 0.41.1 → `libsqlite3-sys` 0.39.1, bundled SQLite **3.54.1**; lock 214 → 214 crates (+`foldhash`, `rsqlite-vfs`, `sqlite-wasm-rs`; −`ahash`, `zerocopy`, `zerocopy-derive`); the declared minimum compiler rises 1.88.0 → 1.89.0; no source line changed; **new license Zlib** (`foldhash` 0.2.0 ← `hashbrown` 0.17 ← `hashlink` 0.12 ← `rusqlite`): allowed for that one crate only, by the owner's decision (D-74, 2026-11-14), as a `[[licenses.exceptions]]` entry in `deny.toml`; 0.41.1 rather than 0.42.0 (17 days and about 1.9 million downloads against 3 days and about 98 thousand; the same bundled SQLite and the same lock delta); an upgrade rehearsal (a database written by the released 0.5.0 server opened by the new build, and back) is in the review request | `.git-exclude/review-requests/advisory-rusqlite-review-request.md` |
| RUSTSEC-2026-0592 (`url` 2.5.8, stack overflow in `Url::origin()` on nested `blob:` URLs; patched in 2.5.9) | `planeter-core` → `url` (`egress.rs`); `planeter-web` → `ammonia` 4.2.5 → `url` (`sanitize.rs`: `ammonia::clean`) | **Not reachable:** the only dependents of `url` are `planeter-core` and `ammonia`; `planeter-core/src/egress.rs:126` calls `Url::parse` and then `scheme()`, `username()`, `password()`, `host_str()` and `port_or_known_default()`, never `origin()`; `ammonia` 4.2.5 (`lib.rs:2082`) calls `Url::parse(attr_val)` on the link attributes of sanitized text (a person's input reaches it) and then `scheme()` only, and its source has no `origin` anywhere; a nested `blob:` link is parsed and refused by the scheme list (the default allows no `blob`). No other crate of the tree depends on `url` | **Updated, not ignored** (2026-11-22): `url` 2.5.9 with `form_urlencoded` 1.2.3 (lock only; 214 → 214 crates; no new licence) | `.git-exclude/review-requests/url-advisory-review-request.md` |

## Ledger — rejected (do not re-propose without new facts)

| Date | Candidate | Why |
|---|---|---|
| 2026-09-23 | `ssh-key` (OpenSSH key parsing) | locks the unfixable `rsa` advisory into the lock with no scoping possible → hand-rolled ed25519 parser (fingerprints identical to `ssh-keygen -lf`) |
| 2026-09-23 | `maud`, `axum-extra` (cookies) | open advisories in their trees → askama + hand-rolled cookie helpers |
| 2026-09-23 | in-process `rustls` + `russh` (TLS and SSH transport) | +165 crates; cargo-deny licenses **and** advisories failing; russh's own advisory (RUSTSEC-2026-0154) plus `rsa` → **proxy-terminated TLS + host OpenSSH `ForceCommand`** (owner-ruled) |
| 2026-09-24 | `jsonwebtoken` 9 / `ring` or `aws-lc-rs` backends | +39 crates and a cargo-deny license failure → RustCrypto backend (owner-ruled). **History:** reversed 2026-10-29 (D-50, by the owner's delegation): the `aws_lc_rs` backend is now adopted (ledger above); the licences it needs (ISC, with BSD-3-Clause and MIT-0 in choice clauses) are permissive and were allowed |
| 2026-09-24 | `reqwest` / `hyper` + `rustls` (outbound HTTPS for OIDC) | reintroduces the rejected TLS tree → confined `curl` through the egress guard (owner-ruled) |

## Runtime prerequisites (not crates, but part of the supply chain)

prikk ≥ 0.71.0 — **tried with 0.71.0 (the floor and the image's prikk) and 0.72.0** (checksum-verified release asset in the image; the version pin refuses older; raised to 0.71.0 in 0.16.0 (the four archives checked 2026-12-28, see the table above), after 0.70.0 in 0.14.0 (2026-12-26: 0.61.0 to 0.69.0 stored a maintainer signature forged under a retired key's id from an altered archive or bundle (GHSA-mpvf-89j5-w9rv), and planeter accepts archives from people), after 0.69.0 earlier in 0.14.0 (2026-12-20; 0.69.0 lands a tag of an archive as a local tag, which 0.66.0 to 0.68.0 refused; from 0.68.0, 2026-12-19: the cause of IS-122 is retired upstream, `archive import --adopt` keeps unadopted history under `remotes/`, `verify` is steady beside a trust change), and to 0.63.0 in 0.12.0 (2026-12-04: format 10, the trust chain's anchor), from 0.60.0 to 0.62.0 earlier in the same line (2026-12-02: `init --repository-format` and `format show`, so that a repository keeps its format), and before that from 0.58.0 for release 0.11.0, 2026-12-01 (0.60.0 reports history received under an unadopted key as `received_unadopted`, exit 0; 0.58.0 and 0.59.0 failed the verdict instead), from 0.57.0 at the 0.58 re-baseline, 2026-11-19, and from 0.54.0 at the 0.57 one, 2026-11-14: from 0.57.0 new repositories are format 8, which 0.56.0 and earlier refuse),
bubblewrap, curl (SSO only). Each is named in `build-info.txt`, the release notes and RELEASING.
