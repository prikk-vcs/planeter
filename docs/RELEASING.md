# Releasing planeter

planeter releases an **application**: a bare version tag → `release.yml` → attested binaries + a
container image → a GitHub release. The `planeter-*` crates (nine until 0.4.0; `planeter-client` joined in 0.5.0, ten; `planeter-i18n` joined after it, eleven; `planeter-store-sqlite`, the storage engine of RFC 016, joined in 0.13.0, twelve) are **also** published to crates.io
after the release run is green, as an install path (`cargo install planeter`); `planeter-runner` is not
published until M4. **Tagging and publishing are owner-authorized.**

## Before the tag (the release-candidate commit)

1. **Immediately before the tag** (an advisory can appear between the release candidate and the tag, as RUSTSEC-2026-0373 did for 0.3.0): refresh the advisory database and run `cargo deny check` and `cargo audit` on the exact commit to be tagged.
   Gates green on `main`: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked
   -- -D warnings`, `cargo test --workspace --locked`, `cargo deny check`, `cargo audit`,
   `tools/enf2-symbol-check/check.sh`, and the two maintenance gates `cargo run --locked -p
   planeter-floor-check` and `cargo run --locked -p planeter-pin-check` (RFC 010 D-2, D-5). The
   supply-chain pair may also be run as a checkpoint with the manual `supply-chain.yml` workflow.
   **What CI runs (the `build` job) includes the tests that need prikk**: it installs the pinned prikk (`PRIKK_VERSION`, the floor; the same step and the
   same check against `prikk.sha256` as the `client` job) and runs `cargo test --workspace` with it, so a commit's real-prikk tests (the real-server, kill-point,
   delivery and creation tests that use no bubblewrap) run on the runner. **CI runs the tests that need bubblewrap too** (RFC 010 Amendment 3):
   the `build` job installs `bubblewrap`, lets `/usr/bin/bwrap` and no other program create the user namespaces that Ubuntu 24.04 otherwise
   withholds (an AppArmor profile), and sets `PLANETER_REQUIRE_SANDBOX`, with which a test that would skip for want of the sandbox fails. CI's
   system is Ubuntu, the family the image is built from. A green CI is still not a release's evidence.
   **The gates have four tiers and one script, `tools/gates.sh --tier commit|review|docs|release` (RFC 010 Amendment 1; the development-machine
   budget).** The budget limits what *running the project's tests and gates* may take from a developer's computer; it says nothing about what the
   server uses when it serves (RFC 011's cost model and the server's own admission settings, such as `PLANETER_PRIKK_MEMORY_BUDGET_MB`, govern
   that). **This does not relax the release procedure below: what a release requires is unchanged**, and the release tier is the same full set
   on a clean build. Every tier runs inside `tools/run-capped.sh`, with a **compiler that is the release's** (the pin of `ci.yml`, 1.99.1 today,
   never `stable` by accident: the script refuses with the `rustup toolchain install` command if it is missing), prints the compiler and the
   steps first and a table of every step's exit status, wall time and CPU at the end, and **cleans up on every way out** (it removes the worktree
   and the scratch it made, by their explicit paths, also after a failing step or an interrupt). A run is **immune to edits of the scripts meanwhile**: it copies itself and `run-capped.sh` into a private directory when it starts and runs from the copy (a shell reads a script as it goes, so a file rewritten on a shared working copy would otherwise be resumed in the middle of new text), names the file's hash in its log, and removes the copy when it ends.
   * **commit** (a developer, before pushing; where the developer is, incremental builds): fmt, floor-check, pin-check, clippy and the tests of
     the crates the diff touches (the whole workspace when `Cargo.toml`, `Cargo.lock`, `tools/`, `.github/` or the `Dockerfile` changed, **except `tools/i18n-sheet/`, which is
     its own package (`planeter-i18n-sheet`) and nothing wider**: a message's context line is a data file of that directory and every package that adds a message
     touches it; the touched crates' dependents are CI's to run). **The commit follows the tier's exit in one command** (`tools/gates.sh --tier commit && git commit …`).
     **The commit tier derives the readers and adds the rewrite look's step (IS-155, A3):** a test that reads a path outside its own crate belongs to the tier of every crate it reads (`planeter-prikk`'s scans read every crate's sources, `planeter-web` reads the binary's, `planeter-client` the web crate's, the tools' tests read the documents). The set is **derived from the test sources each time** (`derive_readers`: path literals that name another crate, a `read_dir` walk of `CARGO_MANIFEST_DIR/..`, `join("../..")` and its siblings; never a list by hand), **printed before the steps** with the reason, adds `-p <reader>` when a crate it reads is in the diff, and is a **failure when empty**. **The rewrite look (`sh tools/rewrite-look/gate.sh`) is a step** when a diff touches `crates/planeter-store-sqlite/src/{migrate,baseline,sqlite,upgrade,handle_keys}.rs`, `crates/planeter/src/operator_database.rs`, `tools/rewrite-look/` or any `crates/*/src` that names `pending_rewrite`, `rewrite_begin`, `rewrite_vacuum_error` or `bring_up_exclusive`; it is **skipped with its reason printed** where `unshare`, user namespaces, `python3` or `prikk` are not there (CI runs it on every push). `tools/gates.sh --tier commit --plan` prints, for a diff of the version and the documents only: `fmt`, `floor-check`, `pin-check`, `clippy`, `test` (the whole workspace: `Cargo.toml` and `Cargo.lock` are in the diff) and, **when the diff touches what the look drives,** `rewrite-look` as the sixth step.
   * **review** (the architect, or a team member, on someone else's commit): it **reads CI for that exact commit and refuses to go on unless it
     is complete and green** (`--no-ci` says so loudly), then runs **the sandbox tests of `planeter-prikk`, on the reviewer's own system** (CI runs every sandboxed test on Ubuntu; what this run adds is the real `bwrap` through the one layout function on another system, with its own `/lib`, `/lib64` and `/bin`. Derived, never listed by hand: the script takes, from the sources of the worktree, the test binaries of `planeter-prikk` that call `sandbox_gate::sandbox_works()` and runs `cargo test` for exactly those; it prints the set and its size first, and an empty set is a failure because the derivation is then broken; CI runs the whole workspace on the same commit, so what the reduced set leaves out is CI's evidence), cargo-deny and
     cargo-audit on a freshly fetched advisory database, `package-keys` (a second: see the release tier below), the sheet step, and what the change touches (`doc`, the 1.89.0 check and the publish
     dry run, ENF-2 and pin-check, by the diff). **The sheet step needs no file**: it generates a Japanese sheet from the worktree's own catalogs and checks
     it; `--sheet FILE` adds a check of that file (the reading sheet someone keeps), and a stale one is reported as "the supplied sheet does not match the
     catalogs", not as a failing step of the commit. It builds on one shared target keyed by compiler and `Cargo.lock` with `CARGO_INCREMENTAL=0`; **the
     shared target is a cache for the third-party dependencies and the disk, not for the workspace's own compile, and it is for the script's own fresh
     worktrees only** (cargo takes an artifact as current by file times, so an older checkout pointed at it is given another commit's binary): the script
     refuses it for anything that is not a worktree it made in that run. **A review's green is not a
     release's evidence.**
   * **docs** (`tools/gates.sh --tier docs --base EVIDENCE`; for a diff of documents only, on the evidence of a commit whose release tier is green and verified): it **refuses**, saying why and starting nothing, unless `git diff --name-only EVIDENCE..COMMIT` names only files under `docs/` and `rfcs/` and the root `CHANGELOG.md`, `README.md` and `ROADMAP.md` (and unless EVIDENCE is an ancestor of COMMIT); it reads CI for the commit, and runs fmt, floor-check, pin-check, deny, audit, doc, the sheet step, `package-keys` and **the test binaries that read those files** (derived: test sources that open a path under `docs/` or `rfcs/`, or the CHANGELOG, README or ROADMAP). **It is not a release tier and says so**: a tag commit may use it only when its diff from the evidence commit is documents only; one Rust file in the diff and it refuses and the release tier is run.
   * **release** (a release candidate and the tag commit): a **clean worktree and an empty target, always** (a shared target is refused), the
     pinned compiler **and** the 1.89.0 check, fmt, floor, pin, clippy, the test build, the workspace tests with prikk **three times in a row** and
     once without it, deny, audit, ENF-2, doc, the publish dry run, **`package-keys`** (for each of the twelve published crates since 0.13.0, eleven before, `cargo package --list`: the step fails if a listed file is named `*.pem`, `*.key`, `*.seed` or `*.p12` or holds `PRIVATE KEY-----`; a crate is never taken back from crates.io, so a private key, however throw-away, must not be in one; the two Rust files that held a test key as a string in earlier releases read it from a fixture the package leaves out since IS-76, so the step has no file it names and says every time, and any file fails it; a person still reads the package lists by eye, the step catches the one class that must never ship; **the file is `tools/package-keys/check.sh`, and CI's `build` job and the review and docs tiers run it too** since 0.12.0, whose release tier was the first to find a key in a package (`planeter-web`'s `tests/way_back.rs`) and was run twice because of it), the check of **the sheet the owner reads**, which `--sheet FILE` must name (the script
     refuses to start without it), and CI read as in the review tier; it removes everything it
     made, the 20 GiB included. A release candidate is built clean because the claim "this commit builds from nothing" can only be shown by an
     empty directory. **The publish dry run is also a job of CI, by dispatch** (`gh workflow run ci.yml` from `main`; job `publish-dry-run`, which runs on a dispatch only), for when the development machine cannot run it.
   **The log names its tools (IS-79):** the review, docs and release tiers print, with the path it resolved to, the version of `cargo-deny` and `cargo-audit`
   (compared whole with the pins of the gated commit's `ci.yml`: `0.20.20` is not `0.20.2`) and of the prikk first on `PATH` (never below the commit's
   `MIN_PRIKK_VERSION`; above it is allowed and said), a tool that is not the pin or a prikk below the floor stops the tier with one sentence, and the result
   line repeats the versions; the commit tier prints what it sees and refuses nothing.
   **Limits are derived from the machine** (`tools/run-capped.sh` prints what it chose and why): CPU quota a sixteenth of the cores' worth, 200–800 %
   (32 cores: 200 %; 64: 400 %): the heat measurement (RFC 010 Amendment 2) showed that the CPU-seconds of a tier hardly depend on the cap, so the cap changes
   the duty and not the work, that half of the earlier default cost a fifth more wall and ran cooler, and that **a quarter of it fails a test**, so **a quota
   below 200 % is refused** (exit 2, nothing run) unless `--allow-low-cap` is given (a one-core measurement that is not the test suite says it); memory the smaller of 16 GiB and 40 % of RAM, swap off; build jobs cores ÷ 4 between 2 and 8; `nice 10`; overridable by
   `--cpu`, `--mem`, `--jobs`, `--nice` or `RUN_CAPPED_CPU`, `RUN_CAPPED_MEM`, `RUN_CAPPED_JOBS`, `RUN_CAPPED_NICE`. Look at `uptime` first, and do
   not start one heavy job while another is running: the host is a person's machine, shared with other work.
   **Heat is a budget too (RFC 010 Amendment 2; the development machine, not the running service).** The budget has three parts: the **peak** (the cap above), the
   **duty** (how long the machine is kept hot: a tier that runs for an hour is an hour of heat, whatever its cap), and the **concurrency** (two heavy jobs
   at once, from different sessions, defeat a per-job cap). Concurrency is enforced: **`tools/run-capped.sh` takes a machine-wide lock** (`flock` on one
   file in `$XDG_RUNTIME_DIR`, else `$TMPDIR`, else `/tmp`), so **a second heavy job waits**, saying who holds it (the command and its age), and gives up
   after `--wait SECONDS` (`RUN_CAPPED_LOCK_WAIT`, default 5400) with exit status 3, having run nothing; the lock is held by the running process, so it is
   released on every way out, a kill of the job included; `--no-lock` is for the script's own tests and says so loudly; a plan (`--plan`) runs nothing and
   does not wait. **Everything heavy goes through the runner**: a single crate's tests (`tools/run-capped.sh --cpu 200 -- cargo test -p …`), a mutation run, a stress
   run, `cargo package`, not only the tiers. Duty is measured, not yet limited: **while a run is inside the runner, a sampler writes one line every ten
   seconds** (`RUN_CAPPED_SAMPLE_INTERVAL`, 0 turns it off) to `samples.tsv` in a directory the runner prints (beside the lock file; `RUN_CAPPED_SAMPLE_DIR`
   names another): the time, the 1-minute load, the CPU temperature (found in `/sys/class/hwmon` by sensor *name*: `k10temp`'s `Tctl`, else `coretemp`'s
   package, else `/sys/class/thermal`; none found: it says so once and the run goes on), the hottest NVMe's temperature, and the three processes using the
   most CPU **outside the run** (names only). At the end it prints one block: peak and mean load and temperature, the seconds above **the device's own
   reported limit minus 15 °C** where it reports one (an NVMe's `max`; `k10temp` reports none, and the block says no threshold was applied), and the names
   that were hot outside the run (which answers whether the gates are the heat). **The block changes no default and sets no limit**; a duty rule is
   derived from its data by the architect. The review tier is the **derived** set above and the docs tier exists so that a documents-only change is not paid
   for with a full test run. **The architect verifies a log instead of re-running it**: the header's commit, the snapshot hash of the runner, the exit codes of
   the table, the test counts, and CI for the commit; a run is repeated only when one of those is wrong or missing.
   **Loaded repeats** (`tools/repeat-under-load.sh`) are for a **new or changed test that uses timing, ports, processes or a terminal, and after
   an unexplained failure**, not a routine on every file: run them **confined** (`--confine 4 --workers 16`: the command and the workers share
   four cpus, so the heat stays within four cores and the command still has to wait for a cpu) and in small numbers (20). The measurement of the
   gates showed that a few niced workers on a many-core host expose nothing.
1b. **Languages.** Run `cargo run -p planeter-i18n-sheet -- --status` and list its lines in the release notes: for each signed-off language, how
   many messages are newer than its sign-off (they ship, flagged until a reviewer has read them; `docs/messages-and-languages.md`). Do not
   write the number into other documents. **CI makes the sheet** at every push (the `build` job, step "Japanese sheet"): the artifact `ja-sheet` of the run holds `sheet-ja.md` (the whole sheet, with the "since sign-off" column) and `status.txt` (the same lines as `--status`); a candidate's reading sheet is that artifact, so that nobody has to compile it on a busy machine.
2. `CHANGELOG.md` has a `## [X.Y.Z]` section for the release (the workflow refuses to publish
   without one).
3. `Cargo.toml` `[workspace.package] version = "X.Y.Z"` equals the tag (the workflow's first gate). **The version is changed in the root `Cargo.toml`
   only, in two places:** `[workspace.package] version`, and the `version` of each internal crate's entry in `[workspace.dependencies]` (the entries
   with a `path`). No member manifest holds a version, and each of those entries equals `[workspace.package] version` (`pin-check` holds both).
4. The prikk floor is current: `PRIKK_VERSION` in `release.yml` and `Dockerfile` match
   `MIN_PRIKK_VERSION` in `crates/planeter-prikk/src/cli.rs` (dependency-ledger PK-26), and `prikk.sha256` holds the values of that
   version's archives (`docs/dependency-policy.md`, "The prikk archives"; `pin-check` holds the version and the downloads); `floor-check`
   enforces the equality, the review of which version is current is yours.
   The declared minimum compiler (`rust-version` in `Cargo.toml`) is the `msrv` job's toolchain in
   `ci.yml` (`pin-check` enforces it); the `msrv` job is green on the release-candidate commit. If a
   change raised the minimum (a language feature, a dependency), it says so in the CHANGELOG.
5. **Review the pins against upstream releases and advisories before tagging** (RFC 010 R-1): every
   `uses:` SHA and the base-image digest are immutable and do not refresh themselves. For each, compare the
   pinned tag with the upstream's latest and read the advisories; an update is a reviewed change that names
   the upstream diff, and `pin-check` must stay green. If the release chain (an action, the `Dockerfile`)
   changed since the last one, run a **rehearsal** on the candidate commit and record its run id (RFC 010
   D-10; "Rehearsal" below). **The pins table has these rows, each with the pin, the latest, the advisories read and a decision:** the four
   actions (`checkout`, `download-artifact`, `upload-artifact`, `attest`), the base-image digest, the BuildKit digest, the compiler pin, and
   **the two gate tools, `cargo-deny` and `cargo-audit`** (IS-58: pinned in `ci.yml`, `release.yml` and `supply-chain.yml` as `cargo install
   <tool> --version X.Y.Z --locked`, one version each across the three, enforced by `pin-check`). For a tool, a move needs: the release notes
   from the pinned version to the newest, the advisories on the tool and its dependencies (RustSec, GitHub), the tool's license, and a run of
   **both** versions against a fresh clone of the advisory database and the repository's `Cargo.lock` with the same verdict and advisory count.
   The pin may stay for a release cycle: an old tool that cannot read a new database fails loudly, it does not pass.
5a. **Run the tests that read prikk's text with the newest published prikk first on `PATH`** (D-265, IS-152; prikk's text changed under us once, in 0.72.0's `unlock`, and only a person running the tests with the new prikk found it). Whatever prikk's latest release is (`gh release view --repo prikk-vcs/prikk`), fetch it with `tools/upgrade-look/fetch.py prikk-vcs/prikk <tag> <asset> <new empty directory> --extract` (the digest is checked against the published `.sha256`), put it first on `PATH`, and run `cargo test --locked -p planeter-prikk -p planeter-transport -p planeter` **through `tools/run-capped.sh`, one heavy job, watched**. **A failure is the next change of prikk's text: stop and tell the architect which test and why.** The result goes in the candidate's review request, with the digest of the binary. There is no scheduled CI job for this: `planeter-pin-check` allows a prikk fetch only as a pinned version whose digest is in `prikk.sha256`, and a "latest release" fetch is a different trust rule that this project did not take (D-265); prikk writes before it releases, and a letter is the cue to run this step.
6. **The date, as the last step of preparation.** When everything above is done, the heading `## [X.Y.Z] — unreleased until tagged — …` takes **the system date of that moment** (`date +%F`) in place of *unreleased until tagged*, in the commit that is tagged. Nobody asks for the day in advance and nobody writes it earlier; if the preparation has to be done again, so is this step. (The published release notes do not include the heading line.)

**A tag commit after a release-tier commit** (RFC 010 Amendment 2): when the diff from the release-tier commit touches only documents, test scripts under `tools/tests/`, **gate scripts that CI and the review tier also run** (`tools/gates.sh`, `tools/package-keys/check.sh`, and a CI step that runs one: each has its own red and green, CI runs it, and none reaches the release workflow, the image or any binary), catalog wording with the tests that quote it and the Japanese sign-off record data, the tag commit needs CI green on it (all jobs) and the targeted tests of what changed, not a second release tier; anything else in the diff, and the release tier runs on the final commit. The architect checks the diff before tagging.

## The tag (owner)

```sh
git tag -s X.Y.Z -m "planeter X.Y.Z"
git push origin X.Y.Z
```

A signed tag, bare version (no `v`), matching the ecosystem convention. The push triggers
`release.yml`.

## Dry run (before a real tag, and after any change to a workflow or the Dockerfile)

`release.yml` can be dispatched by hand: **Actions → Release → Run workflow** on `main`, or
`gh workflow run release.yml --ref main -f mode=dry-run`. A dispatch **never releases** — a release is made
only by a tag push — and is refused unless it runs from `main`. `mode` is `dry-run` (the default) or
`rehearsal` (next section). A dry run runs the gates, builds both binaries with `PLANETER_GIT_COMMIT` set,
writes `build-info.txt`, and **builds** the `linux/amd64` + `linux/arm64` image. It publishes **nothing at
all**: it does not log in to the registry, push or attest an image, attest the tarballs, create a GitHub
release or touch crates.io (the workflow never does; see "crates.io" below). The tag-vs-version check is
skipped (there is no tag). Download the run's `planeter-*` artifacts (`gh run download <id> -n
planeter-x86_64-unknown-linux-gnu`; an unfiltered download fails on the `*.dockerbuild` record) to read
`build-info.txt` and run the binary's `--version`. What a dry run cannot show: registry authentication, the
attestations, and the notes assembled from a tag's CHANGELOG section — that is what a rehearsal is for.

## Rehearsal (RFC 010 D-10)

`gh workflow run release.yml --ref main -f mode=rehearsal` runs the gates and the builds, **and then
exercises the steps a dry run cannot**: it logs in to ghcr, pushes the image (by digest per architecture, then
the joined manifest list) and attests it, and attests the tarballs. It does so against a throwaway target only:

| it writes | where |
|---|---|
| the image (`linux/amd64` + `linux/arm64`), one tag, overwritten each run | `ghcr.io/prikk-vcs/planeter-rehearsal:rehearsal` |
| the image's attestation (subject name `ghcr.io/prikk-vcs/planeter-rehearsal`, pushed to the registry) | the rehearsal package and the attestation records |
| attestations of **copies** of the two tarballs named `rehearsal-<tarball name>` (the copies are not uploaded as release assets) | the attestation records |

It never creates a GitHub release or a tag, never runs the `publish` job, never writes
`ghcr.io/prikk-vcs/planeter` (any tag, `latest` included) and never touches crates.io. This is structural, not
a matter of care: the real publish steps are conditioned on `github.event_name == 'push'`, the rehearsal steps
on `inputs.mode == 'rehearsal'`, and `planeter-pin-check` fails the build if a step could cross over (see
`docs/dependency-policy.md`). 

**When to run it** (RFC 010 D-10): before any change to an action, to the toolchain installation, to the
image-building steps (including the BuildKit digest) or to the `Dockerfile` of the release chain (and record its
run id in the change's review), and before each release candidate whose chain changed since the last
rehearsal. Its jobs: the two native `image` jobs push by digest to the rehearsal package, `image-rehearsal`
joins them into the one tag `rehearsal` and attests the manifest list; the log of that job prints the manifest
list's shape (`docker buildx imagetools inspect`). Verify the image attestation with `gh attestation verify
oci://ghcr.io/prikk-vcs/planeter-rehearsal:rehearsal --repo prikk-vcs/planeter` (needs a token that may read
packages).

**Footprint** (accepted by the owner, O-5): one additional private package, and attestation records for the
rehearsal artifacts, which for a public repository live in the public transparency log **permanently** and
are labelled `rehearsal` in their subject name. A rehearsal is therefore not free; do not run it for
reassurance alone.

**Deleting the rehearsal package (a manual owner step, when it is no longer wanted):** GitHub → the
organisation's **Packages** → `planeter-rehearsal` → **Package settings** → *Delete this package* (or delete a
single version there). Nothing in the workflow deletes anything, and nothing here touches the real package
`planeter`.

**A rehearsal is not run for a change of prikk's version in the release chain** (the `PRIKK_VERSION` of `release.yml`, `ci.yml` and the `Dockerfile`, with its values in `prikk.sha256`): a rehearsal writes a package and attestations that stay in a public log for ever, and it proves the push, attest and identity steps, which such a change does not touch. **A dry run of `release.yml` from `main` is run once on the candidate** and must be green (its image gate runs `prikk --version` and `planeter --version` inside both architectures' images). A change to an action, the toolchain installation, a pushing or attesting step, the base image, BuildKit or the shape of the `Dockerfile` still needs a rehearsal (RFC 010 D-10).

## What the workflow does

1. **gates** — re-runs every gate on the tagged commit and checks tag == version.
2. **build** — `planeter` for `x86_64-unknown-linux-gnu` (ubuntu-24.04) and
   `aarch64-unknown-linux-gnu` (native arm runner); tarball + `.sha256` + `build-info.txt`; a
   **build-provenance attestation** (`actions/attest`) for each tarball.
3. **image** — one job per architecture, **natively** on that architecture's runner (no QEMU): a
   `docker-container` buildx builder whose BuildKit image is pinned by digest builds the image from the
   prebuilt binary (never compiled in Docker, with a checksum-verified prikk release and bubblewrap baked in)
   and pushes it **by digest** with BuildKit's provenance; then **image-publish** joins the two digests into
   one manifest list `ghcr.io/prikk-vcs/planeter:<tag>` and `:latest` (`linux/amd64` + `linux/arm64`) with
   `docker buildx imagetools create` and attests the manifest list's digest. No per-architecture tag is
   written to the package.
4. **publish** — the GitHub release with the tarballs, checksums, build-info, and notes taken from
   the tag's `CHANGELOG.md` section plus the runtime prerequisites.

Only Linux targets ship: the sandbox is bubblewrap, which is Linux-only, and planeter does not make
platform claims it cannot run (prikk RFC 107's lesson).

## What the release chain trusts (RFC 010 D-11)

* **Actions:** only GitHub's own, from the `actions/` owner — `checkout`, `upload-artifact`,
  `download-artifact` and `attest` — each pinned to a full commit SHA. `planeter-pin-check` fails on any other
  `uses:` (including `docker://`).
* **Toolchain:** installed by the runner's own `rustup` at the one pinned version (`rustup toolchain install
  X.Y.Z --profile minimal …`); `pin-check` reads the version from that command as it did from the former
  `toolchain:` input (one build compiler across workflows, the `msrv` job's exception, no channel or `latest`).
  **Currently 1.99.1** (reviewed 2026-10-30, moved from 1.99.0 before the 0.5.0 tag: the patch release fixes a miscompilation of FFI `bool` return values on x86_64;
  the release binaries link C). The `msrv` job stays on the declared minimum, 1.89.0.
* **Container tooling:** the runner's `docker` and `buildx`, and one outside artifact: the **BuildKit image**
  of the builder, `moby/buildkit@sha256:…` (v0.34.2 at this writing), written in the `BuildKit builder` step of
  the `image` job. `pin-check` fails on a `docker buildx create` without a digest-pinned `image=`, on a `docker
  run`/`docker pull` of an undigested image, on a registry login that does not read the token from standard
  input (`--password-stdin`), on a token interpolated into a script, and on a login that can run outside a tag
  push or a rehearsal.
* **The base image** of the `Dockerfile` stays pinned by digest as before: since D-51 it is **`debian:trixie-slim`** (Debian 13, glibc 2.41), the
  multi-arch index digest, with the human tag in a comment. Why trixie: the release binaries are built on `ubuntu-24.04` runners (glibc 2.39) and
  copied into the image; on the earlier base, `debian:bookworm-slim` (glibc 2.36), the image could not start them (observed in the rehearsal of
  2026-10-29: `GLIBC_2.38' not found` on amd64, `GLIBC_2.38'`/`GLIBC_2.39' not found` on arm64). A change of the base re-reads the registry for the
  index digest (record it in the review), and the gate below re-proves that the binary starts on it.
* **The image gate (D-51), in every mode, before anything is pushed or attested.** In the `image` job, after the image of this architecture is built
  and loaded: (1) **it is run** — `planeter --version` (the line must read `planeter X.Y.Z`), `prikk --version`, `bwrap --version`,
  `prlimit --version` — by the id of the image just built (`docker run … "${IMAGE_ID}"`, the id checked to be `sha256:<64 hex>`); (2)
  **`tools/glibc-check`** reads the highest *strict* `GLIBC_` version need of the binary (`readelf -V`: a need flagged `WEAK` is reported, not failed)
  and fails if it exceeds the glibc of the image, read from the image with `ldd --version` (never a constant). Then **`tools/image-gate/run.sh`**
  (RFC 010 Amendment 3): the server in the image is started with the options of [`container.md`](container.md) (on the runner, the ones for an
  Ubuntu host, with its profile loaded first), with a sign-in provider named so that `curl`'s sandbox is proved too; the operator commands make an
  account and a token; a repository is created (`201`) and its page and refs are read (`200`). (3) **Identity** (rehearsal and release, where there is a push): the image that is pushed is built by a
  second `buildx build` from the same inputs and BuildKit cache as the one that was run, so after the push the job asks the **registry** what it
  holds: it reads the index of the pushed digest (`docker buildx imagetools inspect --raw`), takes the manifest for `linux/<arch>` (the attestation
  manifests, platform `unknown/unknown`, are not images and never match), reads that manifest's **config digest** and requires it to equal the id of
  the loaded image that was run (`planeter-image-identity platform | config | same`, `tools/image-identity`). A config digest commits to the image's
  layers, so equal digests mean the same filesystem and the same start command. A mismatch fails the job before the digest is handed on, naming both
  ids and printing the loaded image's layers and the pushed image's configuration; **there is no tolerance** and no retry. (A first attempt to
  compare the build's metadata file failed in the rehearsal of 2026-10-29 because, for a manifest list with its attestation, that file carries no
  config digest; reading the registry is what replaced it.) A dry run pushes nothing, so it has no identity step; its text stays: the dry run proves
  the image starts, not that a pushed one is the same. `planeter-pin-check` refuses a workflow in which a step that pushes or attests an image is not
  preceded, in its job or a job it `needs`, by a step that runs the image, a step that runs `planeter-glibc-check` and a step, run in every mode
  and not allowed to fail, that runs `tools/image-gate/run.sh "${IMAGE_ID}"`, and in which a push by digest is
  not followed, before the next push or the upload of the digest, by a step that runs `planeter-image-identity … same`.
  A dry run, a rehearsal and a release all pass through (1), (2) and the image gate; (3) runs wherever there is a push.

**Updating one of these (RFC 010 D-9)** is a reviewed change, one pin per change, with the record in its review:
old and new tag and **full SHA** (or image digest); that the SHA is the tag's commit **in the upstream
repository** (for an image: that the registry digest carries the revision annotation of the upstream tag's
commit, and which mutable tag it equals today); whether the commit is marked verified; the upstream release
notes read and summarized (renamed inputs, runtime changes, new permissions); `pin-check` green; and a
**rehearsal** run green before the change lands. To update the BuildKit image: resolve the new release's index
digest (`Docker Hub moby/buildkit:<tag>`), check its `org.opencontainers.image.revision` annotation against the
upstream tag's commit, edit the one `image=moby/buildkit@sha256:…` in `release.yml`, rehearse.

## Verifying a release

```sh
sha256sum -c planeter-x86_64-unknown-linux-gnu.tar.gz.sha256
gh attestation verify planeter-x86_64-unknown-linux-gnu.tar.gz --repo prikk-vcs/planeter
gh attestation verify oci://ghcr.io/prikk-vcs/planeter:X.Y.Z --repo prikk-vcs/planeter

# the build identifies itself (RFC 010 D-6): the commit is the tag's and the floor is the release's
tar xzf planeter-x86_64-unknown-linux-gnu.tar.gz && ./planeter --version
docker run --rm ghcr.io/prikk-vcs/planeter:X.Y.Z --version
```

## A hosted repository's format (prikk 0.61.0 to 0.63.0; the floor of 0.12.0)

A prikk repository has a **format** (a number). prikk 0.61.0 made **9** the format of a new one, and 0.63.0 made it **10**, which keeps a second witness of the repository's trust chain in `.prikk/anchor/`, outside `.prikk/trust/`. What planeter does with it, in one place:

* **A new repository is made at format 10**, by `init --repository-format 10`, whatever prikk's own default is (the constant `NEW_REPOSITORY_FORMAT`; it changes only when a planeter release says so). **A delivery leaves a repository in the format it has** (the stage is made in it and checked before it is installed: [`docs/deliveries.md`](deliveries.md)). 8, 9 and 10 are hosted: reads, proposals, deliveries and verification work on each.
* **planeter never runs `prikk format upgrade`.** A hosted repository moves to format 10 **only** when the operator runs it, on a **stopped server**, on that repository (`prikk format upgrade <path>`; it verifies the trust chain first; there is no way back). Until then it stays as it is.
* **Do not move a hosted repository to format 11** (`prikk format upgrade --to 11` on the server's disk). planeter hosts formats 8, 9 and 10: a repository at 11 is still read and still takes proposals, but every delivery to it is refused with `unknown_format` ("Tell the person who runs this server"), and the way back is not documented.
* **The rollback facts of prikk: 0.62.0 and earlier cannot open a format-10 repository, and 0.60.0 cannot open a format-9 one.** A host that goes back to an older planeter and its prikk must not have a newer repository under it: restore the repositories from a backup taken before, or do not go back. planeter 0.11.0 was tried with prikk 0.60.0 only.
* **Restore a repository's `.prikk` whole**, and take a copy or a snapshot of all of `.prikk` at one instant. A part taken from another time is refused by prikk 0.71.0 (the floor; the same from 0.64.0) where it disagrees with the trust chain's anchor: for a format-10 repository whose `FORMAT` reads 9 again over a `trust/` that disagrees with its anchor, `verify` and `doctor` exit 1 with `PRIKK-TRUST-CHAIN-BROKEN` (0.63.0 warned and exited 0, and only `format upgrade` refused; prikk's letter of 2026-12-06, §3). **Measured by us on 0.68.0 (2026-12-19, a hosted repository in that state; measured again on 0.69.0 in the 0.69.0 package):** the server still starts and writes nothing; the Verification page says *Verification failed* and the repository page says the keys cannot be read; the history page and the API's history answer *temporarily unavailable* (503); `planeter-client clone` and `deliver` say the server cannot do this right now; a clean page is never shown. **Not measured by us:** any other mix of parts.
* **The floor is 0.71.0** (`MIN_PRIKK_VERSION`, release 0.16.0; 0.70.0 from 0.14.0 to 0.15.0, the floor that answered the forged-signature advisory, and not the floor now: 0.71.0's `archive export` leaves out what was taken back, a first adoption of a history that fails `verify` is refused before the first write, and `archive import` refuses with new ids (planeter reads only `lock-conflict` of them); 0.63.0 from 0.12.0 to 0.13.0; 0.69.0 was the floor for a while in this history and is not the release's: 0.61.0 to 0.69.0 stored a maintainer signature forged under a retired key's id from an altered archive or bundle (prikk's advisory GHSA-mpvf-89j5-w9rv), and planeter accepts archives from people; 0.68.0 is not a floor either: from 0.66.0 to 0.68.0 `archive import --adopt` refuses an archive whose repository holds a tag). A host that upgrades prikk under planeter 0.11.0 is outside what was tried: its deliveries would install a repository of a newer format over the live one.

## Deploying

> **The shape of a 0.5.0 deployment (one page; the details are in the bullets below and in `planeter --help`, the single list of settings).**
>
> * **Process:** one `planeter` per database (a lock refuses a second), behind a **TLS-terminating reverse proxy** you declare with `PLANETER_TRUSTED_PROXIES`;
>   a second host name for raw content (`PLANETER_CONTENT_ORIGIN`). In a container (the release image, Debian 13) or as a binary with `prikk` (at least the floor),
>   `bwrap` and `prlimit` on `PATH` (`curl` too if you enable single sign-on).
> * **Four places on disk, and what each is for:** `PLANETER_DB` (the SQLite database) and `PLANETER_REPOS_ROOT` (the hosted prikk repositories) are **the record** —
>   back them up together. `PLANETER_ARTIFACT_DIR` (required for proposals and for creating a repository from an archive; absolute, outside the repositories) holds
>   **accepted artifacts and staged archives**: the artifacts are the stored bytes of every revision, so back it up with the other two. `PLANETER_SPOOL_DIR` (optional,
>   its own volume) holds exports being served and is **disposable**. Give the artifact directory and the spool volumes of their own so one cannot fill the other.
> * **Backups:** planeter has **no online backup command** (OPS-3 is open). A consistent backup is taken with the server stopped, or from one filesystem snapshot that covers the database,
>   the repositories and the artifact directory at the same instant. A restore is the same three together; after a restore, run `verify` on a repository before trusting it.
> * **Sign-ins and a downgrade (RFC 014 Amendment 2, A):** the first start of a version that keeps sign-ins as hashes (`login_sessions`) drops the old `sessions` table, which held the cookies' own values, **so everybody signs in once more**, rewrites the database file once (`VACUUM`, so that no old value stays in it: the time grows with the file; a rewrite works on a copy, so plan for at least the size of the database in free disk and allow twice to be safe: advice, not a measurement), and says how many sign-ins were live and ended. **Any command of the new version, not only the server, cuts the old table when it first opens the database, so stop the old server before running the new version's commands for the first time** (a still-running old server would lose its table until it is restarted); the line that counts is printed by the server's own first start only. **An older planeter started on that file finds its own table empty (nobody is signed in), and the newer one drops again what the older one made, saying the count again; no account, token or event is touched either way.**
> * **Memory:** the budget for prikk work defaults to a quarter of usable memory (256 MiB to 8 GiB). A proposal of the default largest size (100 MiB) needs about 0.46 GiB of it (0.7 GiB until prikk 0.57.0), so a host with
>   **3 GiB of memory admits the default bound and a 2 GiB host does not** (the start-up line says which, and what to change). Raise `PRIKK_EXCHANGE_MAX_BYTES` only with the budget:
>   256 MiB needs about 1.14 GiB of budget (a host of about 5.2 GiB at the default share).
> * **Disk and time:** accepting a proposal costs four disk flushes per patch or blob on prikk 0.58.0 (ten on 0.57.0; about 19 ms a patch on the measuring machine for 1,000 patches, the same on both), so the default of 5,000
>   objects and 600 s leaves a wide margin; on slow storage lower the object bound.
> * **Running the image:** planeter's sandbox needs security options a plain `run` does not give: [`container.md`](container.md) has the commands. The server proves its sandbox before it listens
>   and refuses to start otherwise. Before it publishes an image, the release pipeline starts it with those options, creates a repository and reads it; it runs no proposal and no sign-in.
> * **When something goes wrong after a crash:** a repository that was in the middle of a write is flagged and, when every witness agrees, recovered by the server at the next start; otherwise it
>   stays flagged, reads keep working, and `GET …/recovery` (for the repository's administrator) shows why and the exact commands (`docs/propose.md`, "Recovery").
> * **Upgrading:** stop, replace the binary or image, start; the database migrates itself (idempotent) and the start-up log lists what it found and swept. Read the release's CHANGELOG
>   section for anything marked as breaking. **Except for a release that says it has an upgrade an older program cannot undo (0.17.0 is the first):** its start refuses a file that needs it,
>   with one sentence and nothing changed; **stop the server, take a copy of the database file, run `planeter operator database upgrade` (the preview) and then `planeter operator database upgrade --yes`,
>   then start** (in the container: [`container.md`](container.md), *Upgrading the database*). **The copy is the way back**: the program makes none.
> * **The schema version of a database file (0.15.0):** the file keeps the versions it has been brought to in a table, `schema_migrations`. To see it: `sqlite3 <file> "SELECT version, name, applied_by FROM schema_migrations ORDER BY version"`
>   (`applied_by` is the planeter version that applied that migration). **A file from before 0.15.0 has no such table: that is version 0**, and the first open by 0.15.0 (the server's start or any operator command) brings it to version 1 and says so once.
>   **A planeter older than the file refuses it**: it names the planeter that made it and changes nothing (one that does not know the file's version never writes to it). **0.14.0 still opens a 0.15.0 file** (it ignores the new table and the marker of an unfinished rewrite
>   is kept as it was); **the going-back run at the 0.15.0 candidate shows it** (released 0.14.0, prikk 0.70.0, on a copy of a database 0.15.0 had migrated: `integrity_check` `ok`, the objects of `sqlite_master` identical, a sign-in, `operator account create` and `account list --check`, a repository read; then 0.15.0 opens it again and writes nothing). **The release that first changed the file for real, 0.17.0 (schema version 2), cannot be undone that way:** 0.15.0 and 0.16.0 refuse the file and name the program that made it, 0.14.0 opens it and fails at the first write to a repository (`NOT NULL constraint failed: repositories.owner_key`); the way back is the copy taken before `planeter operator database upgrade --yes`. **A start with a pending migration on a disk that is too short is refused before anything is changed**,
>   in one sentence that says how much free room is needed and where; **another program bringing the same file up to date at that moment** makes the later one wait, and then refuse with a sentence that says so.


- **Binary:** needs `prikk` (≥ the floor in `build-info.txt`), `bwrap` and **`prlimit`** (util-linux) on
  `PATH`, plus `curl` if SSO is enabled. `timeout` (coreutils) is no longer used. Configure with
  `PLANETER_ADDR`, `PLANETER_REPOS_ROOT`, `PLANETER_DB`, `PLANETER_CONTENT_ORIGIN`, and
  **`PLANETER_TRUSTED_PROXIES`** (the TLS-terminating proxy's addresses/CIDRs, comma-separated).
  planeter speaks plain HTTP: it **refuses a non-loopback bind unless trusted proxies are set**, takes
  the client IP from `X-Forwarded-For` only when the TCP peer is a trusted proxy, and marks cookies
  `Secure` (so the proxy must serve HTTPS).
- **Raw content origin (IS-16):** raw repository bytes are always inert downloads (attachment,
  `nosniff`, a sandbox CSP). *Isolation from the application's origin* holds only when
  `PLANETER_CONTENT_ORIGIN` names a **different host** (a different port on the same host is not
  isolation: cookies ignore the port). Then the raw route answers **only** for requests whose effective
  host is that host, and the application's own host answers `404` exactly as for an unknown route. The
  effective host is the `Host` header, or the last `X-Forwarded-Host` value **only** when the TCP peer is
  in `PLANETER_TRUSTED_PROXIES`. Start-up: a non-loopback `PLANETER_ADDR` whose content origin has the
  application's own host (the default is `http://<PLANETER_ADDR>`) **refuses to start**; on a loopback
  bind it logs one warning and the raw route answers on the application host. There is no override: a
  second host name for the same proxy is all it takes. **Proxy requirement:** preserve the original
  `Host`, or send `X-Forwarded-Host` and list the proxy in `PLANETER_TRUSTED_PROXIES`; a proxy that
  rewrites `Host` to the upstream's name makes the content host unreachable. **Breaking in 0.3.0:** a
  production-shaped deployment with no distinct content host no longer starts, and raw bytes are no longer
  served from the application's host when a distinct origin is configured.
- **API clients and raw bytes (IS-33):** an API client asking the application's host for
  `…/raw?path=…` gets `404` with the code `raw_elsewhere`. It should send the same request to the content
  origin, which the OpenAPI document (`/api/v1/openapi.json`) names in the `servers` entry of the raw
  operation; the file page's own link already points there. `raw_elsewhere` depends only on the host
  asked, never on the repository or the caller, so it says nothing about whether a repository exists.
- **Cache directives and HSTS (IS-29):** the app sets its own `Cache-Control` (`private, no-cache` and
  `Vary: Cookie, Authorization` on dynamic responses — plus `Accept-Language` on the responses whose text
  depends on the caller's language: every HTML page and every API error, which also carry
  `Content-Language` — `no-store` on sign-in and sign-out, a one-hour `public` lifetime only on the
  stylesheet), so the proxy needs no cache rules of its own and must not override them. When `PLANETER_TRUSTED_PROXIES` is set the app also sends
  `Strict-Transport-Security: max-age=15552000` (180 days; no `includeSubDomains`, no `preload`): the
  proxy must therefore serve HTTPS for the whole host. A proxy that adds its own HSTS header should
  replace the app's value, not append a second one. API errors are JSON (`{code, message, hint}`); a proxy's own
  error pages are not.
- **Memory ceiling and child lifetime (RFC 011 D-2, D-5):** every prikk call runs as `bwrap` (the
  server's direct child, `--die-with-parent`); each read's memory ceiling (1.5 × its cost, below) is
  applied as `prlimit --data=<N> --` in front of that command. **`prlimit` is a start-up prerequisite:** planeter
  checks `prlimit --version` once and refuses to start with a message naming `prlimit` and util-linux
  (it is `Essential` in Debian, so it is in the container image; a minimal distribution may need
  `util-linux` installed). The wall-time bound (120 s) is enforced by the server, which `SIGKILL`s the
  call at the deadline (no SIGTERM grace); a **killed server no longer leaves its children running**
  (before, `timeout` → `bwrap` outlived it until the call ended). A call that hits its ceiling is a `503`
  (`unavailable`) and logs one line naming the verb and the ceiling; it is never reported as a
  verification result.
- **One server per database; the artifact store and the export spool (RFC 004 D-2, D-7).** The repository
  lease that keeps a write and an export from touching one repository at once lives **in the server process**,
  so **only one planeter server per database is supported**. The server enforces it at start: it takes a lock
  file `<PLANETER_DB>.lock` (holding its process id) before it opens the database, and **refuses to start** — exit
  1, with the other process's id and what to do — if a running server holds it. The file is removed on a normal exit,
  on a graceful shutdown (below) and on any refused start; a server that is killed (`SIGKILL`, power loss) leaves it,
  and the next start sees that the process named in it is gone and replaces it. If the process id was reused by an unrelated process
  after a crash, the start is refused and the message names the file to delete. Do not run two servers on one
  database file, and do not delete the lock file of a running server. Two settings name the directories the
  transport (not built yet) will use; both are optional and unset means *none*:
  **`PLANETER_ARTIFACT_DIR`** (accepted artifacts; content-addressed by SHA-256; **never evicted**) and
  **`PLANETER_SPOOL_DIR`** (exports being served; content-addressed; the **least recently used are evicted** to
  stay within **`PLANETER_SPOOL_BUDGET_MB`**, default 1024, which needs the spool directory). Both must be
  absolute paths **outside `PLANETER_REPOS_ROOT`** (a path that is inside it, around it, or a symlink into it is
  refused at start), and they must not overlap each other. They are created at start, and `.partial` files
  that a crash left are removed then. Give them a disk of their own or a quota: the spool stays within its
  budget, the artifact store grows with what is accepted. Nothing uses them yet: no route reads or writes
  them, and an unset setting changes nothing.
- **Graceful shutdown (RFC 004 part 2).** On **SIGTERM** or **SIGINT** the server stops accepting connections, lets the
  requests in flight finish for at most **`PLANETER_SHUTDOWN_DRAIN_SECS`** (default 30), removes its lock file and its own
  lease records, and **exits 0**. A **second signal**, or the end of the drain with requests still running, stops it
  at once and exits **1** (a request cut off by that is the client's to retry; the sandbox's children die with the server).
  Set your supervisor's stop timeout above the drain. `SIGKILL` and power loss are not graceful: the lock file stays and the
  next start replaces it (above).
- **Artifact fetches: advertise, fetch and the have-list (RFC 004 parts 2 and 8).** With **`PLANETER_SPOOL_DIR`** set, three routes serve a repository
  to a reader of it: `GET /api/v1/repos/{owner}/{name}/transport/advertise` (the refs, the state fingerprint and the fetches on
  offer) and `…/transport/have?ref=heads/NAME` (the have-list of a branch, 32 bytes a patch, for a client that builds an incremental push; it takes the
  read lease and is admitted by the read memory budget, see `docs/propose.md`) and `…/transport/fetch?kind=archive|bundle[&ref=…]` (a whole artifact: `200`, `304` for a matching `If-None-Match`,
  `206`/`416` for a `Range` within the one current artifact). **The cost of a changed-state fetch is the artifact's size**; the
  mitigations are, in the order a request meets them: the `ETag` (a `304` costs no export); the **cache** (an artifact is
  exported once per repository state, verified, spooled, and served from the spool file); **single flight** (concurrent
  requests for one state share one export, and its failure); **a bound on concurrent exports** (`PLANETER_EXPORT_CONCURRENCY`,
  default 2, with `PLANETER_EXPORT_LEASE_WAIT_SECS`, default 5: past it a request is `503 busy` with `Retry-After`); a **deadline**
  (`PLANETER_EXPORT_DEADLINE_SECS`, default 600, for each prikk call of an export: the export and its verification) and a
  **memory ceiling** (`PLANETER_EXPORT_MEMORY_MB`, default 2048) per call, a breach being a named refusal and never a served
  artifact; the **spool budget** with least-recently-used eviction (`PLANETER_SPOOL_BUDGET_MB`); and **rate limits**
  (`PLANETER_TRANSPORT_RATE_PER_MIN`, default 120 requests a minute per client address and per signed-in user, `429` with
  `Retry-After`; behind a proxy the client address needs `PLANETER_TRUSTED_PROXIES`). Without `PLANETER_SPOOL_DIR` the routes
  answer a reader `503 transport_off` (a stranger still gets the same `404` as for a repository that is not there). Notes for
  the operator: the spool should have **a volume of its own** (or a quota); an archive is read in full to be verified and
  hashed, so a fetch of a large changed repository takes the export's time (about 1 s per 100 MiB measured on the transport
  spike); **an archive that does not verify is never served** and the artifact that was exported is deleted; the
  **state fingerprint** is a per-repository revision counter that planeter bumps when a write completes (the primary signal; nothing
  writes through planeter yet) plus a digest of the lengths and modification times of the files under `.prikk`, so a write made
  out of band invalidates the cache too — except one that keeps every length and lands in the same file-system timestamp, which
  only the counter would catch. A reader of a repository is never blocked by an export; a writer (part 3) will wait for it.
  **A failed archive export is cleaned up** (`crates/planeter/tests/export_kill.rs`, `crates/planeter-transport/tests/export_locks.rs`): the kill matrix is prikk killed by its memory limit with the five locks held, the server killed with it, the deadline, the server's memory ceiling, and an export that succeeds (no `unlock` call): after each, no lock, the next download `200`, the next proposal `201`, no flag.
  Each fetch logs one line (`planeter: transport fetch repo=<opaque id> kind=… result=changed|unchanged cache=hit|miss|shared
  bytes=… wall_ms=… lease_wait_ms=…`); the counters (changed vs unchanged, kind, bytes, cache, lease wait, per-repository export
  count and hit rate, refusals by reason) are kept in memory for a future metrics endpoint.
- **Languages (RFC 012 D-3f).** English and **Japanese are on by default**: Japanese was signed off by its reviewers on 2026-10-31
  (the record is data on the language in `planeter-i18n`), so a caller who asks for it — `Accept-Language: ja`, the `planeter_lang` cookie or the switcher in the
  footer — gets it, and **a caller who does not ask is English** (the default is unchanged). No setting is needed. **`PLANETER_PREVIEW_LANGUAGES`**
  (comma-separated codes) is kept for the next draft language: it offers a catalog its reviewers have not signed off, and logs `PREVIEW
  languages on (…): these catalogs are drafts…` once at start. No draft language exists at present; naming `ja` (an earlier setting) is
  accepted, logged as "already offered … the setting is not needed" and changes nothing; any other code is refused at start. The command-line
  client chooses Japanese from `LC_ALL`, `LC_MESSAGES` or `LANG` when they say `ja`; `--lang` wins.
- **Sign-in concurrency (IS-24, IS-31):** password verification (Argon2id) runs off the async workers
  behind its own gate, separate from the prikk one. **`PLANETER_AUTH_CONCURRENCY`** is the most
  verifications at once (positive integer; default `min(CPUs, 4)`); **`PLANETER_AUTH_QUEUE_WAIT_SECS`**
  is how long a sign-in waits for a slot before `503` and `Retry-After` (positive integer; default 5).
  Every password sign-in costs one verification, an unknown account's against a dummy hash made at start,
  so neither the response time nor the `503` reveals whether an account exists. Token and session checks
  take no permit. Both values are logged once at start.
- **Concurrency (IS-4):** read-path prikk work runs off the async workers behind a gate.
  **`PLANETER_PRIKK_CONCURRENCY`** is the most prikk subprocesses at once (positive integer; default
  `min(CPUs, 8)`); **`PLANETER_PRIKK_QUEUE_WAIT_SECS`** is how long a request waits for a slot before it
  is refused with `503` and `Retry-After` (positive integer; default 10). Both values are logged once at
  start. A low cap starves legitimate bursts; raise it with the host's memory in mind (prikk's figures
  are several times the repository's content, dependency ledger PK-40).
- **Read memory budget (RFC 011 D-1, IS-36):** the process-count gate above bounds how many prikk
  processes run, not how much memory they use (a read's memory follows the *repository's size*, not the
  answer's: eight concurrent `verify` calls on a 1 GiB repository held 16 GB). Reads are therefore also
  admitted by **estimated memory**: each read declares a cost from the repository's store size S (a fresh
  walk of its `.prikk` at every request) and the verb — `tree`/`cat` 2.1 × S, `verify` 4.1 × S, `show`
  3.6 × S, the API's `file` view 2.1 × S plus 12.4 MiB, `log`/refs a fixed 16 MiB; none less than 16 MiB
  — and must fit the budget **and** a process slot within the one bounded wait
  (`PLANETER_PRIKK_QUEUE_WAIT_SECS`). **`PLANETER_PRIKK_MEMORY_BUDGET_MB`** (positive integer, MiB) sets
  the budget; unset, it is **a quarter of the memory the process may use** (its cgroup's `memory.max`
  when set, otherwise physical memory), **at least 256 MiB and at most 8 GiB**. A value you set is never
  capped. The start-up log states the budget, where it came from and the variable to change it.
  **Sizing rule: budget ≥ 4.1 × the largest repository you expect to `verify`** (a 1 GiB repository
  needs ≈ 4.2 GiB) — **more exactly, the heavy pool is what a `verify` is judged against** (see the next
  paragraph), so: **budget × 7/8 ≥ 4.1 × the largest repository you `verify`**. Answers: a read that does
  not fit **its own pool** is refused at once with `422 too_large` (never queued; "ask the operator to
  raise the read memory budget" — this variable); a
  wait that ends is `503 busy` + `Retry-After`. Each prikk call also runs under a memory **ceiling** of
  1.5 × its cost (never above the budget), so a wrong estimate costs one failed call (`503
  unavailable`, one log line naming the verb and the ceiling), not the host. Every refusal logs one
  line (verb, cost, budget; no path, no repository name). The repository page shows its `verify` badge
  from a separate admission: a repository whose `verify` does not fit still gets its page, with
  "verify unavailable". The costs are measured on a prikk release (0.71.0, since the 0.16.0 floor move (measured 2026-12-28/29): the 77 read rows whole, and six of the 42 `extract` rows (three shapes, each plan only and whole), the other 36 carried from 0.68.0 and 0.63.0; the two models of the archive calls and of the accept measured again too (three tables: the read rows, the creation model (`archive verify`, `archive import --adopt`) and the accept model, each against its constants; the import's constant (`archive import --adopt`) was raised from 6.0 × to 7.0 × in release 0.16.0, because it measured 6.28 × on 0.70.0 and 0.71.0, and no other constant changed); 0.70.0 from the 0.14.0 floor move (2026-12-26), 0.69.0 for a while before it, measured the same way; 0.63.0 for 0.12.0 and 0.13.0; 0.60.0 for release 0.11.0; first measured on 0.54.1) and are re-measured at every
  floor change (`docs/UPSTREAM.md`).
- **Two pools (RFC 011 refinement R-1):** the budget is split so that a cheap read is never queued behind
  a large one that waits for memory (one FIFO would park a `log` behind a waiting `verify`, and refuse it
  `busy` in a race though it fits). The **light pool** is `max(budget / 8, 64 MiB)` (never more than half
  the budget) and serves only the floor class of reads — those costed at most 32 MiB: `log`, refs, a
  `show` of a small patch, the `tree` of a tiny repository; the **heavy pool** is the rest and serves every
  other read. The slice is derived, not configurable, and there is no borrowing between pools: a floor
  read does not use heavy memory, and a heavy read does not use light memory. A read is judged against
  **its own pool**, so the heavy pool is the effective whole-budget bound for heavy reads (a 4 GiB budget:
  512 MiB light, 3.5 GiB heavy). The start-up log states both sizes; process slots stay shared.
- **Bounded content (RFC 011 D-3, D-4):** the API's `file` view is bounded at 4 MiB (a larger file is
  `422 too_large`), as is the UI's file page; **the raw route keeps its 25 MiB cap** (unchanged since before
  0.3.0; above it `422 too_large` with its own hint instead of the former `503 unavailable`). The
  repository page's README preview stays at 1 MiB.
- **SSO (OIDC):** set `PLANETER_OIDC_ISSUER`, `PLANETER_OIDC_CLIENT_ID`, `PLANETER_OIDC_REDIRECT_URI`
  (and `PLANETER_OIDC_CLIENT_SECRET` for a confidential client). The provider is reached only through
  the egress guard and a bubblewrap-confined **`curl`** (add `curl` to the runtime prerequisites; it is
  in the container image). Link each account to its provider identity with the account store's
  `link_oidc(issuer, subject, user)` — an unlinked identity is refused; planeter never auto-creates
  accounts from SSO.
- **Container:** run it as [`container.md`](container.md) says (the security options of each runtime, the volume
  `/var/lib/planeter` and the settings a first start needs). Serve raw content from a **distinct host**
  (`PLANETER_CONTENT_ORIGIN`) in front of the same server (see *Raw content origin* above).
- **Format 7:** keep the serving prikk at or above the on-disk format your hosted repositories carry;
  planeter never upgrades a repository's format on its own.

## Release log

- **0.1.0 (2026-09-23).** Gates, both builds and the container image passed; `publish` failed twice
  because an unfiltered `download-artifact` also fetched Docker's `*.dockerbuild` build-record
  artifact, which could not be downloaded (fixed on `main` in `fedf904` with `pattern: planeter-*`).
  The release was created by the fallback below from the run's own artifacts after `sha256sum -c`
  and `gh attestation verify` both passed. crates.io: nine crates, dependency order; the new-crate
  rate limit (burst of 5, then ~1 per 10 min) paced the last four.

- **0.1.1 (2026-09-23).** The workflow completed unaided end to end — gates, both builds, the
  container image, and `publish` (the `planeter-*` artifact filter fixed the 0.1.0 defect). A release
  asset's checksum and build-provenance attestation were verified after the fact; the nine crates were
  published to crates.io in dependency order (30 seconds; no new-crate rate limit applies once the
  crates exist).

- **0.2.0 (2026-09-24).** Preceded by a full documentation audit (README, ROADMAP, RFC index, threat
  model, crate docs). The workflow completed unaided: gates, both builds, the container image and
  `publish`; the release notes carry the new prerequisite line (curl for SSO). The x86_64 tarball's
  checksum and build-provenance attestation verified after the fact; the nine crates were published in
  dependency order (36 seconds) and `cargo install planeter --version 0.2.0 --locked` builds and runs.
  The image attestation cannot be verified anonymously while the ghcr.io package is private (owner
  action pending).

- **0.5.0 (2026-10-31).** Release candidate commit `68be90a` (the compiler pin 1.99.1 on top of the reviewed candidate `404614e`; the tag
  commit `1213f71` differs from it by the CHANGELOG heading's date only); rehearsal run 41130380817 (both architectures: build, image run, glibc
  check, push, identity, manifest list and attestation); the architect's gates immediately before the tag on advisory-database HEAD `2295466`:
  `cargo deny` and `cargo audit` exit 0 with no ignore, 1,139 tests, CI green on the tag commit; tag `1213f71` (signed, bare `0.5.0`); Release
  run 41141154961, every job green (gates, both builds, both images with the run, glibc and identity steps, manifest list and attestation of the real
  package, publish). Verified after the fact: both tarballs' checksums (`sha256sum -c`), both build-provenance attestations (`gh attestation verify`,
  signed from `refs/tags/0.5.0`), `planeter --version` of the x86_64 binary (`planeter 0.5.0`, commit `1213f71`, `prikk-floor 0.54.0`, built by rustc
  1.99.1). **The image's attestation was verified on 2026-10-31 after the owner made the `ghcr.io/prikk-vcs/planeter` package public:** `gh attestation verify oci://ghcr.io/prikk-vcs/planeter:0.5.0 --repo prikk-vcs/planeter` passes (SLSA provenance, subject digest `sha256:0caf4368…` = the tag's index digest, signed from `refs/tags/0.5.0`); the registry serves the index anonymously (amd64, arm64 and their attestation manifests) and `latest` is the same digest. The `planeter-rehearsal` package stays private (anonymous access answers 403).
  crates.io: ten crates, in the order above, published in one session (`planeter-client` is new and was published last; the new-crate limit did not
  bite); `cargo install planeter --version 0.5.0 --locked` and `cargo install planeter-client --version 0.5.0 --locked` build and run
  (`planeter 0.5.0`, `planeter-client 0.5.0`).

- **0.6.0 (2026-11-14).** Release candidate commit `9bef01f` (reviewed Approved, D-76), then one docs-only commit that dated the CHANGELOG heading (`51dcc9e`, the tag commit); prikk floor **0.57.0**; declared minimum compiler **1.89.0**; the compiler
  pin **1.99.1** (reviewed again on 2026-11-14: 1.100.0 existed, two days old, and was not adopted); **eleven crates** (`planeter-i18n` is new and went first); rehearsal run `43575291310` (both architectures: build, image run with prikk 0.57.0, glibc check, push, identity,
  manifest list, attestation; the rehearsal package); the architect's gates immediately before the tag on advisory-database HEAD `4ef2df8e806a65e2f1ecc14f56f51249062b23d6`: `cargo deny` and `cargo audit` exit 0 with no ignore, 1,233 tests with prikk and 1,233 without, CI green on the tag commit;
  tag `51dcc9e` (signed, bare `0.6.0`); Release run `43579591208`, every job green (the rehearsal-only manifest job skipped as designed); verified after the fact: both tarballs' checksums (`sha256sum -c`) and build-provenance attestations (`gh attestation verify`, source ref `refs/tags/0.6.0`, commit `51dcc9e`),
  `planeter --version` of the x86_64 binary (`planeter 0.6.0`, commit `51dcc9e`, `prikk-floor 0.57.0`; `build-info.txt`: requires prikk >= 0.57.0), the image's attestation (`gh attestation verify oci://ghcr.io/prikk-vcs/planeter:0.6.0`, source ref `refs/tags/0.6.0`) and, from the workflow log, the image run on both architectures (`planeter 0.6.0`, `prikk 0.57.0`, glibc check OK against Debian 13's 2.41);
  crates.io: eleven crates in the order above, all exit 0 (no rate-limit delay for the new name `planeter-i18n`), then `cargo install planeter --version 0.6.0 --locked` and `cargo install planeter-client --version 0.6.0 --locked` build and run (`planeter 0.6.0`, `planeter-client 0.6.0`; the client's refusal of an unknown language names `en, ja`). The `commit unknown` of the crates.io installs is expected (no git checkout). Not verified by the architect: the image run on this host (no docker here; the workflow's own run is the evidence).

- **0.7.0 (2026-11-18).** The release candidate `c5dd85c` (reviewed Approved, D-84; the client fix IS-59 on top of `b1ff4b5`), then four data and docs commits before the tag: the third and the fourth records of the owner's Japanese reading (`5c724f4`, `5f8a81a`: the owner read the 95 messages of the review view and the client's `propose`, then the 24 the architect had reworded, `1392a1e`, and passed them), and one docs-only commit that dated the CHANGELOG heading (`4402999`, the tag commit; CI green); prikk floor **0.57.0** (unchanged); declared minimum compiler **1.89.0** (unchanged); compiler pin **1.99.1** (1.100.0 existed, five days old, not adopted); **eleven crates, none new**; **no rehearsal**: the release chain (`.github/`, `Dockerfile`) was unchanged since the rehearsal of the pinned gate tools (run `43602697705`, `git diff` empty); the architect's gates immediately before the tag on advisory-database HEAD `233155b4025b854c68a4b199c0e32d7fd53291a2` (1,527 advisories): `cargo deny` 0 and `cargo audit` (the pinned 0.23.0) 0 with no ignore, 1,328 tests with prikk 0.57.0 and 1,328 without, ENF-2, doc, msrv 1.89.0, the dry run at 0.7.0 with a fresh `CARGO_TARGET_DIR`, the sheet at 0 to read; tag `4402999` (signed, bare `0.7.0`); Release run `44111894575`, every job green (the rehearsal-only manifest job skipped as designed); verified after the fact: both tarballs' checksums (`sha256sum -c`) and build-provenance attestations and the image's attestation (`gh attestation verify`, source ref `refs/tags/0.7.0`, commit `4402999`), `planeter --version` of the x86_64 binary (`planeter 0.7.0`, commit `4402999`, `prikk-floor 0.57.0`; `build-info.txt`: requires prikk >= 0.57.0); crates.io: eleven crates in the order above, all exit 0, then `cargo install planeter --version 0.7.0 --locked` and `cargo install planeter-client --version 0.7.0 --locked` build and run (`planeter 0.7.0`, `planeter-client 0.7.0`; the client's refusal of `--proposal` with `--title` reads in Japanese under `LC_ALL=ja_JP.UTF-8`). The `commit unknown` of the crates.io installs is expected. Not verified by the architect: the image run on this host (no docker here; the workflow's own run is the evidence).

- **0.8.0 (2026-11-21).** The release candidate `32494f6` (reviewed Approved, D-104; the fix handoff on top of `17e7aae`, which was approved with one required fix, D-103), then two commits before the tag: the fifth record of the owner's Japanese reading (`131bb78`) and the docs-only tag commit (`0dd187a`, the tag commit; CI green, run `44904370573`); prikk floor **0.58.0** (**moved from 0.57.0: a breaking prerequisite, first in the notes**; `MIN_PRIKK_VERSION`, `release.yml`, `ci.yml` and the `Dockerfile` agree, `planeter-floor-check`); declared minimum compiler **1.89.0** (unchanged); compiler pin **1.99.1** (1.100.0 existed, nine days old on 2026-11-21, and was not adopted); **eleven crates, none new** (`planeter-prikk`'s package now carries the 19 JSON documents of its reliance test, 12 KB; 72 files); **the release chain changed, so a rehearsal was run:** the BuildKit pin moved from v0.33.1 to **v0.34.2** (IS-60; index `sha256:c5f8862f…`, revision `8c579433…` = the tag's commit; the two advisories that named v0.33.1 are fixed in it), rehearsal run `44872932579` on `c6dd8a4` (both architectures); and the base image moved to the `trixie-20261104-slim` index `sha256:a72b4433…` (apt 3.0.4, DSA-6607-1), rehearsal run `44874110381` on `84c1fe4` (both architectures: build, image run with prikk 0.58.0, glibc check, push, identity, manifest list, attestation; the rehearsal package); the architect's gates immediately before the tag on advisory-database HEAD `55e1c3dfbd834237a05bbbf7b50ba3b5be27b662` (1,555 advisories): `cargo deny` and `cargo audit` (the pinned 0.23.0) exit 0 with no ignore, 1,467 tests with prikk 0.58.0 (three runs by the dev team, one by me) and 1,467 without (4 ignored), ENF-2 (both binaries; the release `planeter` does not contain `PLANETER_FAILPOINT`), doc, msrv 1.89.0, the dry run at 0.8.0 with a fresh `CARGO_TARGET_DIR`, the sheet at 0 to read; the Japanese: the fifth record of the owner's reading (2026-11-21, commit `17e7aae`, sheet fingerprint `7fab73d0fe483542`, 860 messages): the 107 messages of the release read and accepted, none flagged, the sheet at 0 to read; tag `0.8.0` (object `1aacf8f4a1dc…`, on `0dd187a`; signed, bare); Release run `44908650694`: **the first attempt failed at `image (arm64, native)`, in the glibc step, by a broken pipe between `docker run` and `head` (IS-67, before any push, nothing written); only that job was re-run and every job was green, the rehearsal-only manifest job skipped as designed**; verified after the fact: both tarballs' checksums (`sha256sum -c`) and build-provenance attestations and the image's attestation (`gh attestation verify`, source ref `refs/tags/0.8.0`, commit `0dd187a`), `planeter --version` of the x86_64 binary (`planeter 0.8.0`, commit `0dd187a`, `prikk-floor 0.58.0`; `build-info.txt`: requires prikk >= 0.58.0), the release binary does not contain `PLANETER_FAILPOINT`; crates.io: eleven crates in the order above, all exit 0 (published from a worktree of the tag), then `cargo install planeter --version 0.8.0 --locked` and `cargo install planeter-client --version 0.8.0 --locked` build and run (`planeter 0.8.0`, `planeter-client 0.8.0`; the client's help reads in Japanese under `LC_ALL=ja_JP.UTF-8`). The `commit unknown` of the crates.io installs is expected. Not verified by the architect: the image run on this host (no docker here; the workflow's own run is the evidence).

- **0.9.0 (2026-11-25).** The release candidate `00d128d` (reviewed Approved, D-121), then two commits before the tag: the sixth record of the owner's Japanese reading (`09341c9`) and the docs-only tag commit (`082a5aa`; CI green, run `45497227573`); prikk floor **0.58.0** (unchanged: `MIN_PRIKK_VERSION`, `release.yml`, `ci.yml` and the `Dockerfile` agree, `planeter-floor-check`; prikk 0.59.0 was not released when the candidate was made, and the re-baseline on it follows this release); declared minimum compiler **1.89.0** (unchanged); compiler pin **1.99.1** (1.100.0 existed, twelve days old on 2026-11-24, and was not adopted); **eleven crates, none new**; **the release chain changed since 0.8.0, so rehearsals were run:** the base image moved to the `trixie-20261123-slim` index `sha256:8aa5a7bf…` (Debian 13.8: glibc 2.41-12+deb13u5, zlib CVE-2026-85091 and CVE-2026-27171, OpenSSL 3.5.9), rehearsal run `45375363159` on `7e23768` (both architectures); the glibc step was rewritten for IS-67 (the broken pipe of the 0.8.0 tag run's arm64 job), rehearsal run `45169443994` on `646be6a` (both architectures); the 0.8.0 rehearsals (`44872932579`, `44874110381`) stand for the pins they proved (BuildKit v0.34.2; the chain is otherwise unchanged); the architect's gates immediately before the tag on advisory-database HEAD `10db6998b5d74ec438bcf0763125bd425a068a8f` (1,567 advisories): `cargo deny` and `cargo audit` (the pinned 0.23.0) exit 0 with no ignore, 1,520 tests with prikk 0.58.0 and 1,520 (4 ignored) without, ENF-2 (both binaries; the release `planeter` contains neither `PLANETER_FAILPOINT` nor `operator_after_`), doc, msrv 1.89.0, the dry run at 0.9.0 with a fresh `CARGO_TARGET_DIR`, CI green on the tag commit; the Japanese: the sixth record of the owner's reading (2026-11-25, commit `71e1e92`, sheet fingerprint `d1d0dc0468d880ad`, 897 messages): the 37 messages of the release read and accepted, none flagged, the sheet at 0 to read; tag `0.9.0` (object `56f08d5829ae…`, on `082a5aa`) (signed, bare `0.9.0`); Release run `45512136057` (success at the first attempt on every job; the glibc step passed; the rehearsal-only manifest job skipped as designed); verified after the fact: both tarballs' checksums (`sha256sum -c`) and build-provenance attestations and the image's attestation (`gh attestation verify`, source ref `refs/tags/0.9.0`, commit `082a5aa`), `planeter --version` of the x86_64 binary (`planeter 0.9.0`, commit `082a5aa`, `prikk-floor 0.58.0`; `build-info.txt`: requires prikk >= 0.58.0), `strings` of the release binary finds neither `PLANETER_FAILPOINT` nor `operator_after_`; crates.io: eleven crates in the order above, all exit 0 (published from a worktree of the tag), then `cargo install planeter --version 0.9.0 --locked` and `cargo install planeter-client --version 0.9.0 --locked`. `planeter 0.9.0` and `planeter-client 0.9.0` installed from the registry with `--locked` build and run (the Japanese `planeter operator --help` reads under `LC_ALL=ja_JP.UTF-8`; `commit unknown` of the crates.io installs is expected). Not verified by the architect: the image run on this host (no docker here; the workflow's own run is the evidence).

- **0.10.0 (2026-11-28).** The release candidates `3454e16` (reviewed: T1–T8 approved, a fix round assigned, D-149) and `d33ac8d` (the second round, reviewed Approved, D-152), then two commits before the tag: the wording of the seventh record of the Japanese (`b92996e`) and the docs-only tag commit (`f865bfe`); prikk floor **0.58.0** (unchanged: `MIN_PRIKK_VERSION`, `release.yml`, `ci.yml` and the `Dockerfile` agree, `planeter-floor-check`; prikk 0.59.0 was released on 2026-11-28 and was tried, the whole workspace's tests passing against it, and the floor stays 0.58.0: moving it is its own handoff); declared minimum compiler **1.89.0** (unchanged); compiler pin **1.99.1** (1.100.0 existed, sixteen days old, and 1.100.1, one day old, on 2026-11-28, and neither was adopted); **eleven crates, none new**; **the release chain did not change since 0.9.0's rehearsals** (`release.yml`, the `Dockerfile` and `supply-chain.yml` are byte-identical to the rehearsed commit `7e23768`: `git diff --stat 7e23768..d33ac8d -- .github/workflows/release.yml Dockerfile .github/workflows/supply-chain.yml` is empty; only `ci.yml` changed, to install the pinned prikk in the `build` job), so 0.9.0's rehearsals (`45375363159`, `45169443994`) stand and no new rehearsal was run; the release tier on the tag commit `f865bfe` (the dev team's run, advisory-database HEAD `3eebb903ba6c43f60c57dc0e15fa61eef06231d1` of 2026-11-28, 1,571 advisories: `cargo deny` 0.20.2 and `cargo audit` 0.23.0 exit 0 with no ignore, **1,697 tests with prikk 0.58.0 three times in a row and 1,697 without**, the whole table exit 0) and the architect's own review tier on the same commit (run with the real prikk 0.59.0 first on `PATH`: 1,697 passed, 0 failed), ENF-2 (both binaries; the release `planeter` contains neither `PLANETER_FAILPOINT` nor `operator_after_`), doc, msrv 1.89.0, the dry run at 0.10.0 with a fresh `CARGO_TARGET_DIR`, CI green on the tag commit; the Japanese: the 160 new messages were read on 2026-11-28 by the project's architect (an AI assistant, not a native speaker of Japanese) on the owner's delegation: 35 corrected, 3 signed ones corrected for one word, none flagged (the tool's line is in the notes); tag `e366b998f15c7a959dab6a05fcf61c346fe0167a` (signed, bare `0.10.0`, on `f865bfe`); Release run `46133507238` (green at the first attempt on every job; the rehearsal job skipped, as it must be); verified after the fact: both tarballs' checksums, the build-provenance attestations of both tarballs and of the image `ghcr.io/prikk-vcs/planeter:0.10.0` (source ref `refs/tags/0.10.0`, commit `f865bfe0`), `planeter 0.10.0` / `prikk-floor 0.58.0` from the x86_64 tarball, no failpoint string in the release binary; crates.io: eleven crates in the order above, **all exit 0**, then `cargo install planeter --version 0.10.0 --locked` and `cargo install planeter-client --version 0.10.0 --locked`, both exit 0 and both run (`planeter 0.10.0`, `planeter-client 0.10.0`; "commit unknown" is what an install from the registry says).

- **0.11.0 (2026-12-02).** The release candidate `2107cbf` (reviewed: approved on its substance, D-158; **the release tier ran on `8748c80`**, whose diff to `2107cbf` is `CHANGELOG.md` and nothing else), then four commits before the tag: the racy case of the heat runner's shell tests made deterministic (`aa918b8`), the wording of `stage.verifies.received` (`5aab6a0`), the eighth record of the Japanese (`76f868e`) and the docs-only tag commit (`8dea7b5`); prikk floor **0.60.0** (**moved from 0.58.0: a breaking prerequisite, first in the notes**; `MIN_PRIKK_VERSION`, `release.yml`, `ci.yml`, the `Dockerfile` and `planeter-client`'s `PRIKK_FLOOR` agree, `planeter-floor-check`; the release assets' SHA-256 taken from prikk's release and checked twice, amd64 `60228b79b354687535f14abdff90b9c653c84d9d4f4bee72766410714ea2beb8`, arm64 `58236586f38361dd27c334a307abc8062c7e576254f96362c14c6b66a7aeb9ec`); declared minimum compiler **1.89.0** (unchanged); compiler pin **1.99.1** (1.100.0 and 1.100.1 existed and were not adopted); BuildKit **v0.34.2** (v0.35.1 existed and was not adopted); the action pins and the base image unchanged (the pins review of the candidate: nothing moved); **eleven crates, none new**; **the release chain changed in one value only**, the version of prikk in three files (`git diff 0.10.0..8748c80 -- .github Dockerfile` is three one-line changes), **so no rehearsal was run** (see "Rehearsal") and **the dry run of `release.yml` from `main` on the candidate was green** (run `46646663837`: both architectures' images ran `prikk 0.60.0` and `planeter 0.11.0` and passed the glibc check); the release tier on `8748c80` (the dev team's run, 21:50 to 23:17 on 2026-12-01, advisory-database HEAD `de4a3c7e9234de943aab02d2def9a317873c6dc4` of 2026-12-01, 1,593 advisories: `cargo deny` and `cargo audit` exit 0, **1,710 tests with prikk 0.60.0 three times in a row and 1,710 without**, the whole 17-step table exit 0, `package-keys` over 456 files of the eleven packages); **the local tier's log did not name its tools** (IS-79, below): the tier puts `.git-exclude/tmp/gate-tools/bin` first on `PATH`, where `cargo-deny` 0.20.2 and `cargo-audit` 0.23.0 were installed, so by its code it ran the pins (the `cargo-audit` 0.22.2 that was reported at the time was the developer's own `~/.cargo/bin` binary, looked at afterwards: a different file), but the log could not show it; CI's `supply-chain` job installed the pins, `cargo-deny` 0.20.2 and `cargo-audit` 0.23.0, and was green; the tag commit follows the rule "a tag commit after a release-tier commit" (see "Before the tag"): its diff from `8748c80` is `tools/tests/run-capped.sh`, the catalog wording with the test that quotes it, the Japanese record data and documents, and it was judged on CI green on it (all jobs) and the targeted tests of what changed; the upgrade of a real 0.10.0 data directory (every table and row identical) and a real creation through the release binary with prikk 0.60.0 are the candidate's evidence; the Japanese: the 3 new messages were read on 2026-12-02 by the project's architect (an AI assistant, not a native speaker of Japanese) on the owner's delegation, one of them reworded, none flagged (the tool's line is in the notes); CI green on the tag commit, all eight jobs: run `46681811052` (`client (macos-15)` was cancelled twice for want of a runner and passed at the third attempt; nothing else was re-run); tag `9af179c2cabd398c81ade126077203e5cb00f997` (signed, bare `0.11.0`, on `8dea7b5`); Release run `46768821661` (green at the first attempt on every job; the rehearsal job skipped, as it must be); verified after the fact: both tarballs' checksums, the build-provenance attestations of both tarballs and of the image `ghcr.io/prikk-vcs/planeter:0.11.0` (source ref `refs/tags/0.11.0`, commit `8dea7b5e`), `planeter 0.11.0` / `prikk-floor 0.60.0` from the x86_64 tarball, `requires: prikk >= 0.60.0` in its build info, no failpoint string in the release binary; crates.io: eleven crates in the order above, **all exit 0**, then `cargo install planeter --version 0.11.0 --locked` and `cargo install planeter-client --version 0.11.0 --locked`, both exit 0 and both run (`planeter 0.11.0`, `planeter-client 0.11.0`, "commit unknown" as an install from the registry says).

- **0.12.0 (released 2026-12-07).** Prikk floor **0.63.0** (**moved from 0.60.0: a breaking prerequisite, first in the notes**; `MIN_PRIKK_VERSION`, `release.yml`, `ci.yml`, the `Dockerfile` and `planeter-client`'s `PRIKK_FLOOR` agree, `planeter-floor-check`); **prikk's archives are pinned by checksum in the tree** (`prikk.sha256`, new in this release); prikk **0.64.0 exists (2026-12-06), not adopted**; declared minimum compiler **1.89.0** (unchanged); compiler pin **1.99.1** (1.100.0 and 1.100.1 exist and were not adopted); BuildKit **v0.34.2** (v0.35.1 exists and was not adopted); the action pins and the base image unchanged; **eleven crates, none new**; **the release chain changed since 0.11.0** (the `Dockerfile` copies `prikk.sha256`; `release.yml` runs the image gate before anything is pushed or attested), so a rehearsal is run on the candidate. **Finish (2026-12-07):** the candidate `a58d55c` (the release tier: 17 steps, exit 0, 7736 tests, advisory database `7720381ba9643c278c87f0a39c94c5e129d1522d`; the rehearsal run `47641723655`, whose x86_64 binary was the one tried on the upgrade from 0.11.0 and whose image was the one shown to a browser); the Japanese record of 2026-12-06 (commit `31e8437`, sheet fingerprint `a4c5a57ee401aad6`, 131 read, 5 corrected); `package-keys` also in CI's `build` job and the review tier; prikk 0.64.0 tried once in CI (the tests that run prikk passed; the floor and pin checks failed as they must). **The release (2026-12-07):** the tag commit `97318e5` (CI run 47717466308, all 8 jobs; a dry run of `release.yml` on it, 47719023426, green; documents, catalog, sign-off data, three gate scripts and one CI step only since the tier: no second tier); the signed tag `0.12.0` made by the architect on the owner's authorization; **the Release run `47723856085` green** (gates, both binaries, both native image jobs, the image manifest list and its attestation, the GitHub release with two tarballs, their `.sha256` and build-info); **verified after it:** the x86_64 tarball's checksum (`sha256sum -c`: OK), `gh attestation verify` of the tarball and of `ghcr.io/prikk-vcs/planeter:0.12.0` (both exit 0), the build-info (commit `97318e5`, `prikk-floor 0.63.0`); **crates.io: all eleven crates published at 0.12.0 on 2026-12-07 in this section's order, from a worktree of the tag, compiler 1.99.1, each answering the registry's version list; no `cargo install` from the registry was run (a compile, left out for the machine's heat).** **Left to the owner:** deleting the rehearsal's `planeter-rehearsal` package; the 0.11.0 known-problem note.

- **0.12.1 (released 2026-12-08).** A patch. Candidate `068505c` (approved as content, D-191); then client wording and the tenth Japanese reading (`bb6ea65`, `bbc3624`, D-192), the notes (`2e4a1b9`) and the tag commit `5943f18` (the date, written as the last step of preparation: the owner's rule, step 6 of "Before the tag"; D-193, D-194). prikk floor **0.63.0** (unchanged); minimum compiler **1.89.0**, pin **1.99.1**; eleven crates, none new. **The release chain did not change since 0.12.0, so no rehearsal.** The development machine was hot, so the evidence came from CI (D-189): on `5943f18`, CI `48085915022` and a dispatch `48085934703` with the **publish dry run** (all jobs); on the candidate, the dry run of `release.yml` (`48049335161`) and the upgrade look from 0.12.0; no local release tier, no loaded repeats. Pins compared before the tag: the four actions, the base image and `cargo-audit` current; BuildKit (v0.35.1), `cargo-deny` (0.22.3) and the compiler (1.100.1) newer and not adopted. `deny` and `audit` run again immediately before the tag (1,629 advisories, exit 0; the local `cargo-audit` was 0.22.2, CI's the pinned 0.23.0). Tag `0.12.1` (signed, bare); Release run `48089596151`, every job at the first attempt. Verified after the fact: both tarballs' checksums and build-provenance attestations and the image's attestation (`gh attestation verify`, source ref `refs/tags/0.12.1`); the x86_64 binary says `planeter 0.12.1`, commit `5943f18`, `prikk-floor 0.63.0`, and holds no `PLANETER_FAILPOINT`. crates.io: eleven crates in the order below, from a worktree of the tag with `--no-verify` (each had been built from its package by CI on the same commit), all published and not yanked. **Not run: `cargo install` from the registry; the image on this host.**
- **0.12.2 (released 2026-12-12).** A patch: three faults in released versions (a delivery's previous generation removed; a sign-in surviving a password change or disable; a failed `COMMIT` leaving a transaction open). Candidate `f72c63c` (D-203) and the tag commit `f0c1a3a` (documents only: the security review, the threat model, the Japanese line, the date). prikk floor **0.63.0** (unchanged); minimum compiler **1.89.0**, pin **1.99.1**; eleven crates, none new. **The release chain did not change since 0.12.1, so no rehearsal.** The development machine was not quiet, so the evidence came from CI (D-189): on `f72c63c`, CI `48957302358`, a dispatch `48957312861` with the publish dry run, the `release.yml` dry run `48957310732`, the upgrade look from 0.12.1 with the way back, and a browser pass; on `f0c1a3a`, CI `48959042675` and a dispatch `48959135205` with the publish dry run (all jobs); no local release tier, no loaded repeats. Pins compared before the tag: the four actions, the base image and `cargo-audit` current; BuildKit (v0.35.2, nine advisories with no path in our use: IS-121), `cargo-deny` (0.22.3) and the compiler (1.100.1) newer and not adopted. `deny` and `audit` run again immediately before the tag (1,641 advisories, exit 0; the local `cargo-audit` was 0.22.2, CI's the pinned 0.23.0). Tag `0.12.2` (signed, bare); Release run `48960357416`, every job at the first attempt. Verified after the fact: both tarballs' checksums and build-provenance attestations and the image's attestation (`gh attestation verify`, source ref `refs/tags/0.12.2`); the x86_64 binary says `planeter 0.12.2`, commit `f0c1a3a`, `prikk-floor 0.63.0`; neither binary holds `PLANETER_FAILPOINT`. crates.io: eleven crates in the order below, from a worktree of the tag with `--no-verify` (each had been built from its package by CI on the same commit), all published and not yanked. **Not run: `cargo install` from the registry (the machine was busy at the one check); the image on this host.**
- **0.13.0 (released 2026-12-16).** **The storage behind one interface** (RFC 016 stage 1; no change a person sees: the equality look is equal, the database file is untouched, 0.12.2 opens a database 0.13.0 used). Candidate: the commit that moves the version and the documents only (the code is the five reviewed packages D1, D2a, D2b, D2b-fix and D2c). prikk floor **0.63.0** (unchanged); minimum compiler **1.89.0**, pin **1.99.1**; **twelve crates, one new: `planeter-store-sqlite`** (after `planeter-auth` in the publish order; its name was free on crates.io, checked 2026-12-15: HTTP 404). **The release chain did not change since 0.12.2** (`git diff 0.12.2..HEAD -- .github/workflows/release.yml Dockerfile` is empty), so no rehearsal. The date was written at the tag commit, as the last step. **The development machine was busy, so the evidence came from CI (D-189) and from the team's looks on the candidate.** Candidate `45c3785` (CI `49675033270`, a dispatch `49675051929` with the publish dry run, the `release.yml` dry run `49675055992`; approved D-223) and the tag commit `6fe961e` (documents only: the date, the Japanese line; CI `49689257098` and a dispatch `49689271553` with the publish dry run, all jobs). Pins compared before the tag: unchanged from 0.12.2's table; BuildKit v0.34.2 (v0.35.2 exists, the same nine advisories, none with a path here: IS-121), `cargo-deny` 0.20.2 (0.22.3 exists) and the compiler (1.99.1; 1.100.1 exists) not adopted; prikk floor 0.63.0 (0.68.0 released 2026-12-16, PK-112, not adopted). `deny` and `audit` run again immediately before the tag (advisory database of 2026-12-15, 1,651 advisories, exit 0 each; the pinned `cargo-audit` 0.23.0). Tag `0.13.0` (signed, bare); Release run `49691985310`, every job at the first attempt. Verified after the fact: both tarballs' checksums and build-provenance attestations and the image's attestation (`gh attestation verify`, source ref `refs/tags/0.13.0`); the x86_64 binary says `planeter 0.13.0`, commit `6fe961e`, `prikk-floor 0.63.0`, and holds no `PLANETER_FAILPOINT`. crates.io: **twelve crates** in the order below, from a worktree of the tag with `--no-verify` (each had been built from its package by CI on the same commit), all published and not yanked; `planeter-store-sqlite` is the new name. **Not run: the release tier to its end on the development machine; `cargo install` from the registry; the image on this host.**
- **0.14.0 (2026-12-26).** **A compatibility release: the prikk floor moves from 0.63.0 to 0.70.0** (prikk's GHSA-mpvf-89j5-w9rv: 0.61.0 to 0.69.0 can store a maintainer signature forged under a retired key's id from an altered archive or bundle; planeter takes archives from people). Scope: SCHEDULE D-226; the packages are the floor packages to 0.68.0 and 0.69.0 (three), `ammonia` 4.2.7 and the 0.70.0 floor package, each read and pushed; the candidate is the commit that moves the version and the documents only (no code changed). **No schema change** (0.13.0 opens a database 0.14.0 used: integrity check `ok`, `sqlite_master` and `user_version` identical in four copies). prikk floor **0.70.0** (`MIN_PRIKK_VERSION`, `PRIKK_FLOOR`, `PRIKK_VERSION` in `ci.yml`, `release.yml` and the `Dockerfile`, and `prikk.sha256`: three equal sources for each of the four archives, `planeter-floor-check` and `planeter-pin-check` agree); minimum compiler **1.89.0**, pin **1.99.1**; **twelve crates, none new** (the publish order above holds: checked against `cargo metadata`; the version `0.14.0` is free for every one of them on crates.io, anonymous request, HTTP 404 for each). **The release chain changed only in the prikk version** (`git diff 0.13.0..HEAD -- .github/workflows/release.yml Dockerfile`: one line in each, `PRIKK_VERSION`; `ci.yml`: the same one line), so no rehearsal. The date is written at the tag commit, as the last step. Pins read on the candidate: the actions, the compiler (1.99.1; 1.101.0 exists), `cargo-deny` 0.20.2 (0.22.3 exists), `cargo-audit` 0.23.0 and BuildKit v0.34.2 (v0.35.2 exists, nine advisories published after 2026-12-01, none with a path here: IS-121) are not moved; the base image's digest is not moved (a newer `trixie-slim` was published 2026-12-20); **the newest prikk is 0.70.0** (no 0.71.0 yet; not tried here). **At the tag:** the candidate `c0a3aab` (code of `09d3ba9`: the version, 19 lock lines) was read and approved (D-237) after the five packages (the floor packages to 0.68.0, 0.69.0 (two fixes) and 0.70.0, and `ammonia` 4.2.7); CI on the candidate green on every job (the push run `51933114716` and a dispatch with the publish dry run `51933122982`, which packaged the twelve crates at 0.14.0; `client (macos-15)` was cancelled with no step started in both and passed on re-run), and the dry run of `release.yml` (`51933125467`: gates, both builds and both images green); `deny` and `audit` run again immediately before the tag (advisory database `bc59f0e`, 1,691 advisories, 215 crates: `cargo deny` ok in all four, `cargo audit` exit 0; the local tools were the pinned 0.20.2 and 0.23.0); the tag commit `f7da1aa` (documents only: the date, written last) with CI green: the push run `51935858535` and the dispatch `51935900167` (publish dry run). Tag `0.14.0` (signed, bare) on `f7da1aa`; Release run `51937642233`, every job at the first attempt (the rehearsal job skipped, as it must be). **Verified after the fact:** both tarballs' checksums (`sha256sum -c`), the build-provenance attestations of both tarballs and of the image `ghcr.io/prikk-vcs/planeter:0.14.0` (`gh attestation verify`, source ref `refs/tags/0.14.0`, exit 0), the x86_64 binary says `planeter 0.14.0`, commit `f7da1aa`, `prikk-floor 0.70.0`, `requires: prikk >= 0.70.0` in its build info, no `PLANETER_FAILPOINT` in it. **crates.io:** the twelve crates in the order above, from a worktree of the tag with `--no-verify` (each had been built from its package by CI on the same commit), all exit 0, all present at 0.14.0 and not yanked. **Not run:** the release tier to its end on the development machine (the dev team's window ended in the second run: 2,040 passed, 0 failed in the first; CI's `build` job is the whole-suite run), `cargo install` from the registry, the image on this host.
- **0.15.0 (2026-12-28; the tag commit is the one that carries this date, the Japanese sign-off and the notes' small corrections; the Release run and crates.io are recorded below when read).** **Groundwork for the storage plan, with one fault of the account step fixed**: the database file knows its own version (`schema_migrations`; migration 1 is the 0.14.0 schema made by one path), every program that opens it (the server and each `planeter operator` command) brings it up to date or refuses a newer one before any write, and says so in one sentence (four new messages, English and Japanese); an open of a current file writes nothing (the account step of 0.10.0 to 0.14.0 ran at every start, in quadratic time). **Nothing a person sees changes** (the equality look: 431 replies equal byte for byte against 0.14.0; the only difference in the databases is the new table with one row). **0.14.0 opens a database 0.15.0 used** (the way-back look, released 0.14.0 with prikk 0.70.0: `integrity_check` `ok`, the objects of `sqlite_master` identical, a sign-in, two operator commands, repositories read; then 0.15.0 again with nothing to migrate and nothing written). Code: the reviewed packages (the corpus of real databases, the migration machinery, the messages and the operator commands), then the candidate commits: one wording change (`schema_too_new` says before what the backup was taken) and the version; the notes are the documents commit. prikk floor **0.70.0** (unchanged: `MIN_PRIKK_VERSION`, `PRIKK_FLOOR`, `release.yml`, `ci.yml`, the `Dockerfile` and `prikk.sha256` are not touched; `git diff 0.14.0..HEAD -- .github Dockerfile prikk.sha256` is empty, so no rehearsal); **every run of the candidate's evidence used the 0.70.0 binary fetched by `tools/upgrade-look/fetch.py` and checked against the published checksum, first on `PATH`**; prikk 0.71.0 exists (2026-12-27) and was **not tried** (the move to it is 0.16.0). Minimum compiler **1.89.0**, pin **1.99.1**; **twelve crates, none new** (the publish order above holds, checked against `cargo metadata`; the version `0.15.0` is free for every one of them on crates.io: anonymous request, HTTP 404 for each; every crate name exists at earlier versions). `Cargo.lock` moves by the nineteen version lines of the workspace packages and nothing else. **Tag `0.15.0` (signed, bare) on `f331297`**; `deny` and `audit` 0.23.0 exit 0 on it immediately before (database of 2026-12-27, 1,695 advisories, none); CI green on it (push run `52214538610`, its macOS job cancelled twice for lack of runner capacity and green on the third attempt; the dispatch with the publish dry run `52214607166` green at the first); the Release run `52220170384` green at the first attempt (gates, both builds, both images, the image manifest list and attestation, the release assets); the SHA-256 of both tarballs checked, and the attestations of both tarballs and of the image verified against `prikk-vcs/planeter` and `refs/tags/0.15.0` (commit `f331297`); the build-info names prikk floor 0.70.0. **All twelve crates are published at 0.15.0** (from a worktree of the tag, `--no-verify --locked`, in the order above; each answers HTTP 200 on crates.io).
- **0.16.0 (2026-12-30; the tag commit is the one that carries this date and the documents' release wording; the Release run and crates.io are recorded below when read).** **A compatibility release: the prikk floor moves from 0.70.0 to 0.71.0** (`archive export` leaves out what was taken back and holds about 3.0 × the largest stored file; the import waits for the disk once per chunk). Scope: SCHEDULE D-248, D-252; the packages are the floor package (T0 to T5), its follow-ups (T6 the import constant, T7 the stale-lock measurement, T8 the kill points, T9 a doc link), K (the server clears the five locks a failed archive export leaves), the 0.72.0 look, the torn containers (N0 to N6) and the unlock line (P1, P2), each read and pushed. **No database change** (0.15.0 opens a database 0.16.0 used). prikk floor **0.71.0** (`MIN_PRIKK_VERSION`, `PRIKK_FLOOR`, `PRIKK_VERSION` in `ci.yml`, `release.yml` and the `Dockerfile`, and `prikk.sha256`: `planeter-floor-check` and `planeter-pin-check` agree); **prikk 0.72.0 (the newest published, 2026-12-29) was measured and is admitted** (the floor is a minimum); minimum compiler **1.89.0**, pin **1.99.1**; **twelve crates, none new** (the publish order above holds, checked against `cargo metadata`; the version `0.16.0` is free for every one of them on crates.io: anonymous request, HTTP 404 for each; every crate name exists at earlier versions). `Cargo.lock` moves by the nineteen version lines of the workspace packages and nothing else. **The release chain changed only in the prikk version** (`git diff 0.15.0..HEAD -- .github/workflows/release.yml Dockerfile`: one line in each, `PRIKK_VERSION`; `ci.yml`: the same line, and the corpus self-tests of K4), so no rehearsal. The date is written at the tag commit, as the last step. **Not in the candidate:** the weekly workflow that runs the tests with the newest prikk (IS-152): `planeter-pin-check` refuses a workflow that downloads prikk and does not check it against `prikk.sha256`, and teaching the gate is a decision that was not taken in the candidate's package. **At the tag:** the evidence is in the candidate's review request (the release tier, the equality look, the upgrade look from the released 0.15.0 with prikk 0.71.0 and with 0.72.0 first, the kill matrix); CI, the publish dry run and the dry run of `release.yml` are read on the pushed candidate; `deny` and `audit` run again immediately before the tag. **Released: tag `0.16.0` (signed, bare) on `9031246`** (the tag commit: documents only, the date and the release wording); `deny` and `audit` 0.20.2 and 0.23.0 exit 0 on it immediately before (1,711 advisories, none); CI green on it (push run `52704218664`; the dispatch with the publish dry run `52704256535`); the Release run `52706471348` green at the first attempt; the SHA-256 of both tarballs checked, and the attestations of both tarballs and of the image verified against `prikk-vcs/planeter` and `refs/tags/0.16.0`; the build-info names prikk floor 0.71.0. **All twelve crates are published at 0.16.0** (from a worktree of the tag, `--no-verify --locked`, in the order above; each answers HTTP 200 on crates.io).
- **0.17.0 (candidate; the date is written at the tag commit, as the last step).** **The first release whose database change an older program cannot undo: schema version 2** (RFC 016 Amendment 3, accepted 2026-12-28, D-254; scope `rfcs/handoffs/016-storage/scope-0-17-0-v1.md`, D-268, the owner chose A, D-269): the lower-case form of every handle stored in `org_roles`, `teams` and `repositories` (migration 2, `handle_keys_and_account_log`, one transaction, frozen by a SHA-256 of its text), a handle one name across the four tables (the writers check in their own transaction), and the two triggers that make `account_events` append-only; **run by an explicit act**, `planeter operator database upgrade [--yes]`, never by a start (a start on a file that needs it refuses with one sentence and changes nothing). The packages, each read and pushed: F (the plan), G1 (the act), G2 (migration 2 and the writers; with its addendum), A3 (the rewrite look, the readers of the commit tier, the kill test's wait), A4 (the act asks for the rewrite's room; D-279). The candidate is the commit that gates one warning (`POINTS` exists with the tests' feature only), the version and the documents. prikk floor **0.71.0** (unchanged: `MIN_PRIKK_VERSION`, `PRIKK_FLOOR`, `release.yml`, `ci.yml`, the `Dockerfile` and `prikk.sha256` are not touched; `git diff 0.16.0..HEAD -- .github/workflows/release.yml Dockerfile prikk.sha256` is empty and `ci.yml` differs by one comment, so no rehearsal); **the newest prikk is 0.72.0** (admitted by the 0.16.0 look; nothing newer, not tried here); minimum compiler **1.89.0**, pin **1.99.1**; **twelve crates, none new** (the publish order above holds, checked against `cargo metadata`; the version `0.17.0` is free for every one of them on crates.io: anonymous request, HTTP 404 for each). `Cargo.lock` moves by the nineteen version lines of the workspace packages and nothing else. **Evidence and what was not run are in the candidate's review request** (the equality look 0.16.0 against the candidate on a file the act had brought up; the upgrade look from the released 0.16.0 by the command; the released 0.14.0, 0.15.0 and 0.16.0 on the candidate's version-2 file and the way back by the copy; the kill matrix; the container's upgrade run on a copy of a volume). **Not part of the candidate:** the date, the tag, the release run, crates.io, `docs/security-review-0.17.0.md`.

## If a job fails

The workflow is idempotent up to `publish`: re-run the failed job with `gh run rerun <run-id> --failed`
(the tag's workflow file and the run's attested artifacts are reused). If `publish` cannot be
repaired, download the run's `planeter-*` artifacts (`gh run download <run-id> -p 'planeter-*'`) and
create the release by hand with the same asset set and the tag's `CHANGELOG.md` section; the
build-provenance attestations are bound to the tarball digests, so `gh attestation verify` still
holds. Never move or recreate a pushed tag.

## Security releases

An advisory or a threat-model control failure triggers an out-of-band patch release
(`X.Y.Z+1`) through the same workflow.

## crates.io (after the release run is green)

crates.io requires every intra-workspace dependency to carry a version, and rejects a crate whose
dependencies are not yet published — so publish in dependency order, each with the workspace version:

```sh
for c in planeter-i18n planeter-prikk planeter-store planeter-core planeter-auth planeter-store-sqlite planeter-ci planeter-registry \
         planeter-transport planeter-web planeter \
         planeter-client; do
  cargo publish -p "$c" --locked
done
```

That is the order cargo itself computes (**`planeter-store-sqlite`, the SQLite storage engine, joined in 0.13.0 and comes after `planeter-auth`: it lists `planeter-store`, `planeter-core` and `planeter-auth`, and only `planeter` lists it as a dependency (`planeter-transport`, `planeter-web` and `planeter` list it as a dev-dependency; the order above is checked against `cargo metadata` over every kind of dependency); twelve crates from then**. **`cargo package -p planeter-store-sqlite` alone fails offline until `planeter-store`, `planeter-core` and `planeter-auth` of the same version are on the registry** (it says "failed to select a version for the requirement `planeter-auth = "^0.13.0"`"; its dev-dependency also enables the `conformance` feature of `planeter-store` and of `planeter-auth`, which exist only in the same version): the workspace-level `cargo publish --workspace --exclude planeter-runner --dry-run --locked` below, and the real publication in the order above, resolve it; **`planeter-i18n`, the shared language registry, comes first: `planeter-web` and `planeter-client` depend on it** — eleven crates from the release after 0.5.0, which had ten; `planeter-web` depends on `planeter-transport`, so transport comes first; `planeter-client` depends only on `planeter-i18n`; it is last here so a failure leaves the server's crates complete). **Before the first
real publish, dry-run the whole set at once:** `cargo publish --workspace --exclude planeter-runner --dry-run --locked` packages every crate,
builds each from its package against the others' packages, and uploads nothing (cargo 1.90 or later; it replaces dry-running only the leaves, which
was all that could be done when a crate's internal dependencies were unpublished). `planeter-runner` stays unpublished (`publish = false`).
**What the dry run proves, and what it does not** (investigated for 0.6.0). It proves that every crate's package contains what its manifest needs, that its metadata is accepted, and
that each crate **builds from its own package** against the *other packages of the same run* (cargo puts them in a temporary registry, `target/package/tmp-registry`, that it prefers to
crates.io for the workspace's own crates). It does **not** prove: that crates.io accepts the upload (the owner's token and ownership, the rate limit for a **new crate name**, the size limits), that the
crates resolve against each other *as published* (before the first crate of a version is on the registry, there is nothing published to resolve against), or that `cargo install <crate> --locked` works
from the registry; those can only be shown by the real publication, in the order above, followed by installing each crate from the registry. **Run it with a fresh `CARGO_TARGET_DIR` (or a worktree that has built nothing).** A `target/` that already holds builds of the workspace can make the dry run compile a package against old objects: on 2026-11-14 a dry run at `70dff57` failed (`unresolved imports planeter_core::admission::store_signature` in `planeter-transport`) only because it reused the `target/` of an earlier run at an older commit that also said 0.5.0, and passed on a fresh worktree (reproduced on purpose: a dry run at `79adef0`, then the same worktree switched to `70dff57`, exit 101; fresh worktrees of `70dff57`, `4c53f2a` and the 0.6.0 candidate, exit 0, with cargo 1.100.0 and, for the first two, 1.99.1). It happened again at 0.6.0 + 0.7.0 work (the same commit, one worktree: exit 101 after the test gates had built the workspace in its `target/`, even with `target/package` removed; exit 0 with a fresh `CARGO_TARGET_DIR`: `E0599 no method named changes_summary` for the `planeter` binary against a transport that has it). Deleting `target/package` is not enough. The gates script therefore runs the dry run with a fresh target directory; a version bump also ends the problem for that version number only until the next change to a published API. **And the mirror of it: after a release, the dry run on `main` is meaningless until the next version bump.** Once a version is on crates.io, a dry run at that same number can resolve the workspace's own crates from the registry instead of from the packages of the run: on 2026-11-17 the architect's dry run at `c11d2d3` (a fresh `CARGO_TARGET_DIR`, version 0.6.0, which was already published) exited 101 because `planeter-web` was verified against the published `planeter-transport` 0.6.0, which lacks the fields added since (the dev team's runs of the same work exited 0; the difference is not explained). So the dry run of a release candidate is read only at the candidate's new version number, which is why the version moves in the candidate's first commit.
`planeter-client` was a **new crate name** in 0.5.0 (published then). In 0.6.0 **`planeter-i18n` is the new crate name** (checked 2026-11-14: the registry answers 404 for it, so it is not taken or reserved): it is published **first**, so publish the set promptly after the tag; the new-crate rate limit (a burst of five, then about one per ten minutes) applies to it only. `cargo package --list -p <crate>` shows
what each package contains; the client's package leaves out `tests/fixtures/` (the tests' TLS certificates and private keys). The crate name
`planeter` is reserved by the owner (a `0.0.0` placeholder, 2026-09-16).

**The tests of a published crate are the repository's, not the package's.** A package leaves out what a published crate must not carry: **`planeter-auth` and `planeter-client` leave out
`tests/fixtures/`** (the TLS certificates and private keys of their tests, the key table `oidc-alg-keys.json`, the OIDC test key `oidc-test-key.pem`, the provider stand-in and the interoperability
procedure), and **`planeter-web` leaves out four test files** (`tests/local_passwords.rs`, `tests/provider_held.rs`, `tests/session_lifetime.rs`, `tests/way_back.rs`) **and the one fixture `tests/fixtures/oidc-test-key.pem`** (its other fixtures are packaged).
**Running `cargo test` from an unpacked crate therefore fails the tests that read what the package leaves out** (a test that reads a missing fixture fails; the two that read the OIDC test key say which file is not in a published package): in `planeter-auth`, the unit tests of `src/oidc.rs` that sign a token and the integration tests `jwks_refresh`, `oidc_algorithms`, `oidc_curl_arguments` and `oidc_private_provider`; in `planeter-client`, the tests that start a TLS stand-in (`tests/http.rs`, through `tests/common`); in `planeter-web`, `tests/oidc.rs`.
That is by design and not a defect to repair with a skip (a skip could hide a fixture that is missing from the repository) or with a key literal in a packaged file (the
`package-keys` step would fail it): **the packages are built and verified by `cargo publish` (the dry run builds each from its package), and tested in the workspace**, where the tests run from the repository on every commit. (Development machine and release procedure, not the running service.)
