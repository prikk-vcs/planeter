#!/bin/sh
# The rewrite look as a step of the commit tier (tools/gates.sh adds it when a diff can break it: A3.0). Run from the repository root.
#
# It is SKIPPED, with the reason printed (never silently), where the look cannot run: no `unshare`, user namespaces refused, `prikk` not on PATH (the
# server needs it), or no python3. A skip is exit 0 and says "SKIPPED" and why; CI runs the look on its own runner (a tmpfs mounted with sudo), so a
# skipped commit tier is not a skipped gate, but you did not see it: the line says so.
#
# GATES_REWRITE_LOOK_PROBE replaces the probe of user namespaces (the script's own test sets it to `false` to see the skip).
skip() { echo "rewrite-look: SKIPPED here: $1 (CI runs it on the pushed commit; it was not run on your tree)"; exit 0; }
command -v python3 > /dev/null 2>&1 || skip "python3 is not installed"
command -v unshare > /dev/null 2>&1 || skip "unshare (util-linux) is not installed"
command -v prikk > /dev/null 2>&1 || skip "prikk is not on PATH (the server needs it)"
probe=${GATES_REWRITE_LOOK_PROBE:-unshare --user --map-root-user --mount true}
$probe > /dev/null 2>&1 || skip "user namespaces are not available to you ($probe fails)"
cargo build -q --locked -p planeter || { echo "rewrite-look: the debug build of planeter failed"; exit 1; }
bin=${CARGO_TARGET_DIR:-target}/debug/planeter
[ -x "$bin" ] || { echo "rewrite-look: no debug binary at $bin"; exit 1; }
work=$(mktemp -d "${TMPDIR:-/tmp}/rewrite-look.XXXXXX") || exit 1
trap 'rm -rf "$work"' EXIT
# the sizes CI uses (--big-mib 200 --small-mib 30); each scene mounts a tmpfs of its own in a user namespace, nothing is mounted on this machine
python3 -I tools/rewrite-look/rewrite_look.py "$work" --binary "$bin" --big-mib 200 --small-mib 30
