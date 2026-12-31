#!/bin/sh
# The project's gates, in four tiers (RFC 010 Amendment 1, D-138/D-140): one script, so that nobody keeps a copy.
#
#   tools/gates.sh --tier commit  [--fail-fast]
#   tools/gates.sh --tier review  [--commit REV] [--base REV] [--runs N] [--sheet FILE] [--no-ci] [--fail-fast]
#   tools/gates.sh --tier docs    --base EVIDENCE [--commit REV] [--no-ci] [--fail-fast]     (only for a diff of documents; NOT a release tier)
#   tools/gates.sh --tier release --sheet FILE [--commit REV] [--runs N] [--no-ci] [--fail-fast]     (--sheet is REQUIRED in the release tier)
#   tools/gates.sh --tier T --plan          (print what the tier would run, and stop)
#
# **Every tier** runs inside `tools/run-capped.sh` (the development-machine budget: it limits what running the gates takes from a developer's
# computer, and says nothing about what the server uses when it serves), with the limits that script derives from the machine and prints; uses
# **the compiler the release uses**, read from the pin in `.github/workflows/ci.yml` that `planeter-pin-check` reads (the toolchain that is not
# the `rust-version` one), through `RUSTUP_TOOLCHAIN`: if it is not installed the script says so, names the `rustup toolchain install` command
# and stops, **never falling back to `stable`**; prints the compiler version and the step list first; and ends with a table of every step's
# exit status and wall time (and CPU-seconds, read from the scope's `cpu.stat` as a difference around each step, and the scope's `memory.peak`
# so far, when cgroup v2 allows). Its exit status is the first failing step's, after the cleanup.
#
#   commit   a developer before pushing, **where the developer is** (no worktree, incremental builds on; it prints the versions of the tools it can see
#            and refuses nothing): fmt, floor-check, pin-check, clippy,
#            and `cargo test -p …` for the crates the diff touches (the whole workspace when `Cargo.toml`, `Cargo.lock`, `tools/`, `.github/`
#            or the `Dockerfile` changed; **except `tools/i18n-sheet/`, which is its own package, `planeter-i18n-sheet`, and nothing wider**: IS-82). The crates' dependents are not run here: CI runs the whole workspace on the pushed commit.
#            **IS-155: the readers.** A test that reads a path outside its own crate belongs to the tier of every crate it reads: `planeter-prikk`'s scans read the
#            sources of every crate, `planeter-web` reads the binary's, `planeter-client` the web crate's, the tools' tests read the documents. The set is
#            **derived from the test sources each time** (`derive_readers`: path literals that name another crate, a `read_dir` walk of `CARGO_MANIFEST_DIR/..`,
#            `join("../..")` and its siblings; never a list by hand), is **printed before the steps** (reader, what it reads, and why one was added), adds
#            `-p <reader>` when a crate it reads (or a `crates/*/src` file, or a document or root file) is in the diff, and is a **failure when empty** (the
#            derivation is then broken). **The rewrite look** (`tools/rewrite-look/gate.sh`, A3.0) is a step when a diff touches the migrations, the act's
#            command, the look, or any source that names what it drives; it is skipped, **with its reason printed**, where `unshare` or user namespaces are
#            not available (CI runs it on every push).
#   review   the architect, or a team member, on someone else's commit: **reads CI for that exact commit first** (`gh`) and refuses to go on
#            unless it is complete and green (`--no-ci` says so loudly), then runs what CI cannot: **planeter-prikk's sandbox tests on
#            this machine's own system**, once (`--runs N` for more), cargo-deny and cargo-audit on a **freshly fetched** advisory database (the tools pinned as the workflows
#            pin them, installed once per machine into `.git-exclude/tmp/gate-tools/`; **every tool the evidence relies on is named in the log with its
#            version and the path it resolved to, compared WHOLE with the pin of the gated commit, and a tool that is not the pin, or a prikk below the
#            floor of the gated commit, or none, stops the tier with one sentence**: IS-79), the sheet step (**it needs no file**: it generates a Japanese
#            sheet from the worktree's live catalogs into the run's scratch and checks it; `--sheet FILE` ADDS a check of that file, reported as "the
#            supplied sheet does not match the catalogs" and never as a failing step of the commit), **`package-keys`** (one second; the same file CI runs, `tools/package-keys/check.sh`: no listed file of a published package is named like a private key or holds one), and what the change touches (the diff of
#            `--base`, default `REV^`, to `REV`): `doc` when documents, public items or a `Cargo.toml` changed; the 1.89.0 check and the publish
#            dry run when a `Cargo.toml`, `Cargo.lock` or `rust-version` changed; ENF-2 and pin-check when `.github/`, the `Dockerfile`,
#            `tools/` or the manifests changed. One shared `CARGO_TARGET_DIR` keyed by compiler and `Cargo.lock`, `CARGO_INCREMENTAL=0` (what CI
#            sets); **the shared target is for this script's own fresh worktrees only** (see below). **A review's green is not a release's evidence.**
#   release  a release candidate and the tag commit: **a clean worktree and an empty target, always** (a `CARGO_TARGET_DIR` in the
#            environment is refused), fmt, floor, pin, clippy, the test build, the workspace tests with prikk three times and once without it,
#            deny, audit (fresh database), ENF-2, doc, the 1.89.0 check, the publish dry run (its own target), **`package-keys`** (no file of any of the twelve packages is named like a
#            private key or holds one: `cargo package --list` of each), the check of **the sheet the owner
#            reads**, which `--sheet` must name (a release is not tagged on a sheet nobody named: without it the script says so and starts
#            nothing), and CI read as in the review tier; everything it made is removed at the end, the target included.
#
# **The shared target of the review tier** (`.git-exclude/tmp/gate-target-<compiler>-<lock>/`) is a cache that saves the third-party dependencies and
# the disk, **not** the workspace's own compile: cargo takes a workspace artifact as current by file times, so a worktree this run has just made
# (its files are newer than anything cached) rebuilds its own crates, while an OLDER checkout pointed at the same target is given the cached binary of
# another commit and another path. The script therefore uses the shared target only for a worktree it made in this run (every file newer than the run's
# start), says so in its header, and **refuses it for anything else** (a target of its own in the scratch). `GATES_EXISTING_CHECKOUT=DIR` runs the
# steps in an existing checkout instead of a fresh worktree (the script's own tests use it); the shared target is then never used.
#
# **The cleanup runs on every way out** (the end, a failing step, `INT`, `TERM`): `git worktree remove --force` and `git worktree prune`
# for the worktree this run made, and `rm -rf` of its scratch directory, each **by the one explicit path this run created**, never a glob
# and never a path it did not make. (Only the stale keys of the review tier's shared target are removed beyond that, by their exact names,
# and only those that carry this script's marker file.) The tools installed once per machine stay, in `.git-exclude/tmp/gate-tools/`.
#
# **A run is immune to edits of the scripts meanwhile.** A POSIX shell reads a script a piece at a time as it runs, so a script that runs for twenty
# minutes and is rewritten on disk (the working copy is shared) resumes in the middle of the new text. At its very start the script therefore copies
# itself and `tools/run-capped.sh` into a private directory (`mktemp -d`, mode 0700) and **re-executes from the copy** (`--snapshot-of ORIGINAL` marks the
# copy, so that it does not copy again), prints `running from a snapshot of tools/gates.sh (<sha256>)`, and removes that one directory when it ends, on
# every way out. A copy that cannot be made is a stop with a sentence, never a continuation from the original. Only the *runner* is snapshotted: the
# steps run the commit's own files in the worktree this run made.
#
# `GATES_SELF_TEST_STEPS=FILE` replaces the tier's step list with the lines `name<TAB>command` of FILE (and skips the compiler check and the tools):
# it is how this script's own tests (`tools/tests/gates.sh`) show the cleanup without building anything. `GATES_SELF_TEST_TOOLS=1` brings the tools back
# in that mode, with `GATES_TOOLS_ROOT` for where the pins are installed and `GATES_ADVISORY_DB_URL` for the database: the tests of the tool checks use
# stand-in tools, a stand-in `cargo install` and a local repository, so that nothing is installed and nothing goes over the network.
set -u

here=$(cd "$(dirname "$0")" && pwd)
usage() { awk 'NR > 1 && /^#/ { sub(/^# ?/, ""); print; next } NR > 1 { exit }' "$0"; }

case "${1:-}" in
  -h | --help) usage; exit 0 ;;
esac

# Run from a snapshot, before anything else is read: see the header. The first start makes the copy and re-executes from it; the copy (and the
# process under the cap, which is the same copy again) knows it is one by `--snapshot-of`.
if [ "${1:-}" != --snapshot-of ]; then
  orig="$here/$(basename "$0")"
  nosnap() { echo "gates: cannot make a snapshot of $orig ($1): stopping rather than run from a file that others may edit meanwhile" >&2; exit 2; }
  snap=$(mktemp -d "${TMPDIR:-/tmp}/gates-snapshot.XXXXXX" 2> /dev/null) || nosnap "no private directory in ${TMPDIR:-/tmp}"
  chmod 700 "$snap" || { rm -rf "$snap"; nosnap "chmod"; }
  for f in gates.sh run-capped.sh; do
    cp "$here/$f" "$snap/$f" 2> /dev/null || { rm -rf "$snap"; nosnap "cannot copy $f"; }
  done
  cp "$here/package-keys/check.sh" "$snap/package-keys.sh" 2> /dev/null || { rm -rf "$snap"; nosnap "cannot copy package-keys/check.sh"; }
  cmp -s "$orig" "$snap/gates.sh" || { rm -rf "$snap"; nosnap "the file changed while it was copied"; }
  chmod 700 "$snap/gates.sh" "$snap/run-capped.sh" "$snap/package-keys.sh" || { rm -rf "$snap"; nosnap "chmod"; }
  exec sh "$snap/gates.sh" --snapshot-of "$orig" "$@"
fi
snapshot_of=${2:?--snapshot-of needs the original file}
shift 2
SNAPDIR=$here
case "$SNAPDIR" in */gates-snapshot.*) trap 'rm -rf "$SNAPDIR"' EXIT ;; *) echo "gates: not running from a snapshot directory: $SNAPDIR" >&2; exit 2 ;; esac

# Run inside the cap, once. (A plan runs nothing: it is not a heavy job, so it does not wait for the machine-wide lock.)
case " $* " in *" --plan "*) GATES_CAPPED=1; export GATES_CAPPED ;; esac
if [ -z "${GATES_CAPPED:-}" ]; then
  exec "$here/run-capped.sh" -- env GATES_CAPPED=1 sh "$here/gates.sh" --snapshot-of "$snapshot_of" "$@"
fi

tier="" commit=HEAD base="" runs="" sheet="" no_ci=0 fail_fast=0 plan_only=0
while [ "$#" -gt 0 ]; do
  case "$1" in
    --tier) tier="${2:?--tier needs commit, review, docs or release}"; shift 2 ;;
    --commit) commit="${2:?--commit needs a revision}"; shift 2 ;;
    --base) base="${2:?--base needs a revision}"; shift 2 ;;
    --runs) runs="${2:?--runs needs a number}"; shift 2 ;;
    --sheet) sheet="${2:?--sheet needs a file}"; shift 2 ;;
    --no-ci) no_ci=1; shift ;;
    --fail-fast) fail_fast=1; shift ;;
    --plan) plan_only=1; shift ;;
    *) echo "gates: unknown argument $1" >&2; usage >&2; exit 2 ;;
  esac
done
# A relative --sheet is relative to where the script was run, and the steps run in another directory (the gate's worktree): make it absolute now.
case "$sheet" in "" | /*) ;; *) sheet="$PWD/$sheet" ;; esac
case "$tier" in commit | review | docs | release) ;; *) echo "gates: --tier commit, review, docs or release is required" >&2; exit 2 ;; esac
# The docs tier is the review tier's environment (a fresh worktree, the shared target, the tools, CI read for the commit) with its own plan.
tier_name=$tier docs_tier=0
if [ "$tier" = docs ]; then docs_tier=1 tier=review; fi
if [ "$docs_tier" = 1 ] && [ -z "$base" ]; then
  echo "gates: the docs tier needs --base REV: the last commit whose release tier is green and verified (the evidence the documents are added to). Nothing was started." >&2
  exit 2
fi
if [ "$tier" = release ] && [ -z "$sheet" ]; then
  echo "gates: the release tier needs --sheet FILE: the Japanese reading sheet the owner reads (a release is not tagged on a sheet nobody named). Nothing was started." >&2
  exit 2
fi

say() { echo "gates: $*"; }
die() { echo "gates: $*" >&2; exit 2; }
# ---- the tools the evidence is made with (IS-79). The version of a tool is the last word of the first line of its `--version` ("cargo-deny 0.20.2",
# "cargo-audit-audit 0.23.0", "prikk 0.60.0"); it is compared WHOLE with the pin: `0.20.20` is not `0.20.2`, and a text that merely contains the pin is not it.
tool_version() { "$1" --version 2> /dev/null | sed -n '1s/.*[[:space:]]//p'; }
version_is() { [ -n "$1" ] && [ "$1" = "$2" ]; }
is_triple() { printf '%s' "$1" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$'; }
# version_lt A B: A is below B (both N.N.N)
version_lt() { awk -v a="$1" -v b="$2" 'BEGIN { split(a, x, "."); split(b, y, "."); for (i = 1; i <= 3; i++) { if (x[i] + 0 < y[i] + 0) exit 0; if (x[i] + 0 > y[i] + 0) exit 1 } exit 1 }'; }
# ---------------------------------------------------------------------------------------------------- the tools, read from the gated commit
# What the commit being gated says (not the working tree): the pins of the gate tools (`ci.yml`), the floor of prikk (`MIN_PRIKK_VERSION`, as
# planeter-floor-check reads it) and the prikk CI runs (`PRIKK_VERSION` of `ci.yml`).
tool_pins() { git show "$sha:.github/workflows/ci.yml" 2> /dev/null | sed -n 's/.*cargo install \(cargo-[a-z]*\) --version \([0-9.]*\) .*/\1=\2/p' | sort -u; }
read_floor() { git show "$sha:crates/planeter-prikk/src/cli.rs" 2> /dev/null | sed -n 's/^pub const MIN_PRIKK_VERSION[^=]*= *(\([0-9]*\), *\([0-9]*\), *\([0-9]*\)).*/\1.\2.\3/p' | head -1; }
read_ci_prikk() { git show "$sha:.github/workflows/ci.yml" 2> /dev/null | sed -n 's/^ *PRIKK_VERSION: *"\([0-9][0-9.]*\)".*/\1/p' | head -1; }
TOOLS_SEEN=""
note_tool() { TOOLS_SEEN="${TOOLS_SEEN:+$TOOLS_SEEN, }$1"; }
# The prikk first on PATH, which the tests that need it run with. strict (review, release): below the floor, or none, or unreadable is refused; above the
# floor is allowed and said. look (commit): says what it sees and refuses nothing.
check_prikk() {
  mode=$1
  floor=$(read_floor)
  ci_v=$(read_ci_prikk)
  pp=$(command -v prikk 2> /dev/null) || pp=""
  if [ -z "$pp" ]; then
    [ "$mode" = strict ] && die "refused: there is no prikk on PATH, and this tier runs the real tests with prikk ${floor:-(floor unreadable)} or later first on PATH; put it there and run the tier again. Nothing was started."
    say "tool: prikk: none on PATH (the tests that need it skip)"
    note_tool "prikk none"
    return 0
  fi
  pv=$(tool_version "$pp")
  if ! is_triple "$pv"; then
    [ "$mode" = strict ] && die "refused: the prikk first on PATH ($pp) says '${pv:-nothing}' for --version, which is not a version N.N.N; put a real prikk first on PATH and run the tier again. Nothing was started."
    say "tool: prikk '${pv:-nothing}' ($pp): not a version N.N.N"
    note_tool "prikk unreadable"
    return 0
  fi
  note_tool "prikk $pv"
  if ! is_triple "$floor"; then
    [ "$mode" = strict ] && die "refused: could not read MIN_PRIKK_VERSION from crates/planeter-prikk/src/cli.rs of $short, so the prikk $pv ($pp) cannot be compared with the floor. Nothing was started."
    say "tool: prikk $pv ($pp); the floor of this commit could not be read"
    return 0
  fi
  if version_lt "$pv" "$floor"; then
    [ "$mode" = strict ] && die "refused: the prikk first on PATH is $pv ($pp), below the floor $floor of $short; put a prikk of $floor or later first on PATH and run the tier again. Nothing was started."
    say "tool: prikk $pv ($pp) is BELOW the floor $floor of this commit (the review and release tiers refuse it; the tests that need prikk will refuse it too)"
    return 0
  fi
  if [ "$pv" = "$floor" ]; then
    say "tool: prikk $pv ($pp), the floor${ci_v:+; CI runs $ci_v}"
  elif is_triple "$ci_v" && [ "$pv" = "$ci_v" ]; then
    say "tool: prikk $pv ($pp) is above the floor $floor and is the prikk CI runs"
  elif is_triple "$ci_v" && version_lt "$ci_v" "$pv"; then
    say "tool: prikk $pv ($pp) is above the floor $floor and above CI's $ci_v: the run is evidence for this version only"
  else
    say "tool: prikk $pv ($pp) is above the floor $floor and below CI's ${ci_v:-(unreadable)}: the run is evidence for this version only"
  fi
}
# The commit tier looks and refuses nothing: it does not run the supply-chain tools and stays light.
look_at_tools() {
  check_prikk look
  for spec in $(tool_pins); do
    t=${spec%%=*} v=${spec#*=}
    # (where the review and release tiers find them: the directory they install the pins into comes first)
    tp=$(PATH="${GATES_TOOLS_ROOT:-$repo/.git-exclude/tmp/gate-tools}/bin:$PATH" command -v "$t" 2> /dev/null) || tp=""
    if [ -z "$tp" ]; then
      say "tool: $t: not installed here (the commit tier does not run it; the pin is $v)"
      continue
    fi
    tv=$(tool_version "$tp")
    if version_is "$tv" "$v"; then say "tool: $t $tv ($tp), the pin"; else say "tool: $t ${tv:-unreadable} ($tp), not the pin $v (the commit tier does not run it; the review and release tiers refuse it)"; fi
    note_tool "$t ${tv:-unreadable}"
  done
}

say "running from a snapshot of tools/gates.sh ($(sha256sum "$0" | cut -d' ' -f1))"

repo=$(git rev-parse --show-toplevel 2> /dev/null) || die "run it inside the repository"
cd "$repo" || exit 2
sha=$(git rev-parse --verify "$commit^{commit}" 2> /dev/null) || die "no such revision: $commit"
short=$(echo "$sha" | cut -c1-8)
selftest="${GATES_SELF_TEST_STEPS:-}"
if [ "$docs_tier" = 1 ]; then
  git rev-parse --verify "$base^{commit}" > /dev/null 2>&1 || die "the docs tier: no such revision for --base: $base"
  git merge-base --is-ancestor "$base" "$sha" 2> /dev/null || die "the docs tier refuses: the evidence commit $base is not an ancestor of $short. Nothing was started."
  # Only documents may differ from the evidence: docs/, rfcs/, and the root CHANGELOG.md, README.md and ROADMAP.md.
  outside=$(git diff --name-only "$base" "$sha" 2> /dev/null | grep -Ev '^(docs/|rfcs/|CHANGELOG\.md$|README\.md$|ROADMAP\.md$)')
  if [ -n "$outside" ]; then
    echo "gates: the docs tier refuses: between $(echo "$base" | cut -c1-8) and $short these files are not documents (only docs/, rfcs/, CHANGELOG.md, README.md and ROADMAP.md may differ):" >&2
    printf '%s\n' "$outside" | head -10 | sed 's/^/gates:   /' >&2
    echo "gates: run the release tier (or the review tier) for this diff. Nothing was started." >&2
    exit 2
  fi
fi

# ---------------------------------------------------------------------------------------------------- the compiler, as the release has it
msrv=$(git show "$sha:Cargo.toml" 2> /dev/null | sed -n 's/^rust-version *= *"\([0-9.]*\)".*/\1/p' | head -1)
pinned=""
if [ -z "$selftest" ]; then
  # The pin planeter-pin-check reads: the `rustup toolchain install X.Y.Z` of `ci.yml` that is not the declared minimum's.
  pinned=$(git show "$sha:.github/workflows/ci.yml" 2> /dev/null | sed -n 's/.*rustup toolchain install \([0-9][0-9.]*\).*/\1/p' | while read -r v; do
    if [ "$v" != "$msrv" ]; then echo "$v"; break; fi
  done)
  [ -n "$pinned" ] || die "could not read the compiler pin from .github/workflows/ci.yml"
  if ! rustup toolchain list 2> /dev/null | grep -q "^$pinned-"; then
    die "the release's compiler $pinned is not installed. Install it with: rustup toolchain install $pinned --profile minimal --component rustfmt --component clippy   (the gates never fall back to stable)"
  fi
  RUSTUP_TOOLCHAIN=$pinned
  export RUSTUP_TOOLCHAIN
fi

# ---------------------------------------------------------------------------------------------------- what this run makes, and its cleanup
WT="" SCR="" CHILD="" CLEANED=0 PLAN="" GROUP=0
command -v setsid > /dev/null 2>&1 && GROUP=1
cleanup() {
  [ "$CLEANED" = 1 ] && return
  CLEANED=1
  if [ -n "$CHILD" ]; then
    # The step runs in a session of its own (`setsid`, when there is one): the whole group, whatever it has started, is ended; without it, the
    # step's children and the step.
    if [ "$GROUP" = 1 ]; then
      # (the external `kill`: the builtins of the shells differ in how they take a group and `--`)
      env kill -TERM -- "-$CHILD" 2> /dev/null || kill -TERM "$CHILD" 2> /dev/null
      pkill -TERM -P "$CHILD" 2> /dev/null
    else
      pkill -TERM -P "$CHILD" 2> /dev/null
      kill -TERM "$CHILD" 2> /dev/null
    fi
  fi
  cd "$repo" || return
  if [ -n "$WT" ] && [ -e "$WT" ]; then
    git worktree remove --force "$WT" 2> /dev/null
  fi
  [ -n "$WT" ] && git worktree prune 2> /dev/null
  [ -n "$SCR" ] && [ -e "$SCR" ] && rm -rf "$SCR"
  [ -n "$PLAN" ] && rm -f "$PLAN"
  # The snapshot of this runner, by its one path (it is the directory this script runs from; the check keeps a wrong path from being removed).
  case "$SNAPDIR" in */gates-snapshot.*) rm -rf "$SNAPDIR" ;; esac
  say "cleanup done: worktree ${WT:-(none)} and scratch ${SCR:-(none)} removed"
}
trap cleanup EXIT
trap 'cleanup; exit 130' INT
trap 'cleanup; exit 143' TERM

# ---------------------------------------------------------------------------------------------------- the plan of each tier
runs_with=${runs:-1}
[ "$tier" = release ] && runs_with=${runs:-3}
changed=""
if [ "$tier" = review ]; then
  changed=$(git diff --name-only "${base:-$sha^}" "$sha" 2> /dev/null)
fi
touches() { printf '%s\n' "$changed" | grep -Eq "$1"; }
public_items_changed() { git diff -U0 "${base:-$sha^}" "$sha" -- '*.rs' 2> /dev/null | grep -Eq '^[+-][[:space:]]*(pub[[:space:](]|//[/!])'; }

# ---- IS-155 (A3.1): the readers. A test that reads a path OUTSIDE ITS OWN CRATE belongs to the tier of every crate it reads. The set is DERIVED from the
# test sources each time (never listed by hand); one line per fact, `READER<TAB>KIND<TAB>READS`, where READER is the package of the test:
#   crate  a path literal that names another crate: "../<crate>/..", "../../<crate>/.." (include_str!, #[path]), "crates/<crate>/.."   -> READS is that package
#   src    CARGO_MANIFEST_DIR joined with ".." and bound to a name that a read_dir( walks (the scans of every crate's sources), or a literal "crates" beside
#          a read_dir(  -> every crates/*/src
#   root   CARGO_MANIFEST_DIR with join("../.."), a "/../../" literal or parent().and_then(Path::parent): the repository root (docs/, rfcs/, root files)
# A `..` that is not rooted at CARGO_MANIFEST_DIR (a scratch directory's `d.join("..")`) is none of them.
pkg_name() { sed -n 's/^name *= *"\(.*\)"/\1/p' "$1/Cargo.toml" 2> /dev/null | head -1; }
derive_readers() {
  for f in $(find crates/*/tests tools/*/tests -type f -name '*.rs' 2> /dev/null | sort); do
    dir=${f%%/tests/*}
    me=$(pkg_name "$dir")
    [ -n "$me" ] || continue
    grep -o '"[^"]*"' "$f" | tr -d '"' | grep -E '^(\.\./|crates/)' | sed -e 's#^\(\.\./\)*##' -e 's#^crates/##' -e 's#/.*##' | sort -u |
      while read -r c; do
        case "$c" in "" | . | .. | *[!A-Za-z0-9_-]*) continue ;; esac
        if [ -f "crates/$c/Cargo.toml" ] && [ "crates/$c" != "$dir" ]; then printf '%s\tcrate\t%s\n' "$me" "$(pkg_name "crates/$c")"; fi
      done
    stmts=$(tr '\n' ' ' < "$f" | tr ';' '\n')
    printf '%s\n' "$stmts" | grep 'CARGO_MANIFEST_DIR' | grep 'join("\.\.")' | sed -n 's/.*let \(mut \)\{0,1\}\([A-Za-z_][A-Za-z0-9_]*\) *=.*/\2/p' |
      while read -r name; do
        if grep -Eq "read_dir\(&?$name([^A-Za-z0-9_]|\$)" "$f"; then printf '%s\tsrc\tevery crate\n' "$me"; fi
      done
    if grep -q '"crates"' "$f" && grep -q 'read_dir(' "$f"; then printf '%s\tsrc\tevery crate\n' "$me"; fi
    if printf '%s\n' "$stmts" | grep 'CARGO_MANIFEST_DIR' | grep -Eq 'join\("\.\./\.\."\)|/\.\./\.\./|parent\(\)[^;]*(Path::parent|\.parent\(\))'; then
      printf '%s\troot\tthe repository root\n' "$me"
    fi
  done | sort -u
}
# What the rewrite look (tools/rewrite-look, A3.0) is about: the sources it drives (named in the look's own README) and, derived, any crates/*/src file
# that names what it drives (the marker, its fault points, the act).
rewrite_look_files() {
  { printf '%s\n' crates/planeter-store-sqlite/src/migrate.rs crates/planeter-store-sqlite/src/baseline.rs crates/planeter-store-sqlite/src/sqlite.rs \
      crates/planeter-store-sqlite/src/upgrade.rs crates/planeter-store-sqlite/src/handle_keys.rs crates/planeter/src/operator_database.rs
    grep -rlE 'pending_rewrite|rewrite_begin|rewrite_vacuum_error|bring_up_exclusive' crates/*/src 2> /dev/null
  } | sort -u
}

PLAN=$(mktemp "${TMPDIR:-/tmp}/gates-plan.XXXXXX") || exit 2
plan() { printf '%s\t%s\n' "$1" "$2" >> "$PLAN"; }
tests_with="cargo test --workspace --locked --no-fail-fast"
tests_without='PATH="$GATES_NOPRIKK_PATH" cargo test --workspace --locked --no-fail-fast'
case "$tier" in
  commit)
    plan fmt "cargo fmt --all --check"
    plan floor-check "cargo run -q --locked -p planeter-floor-check"
    plan pin-check "cargo run -q --locked -p planeter-pin-check"
    plan clippy "cargo clippy --workspace --all-targets --locked -- -D warnings"
    # The crates the diff touches.
    base_c=$(git merge-base HEAD origin/main 2> /dev/null || echo HEAD)
    files=$({ git diff --name-only "$base_c"; git ls-files --others --exclude-standard; } 2> /dev/null | sort -u)
    whole=0 pkgs="" reads_catalogs=0
    for f in $files; do
      # IS-80: the sheet tool's test reads every catalog key, and it is in no crate that a catalog change touches: a catalog or a locale
      # file in the diff adds it (it failed CI once on an intermediate commit that the tier had passed).
      case "$f" in crates/*/src/catalog/*.rs | crates/*/locales/*) reads_catalogs=1 ;; esac
      case "$f" in
        # IS-82: the sheet tool's own directory (its data, its source, its tests) is the package `planeter-i18n-sheet` and nothing wider: a
        # message's context line (`data/contexts.tsv`) is touched by every package that adds a message, and only that package's tests read it.
        tools/i18n-sheet/*) case " $pkgs " in *" -p planeter-i18n-sheet "*) ;; *) pkgs="$pkgs -p planeter-i18n-sheet" ;; esac ;;
        Cargo.toml | Cargo.lock | tools/* | .github/* | Dockerfile | rust-toolchain*) whole=1 ;;
        crates/*/*)
          c=${f#crates/}; c=${c%%/*}
          n=$(sed -n 's/^name *= *"\(.*\)"/\1/p' "crates/$c/Cargo.toml" 2> /dev/null | head -1)
          [ -n "$n" ] && case " $pkgs " in *" -p $n "*) ;; *) pkgs="$pkgs -p $n" ;; esac
          ;;
      esac
    done
    [ "$reads_catalogs" = 1 ] && case " $pkgs " in *" -p planeter-i18n-sheet "*) ;; *) pkgs="$pkgs -p planeter-i18n-sheet" ;; esac
    # IS-155: the readers. Derived from the test sources (see derive_readers); an empty set means the derivation is broken, and is a failure.
    READERS=$(derive_readers)
    [ -n "$READERS" ] || die "the derived set of test readers is empty: the derivation is broken (it finds nothing that reads outside its own crate); nothing was run"
    readers_say="readers (a test that reads outside its own crate runs with what it reads), derived from crates/*/tests and tools/*/tests:"
    direct="$pkgs"
    src_changed=0 root_changed=0 looks=0
    lookfiles=$(rewrite_look_files)
    for f in $files; do
      case "$f" in crates/*/src/*) src_changed=1 ;; esac
      case "$f" in docs/* | rfcs/*) root_changed=1 ;; */*) ;; *) root_changed=1 ;; esac
      case "$f" in tools/rewrite-look/*) looks=1 ;; esac
      case "
$lookfiles
" in *"
$f
"*) looks=1 ;; esac
    done
    for who in $(printf '%s\n' "$READERS" | cut -f1 | sort -u); do
      reads=$(printf '%s\n' "$READERS" | awk -F'\t' -v w="$who" '$1 == w { printf "%s%s", sep, ($2 == "crate" ? $3 : ($2 == "src" ? "every crate'"'"'s src" : "the repository root")); sep = ", " }')
      why=""
      for line in $(printf '%s\n' "$READERS" | awk -F'\t' -v w="$who" '$1 == w { print $2 "|" $3 }' | tr ' ' '_'); do
        kind=${line%%|*}; what=${line#*|}
        case "$kind" in
          crate) case " $direct " in *" -p $what "*) why="$why $what changed;" ;; esac ;;
          src) [ "$src_changed" = 1 ] && why="$why a crate's src changed;" ;;
          root) [ "$root_changed" = 1 ] && why="$why a document or a root file changed;" ;;
        esac
      done
      added=""
      if [ -n "$why" ] && [ "$whole" != 1 ]; then
        case " $pkgs " in *" -p $who "*) ;; *) pkgs="$pkgs -p $who"; added="   <- ADDED:$why" ;; esac
      fi
      readers_say="$readers_say
    $who reads: $reads$added"
    done
    if [ "$whole" = 1 ]; then
      plan test "cargo test --workspace --locked --no-fail-fast"
    elif [ -n "$pkgs" ]; then
      plan test "cargo test --locked --no-fail-fast$pkgs"
    else
      plan test "echo 'no crate changed: no tests run (the diff touches none)'"
    fi
    # A3.0: the rewrite look (CI runs it; the diffs that can break it run it here too: skipped, with its reason printed, where `unshare` or user
    # namespaces are not available)
    if [ "$looks" = 1 ]; then plan rewrite-look 'sh tools/rewrite-look/gate.sh'; fi
    ;;
  review)
    if [ "$docs_tier" = 1 ]; then
      # The docs tier (RFC 010 Amendment 2, principle 7): for a diff of documents only, on the evidence of a release tier. It is NOT a release tier.
      plan fmt "cargo fmt --all --check"
      plan floor-check "cargo run -q --locked -p planeter-floor-check"
      plan pin-check "cargo run -q --locked -p planeter-pin-check"
      plan deny "cargo deny check"
      plan audit "cargo audit --db \"\$GATES_ADVDB\" --no-fetch"
      plan doc "RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps --locked"
      plan package-keys 'sh "$GATES_PACKAGE_KEYS"'
      plan sheet-check "cargo run -q --locked -p planeter-i18n-sheet -- --lang ja --out \"\$GATES_SHEET_OUT\" && cargo run -q --locked -p planeter-i18n-sheet -- --lang ja --check \"\$GATES_SHEET_OUT\""
      plan tests-that-read-documents 'sh "$GATES_TESTSET" docs'
    else
    # The tests this tier runs are what CI cannot: the real sandbox on this machine's own system. They are the test binaries of planeter-prikk that ask
    # the sandbox gate (derived from the sources; see the step's own output). CI runs the whole workspace, sandboxed tests included (RFC 010 Amendment 3, C);
    # the release tier runs everything.
    i=1
    while [ "$i" -le "$runs_with" ]; do plan "tests-ci-cannot-$i" 'sh "$GATES_TESTSET" bwrap'; i=$((i + 1)); done
    plan deny "cargo deny check"
    plan audit "cargo audit --db \"\$GATES_ADVDB\" --no-fetch"
    # No private key in any package that would be published (a second; the release tier of 0.12.0 found one that nothing before it had looked for).
    plan package-keys 'sh "$GATES_PACKAGE_KEYS"'
    # The sheet step needs no file: a sheet is generated from this worktree's live catalogs and checked (the catalogs are complete and the generator
    # accepts them). A supplied sheet is an extra check of that file, and its failure says whose it is.
    plan sheet-check "cargo run -q --locked -p planeter-i18n-sheet -- --lang ja --out \"\$GATES_SHEET_OUT\" && cargo run -q --locked -p planeter-i18n-sheet -- --lang ja --check \"\$GATES_SHEET_OUT\""
    [ -n "$sheet" ] && plan supplied-sheet "cargo run -q --locked -p planeter-i18n-sheet -- --lang ja --check \"$sheet\""
    if touches '(^docs/|\.md$|(^|/)Cargo\.toml$)' || public_items_changed; then plan doc "RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps --locked"; fi
    if touches '(^|/)Cargo\.(toml|lock)$'; then
      plan msrv-check "cargo +$msrv check --workspace --locked"
      plan publish-dry-run "CARGO_TARGET_DIR=\"\$GATES_DRYRUN_TARGET\" cargo publish --workspace --exclude planeter-runner --dry-run --locked"
    fi
    if touches '(^\.github/|^Dockerfile$|^tools/|(^|/)Cargo\.(toml|lock)$)'; then
      plan enf2 "tools/enf2-symbol-check/check.sh"
      plan pin-check "cargo run -q --locked -p planeter-pin-check"
    fi
    fi
    ;;
  release)
    plan fmt "cargo fmt --all --check"
    plan floor-check "cargo run -q --locked -p planeter-floor-check"
    plan pin-check "cargo run -q --locked -p planeter-pin-check"
    plan clippy "cargo clippy --workspace --all-targets --locked -- -D warnings"
    plan test-build "cargo test --workspace --locked --no-run"
    i=1
    while [ "$i" -le "$runs_with" ]; do plan "tests-with-prikk-$i" "$tests_with"; i=$((i + 1)); done
    plan tests-without-prikk "$tests_without"
    plan deny "cargo deny check"
    plan audit "cargo audit --db \"\$GATES_ADVDB\" --no-fetch"
    plan enf2 "tools/enf2-symbol-check/check.sh"
    plan doc "RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps --locked"
    plan msrv-check "cargo +$msrv check --workspace --locked"
    plan publish-dry-run "CARGO_TARGET_DIR=\"\$GATES_DRYRUN_TARGET\" cargo publish --workspace --exclude planeter-runner --dry-run --locked"
    # No private key in any package that would be published (a crate is never taken back from crates.io).
    plan package-keys 'sh "$GATES_PACKAGE_KEYS"'
    plan sheet-check "cargo run -q --locked -p planeter-i18n-sheet -- --lang ja --check \"$sheet\""
    ;;
esac
if [ -n "$selftest" ]; then : > "$PLAN"; cat "$selftest" > "$PLAN"; fi

print_header() {
  say "tier: $tier_name   commit: $short   compiler: ${pinned:-"(self test: none)"} ($(rustc --version 2> /dev/null))"
  [ -n "$pinned" ] && say "the release's compiler, from .github/workflows/ci.yml; RUSTUP_TOOLCHAIN=$pinned"
  case "$tier" in
    commit)
      say "runs where you are; incremental builds on; no worktree is made and none is cleaned up"
      say "$readers_say"
      ;;
    review)
      if [ "$docs_tier" = 1 ]; then
        say "the DOCS tier is NOT a release tier: the diff from the evidence commit $(echo "$base" | cut -c1-8) names only documents; it reads CI for the commit and checks what a document change can break, on a shared target"
      else
        say "a review's green is NOT a release's evidence: it reads CI for the commit and runs what CI cannot (planeter-prikk's sandbox tests, on this machine's own system), on a shared target (CARGO_INCREMENTAL=0)"
      fi
      ;;
    release) say "a clean worktree and an empty target; everything it makes is removed at the end" ;;
  esac
  say "steps:"
  awk -F'\t' '{printf "  %d. %-20s %s\n", NR, $1, $2}' "$PLAN"
}
print_header
if [ "$plan_only" = 1 ]; then rm -f "$PLAN"; exit 0; fi
if [ "$tier" = commit ]; then look_at_tools; fi

work="$repo"
FRESH=0
if [ "$tier" != commit ]; then
  arch="$repo/.git-exclude/tmp/arch"
  mkdir -p "$arch" || die "cannot make $arch"
  SCR="$arch/gates-scratch-$short-$$"
  mkdir -p "$SCR" || die "cannot make $SCR"
  : > "$SCR/.run-start"
  if [ -n "${GATES_EXISTING_CHECKOUT:-}" ] && [ "$tier" = review ]; then
    # An existing checkout (the script's own tests, or a deliberate run): never a worktree of this run's, never the shared target.
    work="$GATES_EXISTING_CHECKOUT"
    [ -d "$work" ] || die "GATES_EXISTING_CHECKOUT is not a directory: $work"
    say "existing checkout: $work   scratch: $SCR"
  else
    WT="$arch/gates-$short-$$"
    sleep 0.05
    git worktree add -q --detach "$WT" "$sha" || die "cannot make a worktree of $short"
    work="$WT"
    # Fresh: made by this run a moment ago, and every file of it newer than the run's start (nothing older that a cached artifact could outlast).
    if [ -z "$(find "$WT" -path "$WT/.git" -prune -o -type f ! -newer "$SCR/.run-start" -print -quit 2> /dev/null)" ]; then FRESH=1; fi
    say "worktree: $WT   scratch: $SCR"
  fi
fi

# ---------------------------------------------------------------------------------------------------- the environment of the steps
GATES_DRYRUN_TARGET="$SCR/dry-run-target"
GATES_ADVDB="$SCR/advisory-db"
GATES_SHEET_OUT="$SCR/sheet.md"
GATES_PACKAGE_KEYS="$SCR/package-keys.sh"
GATES_TESTSET="$SCR/testset.sh"
export GATES_DRYRUN_TARGET GATES_ADVDB GATES_SHEET_OUT GATES_PACKAGE_KEYS GATES_TESTSET
if [ "$tier" = release ] || [ "$tier" = review ]; then
  # The `package-keys` step (the release tier, the review tier and the docs tier; CI runs the same file): `tools/package-keys/check.sh`, which the snapshot
  # of this runner carries with it, so that a file of the tree being tested cannot change it while it runs. It runs in the worktree.
  cp "$SNAPDIR/package-keys.sh" "$GATES_PACKAGE_KEYS" || die "cannot copy the package-keys script from the snapshot"
fi
if [ "$tier" = review ]; then
  # The test set of the review tier and of the docs tier, DERIVED from the sources of the worktree (no list is kept by hand).
  #   bwrap: the test binaries of planeter-prikk that ask `sandbox_gate::sandbox_works()`. CI runs every sandboxed test on Ubuntu (RFC 010 Amendment 3,
  #          C); these run the real `bwrap` through the one layout function on the reviewer's own system, with its own `/lib`, `/lib64` and `/bin`.
  #   docs:  the test binaries whose sources read a file under docs/ or rfcs/, or the CHANGELOG, README or ROADMAP, from the crate's directory (CARGO_MANIFEST_DIR
  #          and a way up).
  # It prints the set and its size before it runs anything, runs `cargo test` for each crate with only those targets, and fails if any does. An empty
  # bwrap set is a failure: the derivation has found nothing, which means it is broken, not that nothing is needed.
  cat > "$GATES_TESTSET" <<'TESTSET'
mode=${1:?mode}
tmpd=$(mktemp -d "${TMPDIR:-/tmp}/testset.XXXXXX") || exit 2
trap 'rm -rf "$tmpd"' EXIT
find crates tools -type f -name '*.rs' \( -path '*/tests/*' -o -path '*/src/*' \) -not -path '*/target/*' 2> /dev/null | sort > "$tmpd/files"
total=$(grep -c '/tests/[^/]*\.rs$' "$tmpd/files")
selected() { # FILE
  case "$mode" in
    bwrap)
      grep -qF 'sandbox_gate::sandbox_works()' "$1" 2> /dev/null
      ;;
    docs)
      # A test that reads the project's own documents finds them from its crate's directory (`CARGO_MANIFEST_DIR` and a way up), then reads a file;
      # a test that writes a README.md into a throw-away repository it builds is not one.
      grep -qE 'CARGO_MANIFEST_DIR' "$1" 2> /dev/null || return 1
      grep -qE 'read_to_string|include_str!|fs::read|File::open' "$1" || return 1
      grep -qE '"\.\./\.\."|\.\./\.\./|"\.\."' "$1" || return 1
      grep -qE '(docs|rfcs)/|CHANGELOG\.md|README\.md|ROADMAP\.md' "$1"
      ;;
    *) echo "testset: unknown mode $mode"; exit 2 ;;
  esac
}
n=0
while read -r f; do
  selected "$f" || continue
  d=$(dirname "$f")
  while [ ! -f "$d/Cargo.toml" ]; do d=$(dirname "$d"); done
  pkg=$(sed -n '/^\[package\]/,/^\[/s/^name *= *"\(.*\)".*/\1/p' "$d/Cargo.toml" | head -1)
  [ "$mode" != bwrap ] || [ "$pkg" = planeter-prikk ] || continue
  rel=${f#"$d"/}
  case "$rel" in
    tests/*/*) echo "--tests" ;;
    tests/*.rs) b=${rel#tests/}; echo "--test ${b%.rs}" ;;
    src/main.rs | src/bin/*) echo "--bins" ;;
    src/*) if [ -f "$d/src/lib.rs" ]; then echo "--lib"; else echo "--bins"; fi ;;
    *) continue ;;
  esac >> "$tmpd/pkg-$pkg"
  echo "$pkg $rel" >> "$tmpd/chosen"
  n=$((n + 1))
done < "$tmpd/files"
if [ "$n" -eq 0 ]; then
  if [ "$mode" = bwrap ]; then echo "testset: bwrap: the derivation found no test binary of planeter-prikk that asks the sandbox gate: it is broken; nothing was run"; exit 1; fi
  echo "testset: $mode: no test reads those files; nothing to run"; exit 0
fi
echo "testset: $mode: $n source file(s) select test targets, in $(ls "$tmpd" | grep -c '^pkg-') crate(s), of $total integration-test binaries in the workspace:"
sort -u "$tmpd/chosen" | sed 's/^/testset:   /'
status=0
for pf in "$tmpd"/pkg-*; do
  pkg=${pf##*/pkg-}
  args=$(sort -u "$pf" | tr '\n' ' ')
  case "$args" in *--tests*) args="--tests --lib" ;; esac
  echo "testset: cargo test --locked --no-fail-fast -p $pkg $args"
  cargo test --locked --no-fail-fast -p "$pkg" $args || status=1
done
exit $status
TESTSET
fi
case "$tier" in
  release)
    [ -z "${CARGO_TARGET_DIR:-}" ] || die "the release tier builds in an empty target of its own and refuses a shared one: CARGO_TARGET_DIR is set (to $CARGO_TARGET_DIR); unset it"
    CARGO_INCREMENTAL=0
    export CARGO_INCREMENTAL
    ;;
  review)
    CARGO_INCREMENTAL=0
    export CARGO_INCREMENTAL
    if [ "$FRESH" = 1 ]; then
      lock=$(git show "$sha:Cargo.lock" 2> /dev/null | sha256sum | cut -c1-12)
      key="gate-target-$(rustc --version | cut -d' ' -f2)-$lock"
      CARGO_TARGET_DIR="$repo/.git-exclude/tmp/$key"
      for d in "$repo"/.git-exclude/tmp/gate-target-*; do
        [ -d "$d" ] && [ -e "$d/.planeter-gates-target" ] && [ "$d" != "$CARGO_TARGET_DIR" ] && { say "removing the stale shared target $d"; rm -rf "$d"; }
      done
      mkdir -p "$CARGO_TARGET_DIR" && cat > "$CARGO_TARGET_DIR/.planeter-gates-target" <<'MARK'
Made by tools/gates.sh for its own fresh worktrees. Do not point another checkout at it: a cached workspace artifact can be taken as current for older
files and be a different commit's. To use it by hand, make a fresh worktree. (It is a cache for the third-party dependencies and the disk, not for the
workspace's own compile.)
MARK
      export CARGO_TARGET_DIR
      say "shared target: $CARGO_TARGET_DIR   (the worktree is fresh: made by this run, every file newer than its start)"
    else
      CARGO_TARGET_DIR="$SCR/target"
      mkdir -p "$CARGO_TARGET_DIR"
      export CARGO_TARGET_DIR
      say "NOT using the shared target: the checkout is not a fresh worktree of this run, and a cached workspace artifact could be taken as current for older files and be a different commit's. A target of its own: $CARGO_TARGET_DIR"
    fi
    ;;
esac

# ---------------------------------------------------------------------------------------------------- CI, read for the exact commit
read_ci() {
  command -v gh > /dev/null 2>&1 || { say "gh is not available: CI cannot be read"; return 1; }
  rows=$(gh run list --commit "$sha" --json databaseId,status,conclusion,name -q '.[] | "\(.databaseId)\t\(.status)\t\(.conclusion)\t\(.name)"' 2> /dev/null) || { say "gh could not list the runs of $short"; return 1; }
  [ -n "$rows" ] || { say "CI has no run for $short"; return 1; }
  ok=0
  while IFS="$(printf '\t')" read -r id st concl wf; do
    say "CI run $id ($wf): $st $concl"
    [ "$st" = completed ] || ok=1
    jobs=$(gh run view "$id" --json jobs -q '.jobs[] | "\(.name)\t\(.status)\t\(.conclusion)"' 2> /dev/null) || ok=1
    while IFS="$(printf '\t')" read -r jn js jc; do
      [ -n "$jn" ] || continue
      say "  job $jn: $js $jc"
      case "$jc" in success | skipped) ;; *) ok=1 ;; esac
    done <<EOF
$jobs
EOF
  done <<EOF
$rows
EOF
  return $ok
}
if [ "$tier" != commit ]; then
  if [ "$no_ci" = 1 ]; then
    say "!!! --no-ci: CI was NOT read; this run proves nothing about what CI said for $short !!!"
  elif ! read_ci; then
    die "CI for $short is not complete and green. Wait for it, or run with --no-ci (and say so in the report)."
  fi
fi

# ---------------------------------------------------------------------------------------------------- tools and the fresh advisory database
tools_root="${GATES_TOOLS_ROOT:-$repo/.git-exclude/tmp/gate-tools}"
if [ "$tier" != commit ] && { [ -z "$selftest" ] || [ -n "${GATES_SELF_TEST_TOOLS:-}" ]; }; then
  PATH="$tools_root/bin:$PATH"
  export PATH
  pins=$(tool_pins)
  for need in cargo-deny cargo-audit; do
    case "$pins" in *"$need="*) ;; *) die "refused: .github/workflows/ci.yml of $short has no pin for $need (cargo install $need --version X.Y.Z), so the tool cannot be compared with it. Nothing was started." ;; esac
  done
  for spec in $pins; do
    t=${spec%%=*} v=${spec#*=}
    tp=$(command -v "$t" 2> /dev/null) || tp=""
    found=""
    [ -z "$tp" ] || found=$(tool_version "$tp")
    if ! version_is "$found" "$v"; then
      say "installing $t $v once into $tools_root (the pin of the workflows; found ${found:-none}${tp:+ at $tp})"
      mkdir -p "$tools_root"
      cargo install "$t" --version "$v" --locked --root "$tools_root" --target-dir "$SCR/tool-target" || die "cannot install $t $v"
      rm -rf "$SCR/tool-target"
      hash -r 2> /dev/null || true
      tp=$(command -v "$t" 2> /dev/null) || tp=""
      found=""
      [ -z "$tp" ] || found=$(tool_version "$tp")
      version_is "$found" "$v" || die "refused: $t is ${found:-not found}${tp:+ ($tp)} and the pin of the workflows is $v; the gate installed the pin into $tools_root/bin and the tool first on PATH is still not it: remove the wrong one, or install the pin by hand with cargo install $t --version $v --locked --root $tools_root, and run the tier again. Nothing was started."
    fi
    say "tool: $t $found ($tp), the pin"
    note_tool "$t $found"
  done
  check_prikk strict
  git clone -q --depth 1 "${GATES_ADVISORY_DB_URL:-https://github.com/RustSec/advisory-db.git}" "$GATES_ADVDB" || die "cannot fetch the advisory database"
  say "advisory database: $(git -C "$GATES_ADVDB" log -1 --format='%H %cs')"
fi
# `PATH` for the run without prikk: a directory with only what cargo needs.
if [ "$tier" = release ] && [ -z "$selftest" ]; then
  nop="$SCR/no-prikk-bin"
  mkdir -p "$nop"
  for t in cargo rustc rustup; do ln -s "$(command -v "$t")" "$nop/$t"; done
  GATES_NOPRIKK_PATH="$nop:/usr/bin:/bin"
  export GATES_NOPRIKK_PATH
  PATH="$tools_root/bin:$PATH"
fi

# ---------------------------------------------------------------------------------------------------- the steps
cg=/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup 2> /dev/null)
cpu_usec() { awk '/^usage_usec/{print $2}' "$cg/cpu.stat" 2> /dev/null; }
RESULTS="$SCR/results.tsv"
[ -n "$SCR" ] || RESULTS=$(mktemp "${TMPDIR:-/tmp}/gates-results.XXXXXX")
: > "$RESULTS"
first_rc=0 first_name="" sup_rc=0
while IFS="$(printf '\t')" read -r name cmd; do
  [ -n "$name" ] || continue
  say "=== step: $name"
  c0=$(cpu_usec); t0=$(date +%s)
  if [ "$GROUP" = 1 ]; then
    (cd "$work" && exec setsid sh -c "$cmd") < /dev/null &
  else
    (cd "$work" && exec sh -c "$cmd") < /dev/null &
  fi
  CHILD=$!
  wait "$CHILD"
  rc=$?
  CHILD=""
  t1=$(date +%s); c1=$(cpu_usec)
  cpu="-"
  [ -n "$c0" ] && [ -n "$c1" ] && cpu=$(((c1 - c0) / 1000000))
  peak="-"
  [ -r "$cg/memory.peak" ] && peak=$(($(cat "$cg/memory.peak") / 1048576))
  printf '%s\t%s\t%s\t%s\t%s\n' "$name" "$rc" "$((t1 - t0))" "$cpu" "$peak" >> "$RESULTS"
  if [ "$rc" -ne 0 ]; then
    if [ "$name" = supplied-sheet ]; then
      # A fact about the file somebody supplied, not about the commit under review.
      say "the supplied sheet does not match the catalogs: $sheet (this says nothing about the commit; regenerate that file)"
      [ "$sup_rc" -eq 0 ] && sup_rc=$rc
    else
      say "step $name FAILED with $rc"
      if [ "$first_rc" -eq 0 ]; then first_rc=$rc first_name=$name; fi
    fi
    [ "$fail_fast" = 1 ] && break
  fi
done < "$PLAN"

echo
say "result: tier $tier_name, commit $short, compiler ${pinned:-none}${TOOLS_SEEN:+; tools: $TOOLS_SEEN}"
printf '%-24s %6s %8s %9s %12s\n' step exit "wall s" "CPU s" "peak MiB*"
awk -F'\t' '{printf "%-24s %6s %8s %9s %12s\n", $1, $2, $3, $4, $5; w+=$3; if ($4 != "-") c+=$4} END {printf "%-24s %6s %8d %9d\n", "total", "", w, c}' "$RESULTS"
say "* peak MiB is the scope's memory.peak so far (it includes page cache); CPU s is the scope's cpu.stat difference around the step"
if [ "$first_rc" -ne 0 ]; then
  say "FAILED: the first failing step is $first_name (exit $first_rc)"
  [ "$sup_rc" -ne 0 ] && say "and the supplied sheet does not match the catalogs: $sheet"
  exit "$first_rc"
fi
if [ "$sup_rc" -ne 0 ]; then
  say "FAILED: the supplied sheet does not match the catalogs: $sheet. Every step of the commit passed; the file is stale, not the commit."
  exit "$sup_rc"
fi
say "all steps passed"
exit 0
