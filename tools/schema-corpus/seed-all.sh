#!/bin/sh
# Seed every release of tools/schema-corpus/releases.tsv, one at a time, each through tools/run-capped.sh (after a quiet check when QUIET names the script).
#
#   tools/schema-corpus/seed-all.sh FETCHED OUTDIR [RELEASE...]
#
# FETCHED holds what `tools/upgrade-look/fetch.py` downloaded and checked: FETCHED/rel/<release>/planeter, FETCHED/rel/<release>.build-info.txt,
# FETCHED/prikk/<version>/prikk, and FETCHED/fetch.log (the line fetch.py printed for each, which holds the asset's sha256).
# OUTDIR gets <release>.sql (the dump) and data-<release>/ (the seeded data directory, for the real route of the inventory: scratch, never committed).
set -u
FETCHED=$1; OUT=$2; shift 2
HERE=$(dirname "$0")
want=${*:-}
mkdir -p "$OUT"
grep -v '^#' "$HERE/releases.tsv" | while IFS='	' read -r rel prikk published; do
  if [ -n "$want" ]; then case " $want " in *" $rel "*) ;; *) continue;; esac; fi
  sha=$(grep "^\[$rel\] " "$FETCHED/fetch.log" | head -1 | sed -E 's/.*sha256 ([0-9a-f]{64}) =.*/\1/')
  commit=$(sed -n 's/^commit: //p' "$FETCHED/rel/$rel.build-info.txt" | head -1)
  [ -n "${QUIET:-}" ] && sh "$QUIET" 76 600
  tools/run-capped.sh -- python3 -I "$HERE/seed.py" "$OUT/s-$rel" "$rel" --binary "$FETCHED/rel/$rel/planeter" --prikk "$FETCHED/prikk/$prikk" \
    --prikk-version "$prikk" --asset-sha256 "$sha" --published "$published" --build-commit "$commit" --out "$OUT/$rel.sql" --keep-data "$OUT/data-$rel" 2>&1 \
    | grep -v '^run-capped'
  rm -rf "$OUT/s-$rel"
done
