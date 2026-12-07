#!/bin/sh
# tools/capped.sh BOX_SECONDS UNIT CMD...: run CMD niced 19 under a one-core cap, in a time box; a sampler stops it at 95 C.
# Prints the CPU temperature at start and end. Exit code: CMD's, or 124 (box), 125 (heat).
box=$1; unit=$2; shift 2
temp() { sensors 2>/dev/null | awk -F'[+°]' '/^Tctl:/ {print int($2)}'; }
n=0; while [ "$(temp)" -ge 93 ] && [ $n -lt 120 ]; do sleep 5; n=$((n+1)); done  # do not start at the stop temperature (at most 10 minutes)
echo "capped: start $(date '+%F %T') box ${box}s Tctl $(temp) C"
systemd-run --user --quiet --collect --pipe --wait --unit="$unit" -p CPUQuota=100% -p WorkingDirectory="$PWD" --setenv=PATH="$PATH" -- nice -n 19 "$@" &
runner=$!
start=$(date +%s); why=0
while kill -0 $runner 2>/dev/null; do
  sleep 5
  t=$(temp)
  if [ "${t:-0}" -ge 95 ]; then why=125; echo "capped: CPU ${t} C: stopping $unit"; systemctl --user stop "$unit.service"; break; fi
  if [ $(( $(date +%s) - start )) -ge "$box" ]; then why=124; echo "capped: time box of ${box}s reached: stopping $unit"; systemctl --user stop "$unit.service"; break; fi
done
wait $runner; rc=$?
echo "capped: end $(date '+%F %T') Tctl $(temp) C exit $rc${why:+ (stopped: $why)}"
[ "$why" != 0 ] && exit $why
exit $rc
