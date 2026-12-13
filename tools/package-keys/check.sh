#!/bin/sh
# package-keys: no private key in any package that would be published (a crate is never taken back from crates.io).
# For each of the twelve published crates, `cargo package --list`; fail if a listed file is named like a key (`*.pem`, `*.key`, `*.seed`, `*.p12`) or
# contains `PRIVATE KEY-----` or `-----BEGIN PRIVATE`. Run it from the repository root (CI, and `tools/gates.sh` in the worktree it made). The list
# `known` below is empty (IS-76: the two test keys that earlier packages held as strings are fixtures now, which the packages leave out); a file
# named in it as `crate:path` would be printed every time and not be a failure, and any other file is.
# Found by the release tier of 0.12.0 (`planeter-web`'s `tests/way_back.rs`, which held a throw-away key as a string); run since then by CI and by the
# review tier as well, where it takes a second.
crates="planeter-i18n planeter-prikk planeter-store planeter-core planeter-auth planeter-store-sqlite planeter-ci planeter-registry planeter-transport planeter-web planeter planeter-client"
known=""
bad=0 files=0
for c in $crates; do
  dir=crates/$c
  list=$(cargo package --list -p "$c" --locked 2> /dev/null) || { echo "package-keys: cannot list the package of $c"; exit 2; }
  for f in $list; do
    files=$((files + 1))
    case "$f" in
      *.pem | *.key | *.seed | *.p12) echo "package-keys: $c: $f is named like a key"; bad=$((bad + 1)); continue ;;
    esac
    [ -f "$dir/$f" ] || continue
    if grep -qE 'PRIVATE KEY-----|-----BEGIN PRIVATE' "$dir/$f" 2> /dev/null; then
      case " $known " in
        *" $c:$f "*) echo "package-keys: $c: $f holds a test key as a string (known, in earlier releases' packages)" ;;
        *) echo "package-keys: $c: $f holds a private key"; bad=$((bad + 1)) ;;
      esac
    fi
  done
done
echo "package-keys: looked at $files files of: $crates"
if [ "$bad" -ne 0 ]; then echo "package-keys: $bad file(s) must not be in a published package"; exit 1; fi
echo "package-keys: no private key in any package"
