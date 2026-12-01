#!/bin/sh
# Tests of tools/run-capped.sh: the derivation of the limits for machines that are not this one, the overrides, and the path without
# systemd-run. No build, no cap, nothing heavy: `sh tools/tests/run-capped.sh` (run from `cargo test` by tools/pin-check/tests/shell_tools.rs).
set -u
unset RUN_CAPPED_CPU RUN_CAPPED_MEM RUN_CAPPED_JOBS RUN_CAPPED_NICE RUN_CAPPED_LOCK_HELD RUN_CAPPED_LOCK_WAIT RUN_CAPPED_LOCK_DIR RUN_CAPPED_SAMPLE_INTERVAL RUN_CAPPED_SAMPLE_DIR RUN_CAPPED_SYSFS RUN_CAPPED_PROC RUN_CAPPED_PS RUN_CAPPED_NOW RUN_CAPPED_HOT_PCT
repo=$(cd "$(dirname "$0")/../.." && pwd)
rc="$repo/tools/run-capped.sh"
fails=0
check() { # name expected got
  if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: expected [$2] got [$3]"; fails=$((fails + 1)); fi
}
gib() { echo $(($1 * 1024 * 1024)); }

# --- the derivation: CORES, MEMORY -> "CPU MEM JOBS" (cores' worth/16 in [200, 800]; min(16 GiB, 40%); cores/4 in [2, 8])
for row in \
  "4 8 200 3276M 2" "4 16 200 6553M 2" "4 64 200 16G 2" \
  "8 8 200 3276M 2" "8 16 200 6553M 2" "8 64 200 16G 2" \
  "16 8 200 3276M 4" "16 16 200 6553M 4" "16 64 200 16G 4" \
  "32 8 200 3276M 8" "32 16 200 6553M 8" "32 64 200 16G 8" \
  "64 8 400 3276M 8" "64 16 400 6553M 8" "64 64 400 16G 8" \
  "48 16 300 6553M 8" "80 16 500 6553M 8" "2 4 200 1638M 2" "128 256 800 16G 8" "256 256 800 16G 8"; do
  set -- $row
  check "derive $1 cores, $2 GiB" "$3 $4 $5" "$(sh "$rc" --derive "$1" "$(gib "$2")")"
done
check "derive needs two numbers" "2" "$(sh "$rc" --derive 4 > /dev/null 2>&1; echo $?)"

# --- the overrides, with a stand-in systemd-run that records its arguments and then runs the command it was given
tmp=$(mktemp -d "${TMPDIR:-/tmp}/run-capped-test.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/bin" "$tmp/lockdir"
RUN_CAPPED_LOCK_DIR="$tmp/lockdir"   # the tests never touch the machine's real lock
RUN_CAPPED_SAMPLE_INTERVAL=0        # the sampler has its own tests below
export RUN_CAPPED_LOCK_DIR RUN_CAPPED_SAMPLE_INTERVAL
cat > "$tmp/bin/systemd-run" <<'STUB'
#!/bin/sh
# probe: `--user --scope -q -p CPUQuota=100% true`
for a; do [ "$a" = "CPUQuota=100%" ] && exit 0; done
echo "$@" > "$STUB_LOG"
while [ "$1" != "--" ]; do shift; done
shift
exec "$@"
STUB
chmod +x "$tmp/bin/systemd-run"
run() { # env assignments are in the caller; prints the recorded systemd-run line
  : > "$tmp/log"
  STUB_LOG="$tmp/log" PATH="$tmp/bin:$PATH" "$@" > /dev/null 2> "$tmp/err"
  cat "$tmp/log"
}
cores_here=$(getconf _NPROCESSORS_ONLN)
line=$(run env -u RUN_CAPPED_CPU -u RUN_CAPPED_MEM -u RUN_CAPPED_JOBS -u RUN_CAPPED_NICE -u CARGO_BUILD_JOBS sh "$rc" -- true)
want=$(sh "$rc" --derive "$cores_here" "$(sed -n 's/^MemTotal: *\([0-9]*\) kB.*/\1/p' /proc/meminfo)" | cut -d' ' -f1)
check "the default on this host ($cores_here cores) is the derived quota" "yes" "$(case "$line" in *"CPUQuota=${want}%"*) echo yes ;; *) echo no ;; esac)"
check "the numbers and the reasons are printed" "yes" "$(grep -q 'CPUQuota=.*% (a sixteenth of' "$tmp/err" && grep -q 'MemoryMax=.* (the smaller of 16 GiB and 40%' "$tmp/err" && grep -q 'CARGO_BUILD_JOBS=.* (cores / 4' "$tmp/err" && echo yes || echo no)"
line=$(run env RUN_CAPPED_CPU=321 RUN_CAPPED_MEM=3G RUN_CAPPED_JOBS=5 RUN_CAPPED_NICE=7 sh "$rc" -- true)
case "$line" in *"CPUQuota=321%"*"MemoryMax=3G"*) r=yes ;; *"MemoryMax=3G"*"CPUQuota=321%"*) r=yes ;; *) r=no ;; esac
check "the RUN_CAPPED_* variables override" "yes" "$r"
check "the nice override" "yes" "$(case "$line" in *"nice -n 7"*) echo yes ;; *) echo no ;; esac)"
check "the jobs override reaches the command" "5" "$(STUB_LOG="$tmp/log" PATH="$tmp/bin:$PATH" RUN_CAPPED_JOBS=5 sh "$rc" -- sh -c 'echo $CARGO_BUILD_JOBS' 2> /dev/null)"
line=$(run env RUN_CAPPED_CPU=321 sh "$rc" --cpu 456 -- true)
check "a flag beats the variable" "yes" "$(case "$line" in *"CPUQuota=456%"*) echo yes ;; *) echo no ;; esac)"
# --- a quota below 200 % is refused (RFC 010 Amendment 2: the tests were measured to fail below it) unless --allow-low-cap is given
refused="$(STUB_LOG="$tmp/log" PATH="$tmp/bin:$PATH" sh "$rc" --no-lock --cpu 90 -- echo ran 2>&1; echo "status $?")"
check "a cap of 90 % is refused: nothing runs" "" "$(STUB_LOG="$tmp/log" PATH="$tmp/bin:$PATH" sh "$rc" --no-lock --cpu 90 -- echo ran 2> /dev/null)"
check "the refusal's exit status is 2" "yes" "$(case "$refused" in *"status 2") echo yes ;; *) echo no ;; esac)"
check "the refusal's sentence" "yes" "$(case "$refused" in *"The project's tests were measured to fail below 200 %: a wait budget in a test expires (RFC 010 Amendment 2). Use --allow-low-cap to run anyway, knowing a failure may be the cap's."*) echo yes ;; *) echo no ;; esac)"
check "the refusal names the quota and where it came from" "yes" "$(case "$refused" in *"quota of 90 % (--cpu)"*) echo yes ;; *) echo no ;; esac)"
refused="$(RUN_CAPPED_CPU=150 STUB_LOG="$tmp/log" PATH="$tmp/bin:$PATH" sh "$rc" --no-lock -- echo ran 2>&1; echo "status $?")"
check "RUN_CAPPED_CPU below 200 % is refused too" "yes" "$(case "$refused" in *"RUN_CAPPED_CPU"*"status 2") echo yes ;; *) echo no ;; esac)"
# (with the lock held by someone else, a refused job says "refused" at once and does not wait for it)
( exec 7>> "$tmp/lockdir/planeter-heavy-job-$(id -u).lock"; flock -n 7 && exec sleep 30 ) &
holder=$!
sleep 1
check "the refusal comes before the lock: a held lock is not waited for" "yes" "$(case "$(sh "$rc" --cpu 50 --wait 1 -- true 2>&1; echo "status $?")" in *refused*"status 2") echo yes ;; *) echo no ;; esac)"
kill "$holder" 2> /dev/null; wait "$holder" 2> /dev/null
line=$(run env sh "$rc" --cpu 150 --allow-low-cap -- true)
check "--allow-low-cap lets 150 % through, to the cap" "yes" "$(case "$line" in *"CPUQuota=150%"*) echo yes ;; *) echo no ;; esac)"
check "--allow-low-cap says the quota is below what was measured" "yes" "$(grep -q 'allow-low-cap: the quota is 150 %' "$tmp/err" && echo yes || echo no)"
line=$(run env sh "$rc" --cpu 200 -- true)
check "200 % is allowed without the flag" "yes" "$(case "$line" in *"CPUQuota=200%"*) echo yes ;; *) echo no ;; esac)"
check "200 % prints no low-cap line" "no" "$(grep -q 'allow-low-cap' "$tmp/err" && echo yes || echo no)"
line=$(run env RUN_CAPPED_CPU=150 sh "$rc" --allow-low-cap -- true)
check "--allow-low-cap lets a RUN_CAPPED_CPU below 200 % through" "yes" "$(case "$line" in *"CPUQuota=150%"*) echo yes ;; *) echo no ;; esac)"
check "a quota that is not a number is refused" "2" "$(sh "$rc" --no-lock --cpu lots -- true > /dev/null 2>&1; echo $?)"
check "CARGO_BUILD_JOBS, if set, is kept" "3" "$(STUB_LOG="$tmp/log" PATH="$tmp/bin:$PATH" CARGO_BUILD_JOBS=3 sh "$rc" -- sh -c 'echo $CARGO_BUILD_JOBS' 2> /dev/null)"
check "MemorySwapMax=0 is always set" "yes" "$(case "$(run sh "$rc" -- true)" in *"MemorySwapMax=0"*) echo yes ;; *) echo no ;; esac)"
check "the exit status is the command's" "9" "$(STUB_LOG="$tmp/log" PATH="$tmp/bin:$PATH" sh "$rc" -- sh -c 'exit 9' > /dev/null 2>&1; echo $?)"

# --- the machine-wide lock (RFC 010 Amendment 2): one heavy job at a time
lk="$tmp/lockdir/planeter-heavy-job-$(id -u).lock"
wait_for() { # a file that appears (at most ~10 s)
  i=0
  while [ ! -s "$1" ] && [ "$i" -lt 50 ]; do sleep 0.2; i=$((i + 1)); done
}
runlk() { STUB_LOG="$tmp/log" PATH="$tmp/bin:$PATH" sh "$rc" "$@"; }
: > "$tmp/order"
runlk -- sh -c 'echo A-start >> "$1"; sleep 2; echo A-end >> "$1"' sh "$tmp/order" > /dev/null 2>&1 &
apid=$!
wait_for "$tmp/order"
runlk -- sh -c 'echo B-start >> "$1"; echo B-end >> "$1"' sh "$tmp/order" > /dev/null 2> "$tmp/errB"
wait "$apid"
check "two jobs never overlap: the second starts after the first has ended" "A-start A-end B-start B-end" "$(tr '\n' ' ' < "$tmp/order" | sed 's/ $//')"
check "the second says it waits and who holds the lock (the command and its pid)" "yes" "$(grep -q 'waiting for the heavy-job lock' "$tmp/errB" && grep -q 'held by `sh -c echo A-start' "$tmp/errB" && grep -q 'pid [0-9]*, running 0 min' "$tmp/errB" && echo yes || echo no)"
check "...and says when it got the lock" "yes" "$(grep -q 'got the lock' "$tmp/errB" && echo yes || echo no)"
check "a job inside a holder does not wait for its own parent" "inner" "$(runlk --wait 1 -- sh "$rc" --wait 1 -- echo inner 2> /dev/null)"
# a killed holder releases it
rm -f "$lk.info"
runlk -- sleep 60 > /dev/null 2>&1 &
hpid=$!
wait_for "$lk.info"
kill -9 "$(cut -f1 "$lk.info")"; wait "$hpid" 2> /dev/null
check "a killed holder released the lock: the next job runs at once" "0" "$(runlk --wait 5 -- true > /dev/null 2>&1; echo $?)"
# the give-up
rm -f "$lk.info"
runlk -- sleep 60 > /dev/null 2>&1 &
hpid=$!
wait_for "$lk.info"
rm -f "$tmp/ran"
runlk --wait 1 -- touch "$tmp/ran" > /dev/null 2> "$tmp/errC"; rcC=$?
check "a job that waits too long gives up with exit status 3" "3" "$rcC"
check "...with a sentence that says who holds it and that nothing was run" "yes" "$(grep -q 'gave up' "$tmp/errC" && grep -q 'held after 1 s by `sleep 60`' "$tmp/errC" && grep -q 'Nothing was run' "$tmp/errC" && echo yes || echo no)"
check "...and the command did not run" "no" "$([ -e "$tmp/ran" ] && echo yes || echo no)"
check "--no-lock runs beside a holder and says so loudly" "0 yes" "$(runlk --no-lock -- true > /dev/null 2> "$tmp/errD"; echo "$? $(grep -q 'NO machine-wide lock' "$tmp/errD" && echo yes || echo no)")"
kill "$(cut -f1 "$lk.info")"; wait "$hpid" 2> /dev/null
check "a --wait that is not a number is refused" "2" "$(runlk --wait soon -- true > /dev/null 2>&1; echo $?)"

# --- the heat sampler (RFC 010 Amendment 2): sensors found by name, a fake ps, the block, the exit status
mkdir -p "$tmp/sys1/class/hwmon/hwmon0" "$tmp/sys1/class/hwmon/hwmon1" "$tmp/sys1/class/hwmon/hwmon2" "$tmp/proc1"
put() { printf '%s\n' "$2" > "$1"; }   # put FILE TEXT
put "$tmp/sys1/class/hwmon/hwmon0/name" nvme;    put "$tmp/sys1/class/hwmon/hwmon0/temp1_label" Composite
put "$tmp/sys1/class/hwmon/hwmon0/temp1_input" 40000; put "$tmp/sys1/class/hwmon/hwmon0/temp1_max" 86850
put "$tmp/sys1/class/hwmon/hwmon1/name" coretemp; put "$tmp/sys1/class/hwmon/hwmon1/temp1_label" "Package id 0"; put "$tmp/sys1/class/hwmon/hwmon1/temp1_input" 70000
put "$tmp/sys1/class/hwmon/hwmon2/name" k10temp; put "$tmp/sys1/class/hwmon/hwmon2/temp1_label" Tctl; put "$tmp/sys1/class/hwmon/hwmon2/temp1_input" 61000
put "$tmp/proc1/loadavg" "1.50 1.20 1.00 2/300 12345"
mkdir -p "$tmp/proc1/900" "$tmp/proc1/901" "$tmp/proc1/500" "$tmp/proc1/501"
put "$tmp/proc1/900/cgroup" "0::/user.slice/run-x.scope"; put "$tmp/proc1/901/cgroup" "0::/user.slice/run-x.scope"
put "$tmp/proc1/500/cgroup" "0::/user.slice/app-other.scope"; put "$tmp/proc1/501/cgroup" "0::/user.slice/app-other.scope"
cat > "$tmp/fakeps" <<'FPS'
#!/bin/sh
echo "$@" >> "$FAKEPS_ARGS"
cat "$FAKEPS_OUT"
FPS
chmod +x "$tmp/fakeps"
hs() { RUN_CAPPED_SYSFS="$tmp/sys1" RUN_CAPPED_PROC="$tmp/proc1" RUN_CAPPED_PS="$tmp/fakeps" FAKEPS_ARGS="$tmp/psargs" FAKEPS_OUT="$tmp/psout" RUN_CAPPED_NOW="$1" sh "$rc" --sample-once "$tmp/s.tsv" 900 cgroup; }
rm -f "$tmp/s.tsv" "$tmp/s.tsv.prev" "$tmp/psargs"
printf '%s\n' "500 1 10 hotjob" "501 1 5 other" "900 1 10 prikkjob" "901 900 10 child of the run" > "$tmp/psout"
hs 1000
printf '%s\n' "500 1 30 hotjob" "501 1 6 other" "900 1 90 prikkjob" "901 900 80 child of the run" > "$tmp/psout"
hs 1010
check "a sample is one line of: time, load, CPU temp, NVMe temp, the top outside the run" "1010	1.50	61.0	40.0	hotjob:200,other:10" "$(tail -1 "$tmp/s.tsv")"
check "the sensors were found by name (k10temp's Tctl before coretemp's package; the NVMe's Composite)" "61.0 40.0" "$(tail -1 "$tmp/s.tsv" | cut -f3,4 | tr '\t' ' ')"
check "the run's own cgroup is left out (the run's job, 900, and its child, 901, used the most)" "no" "$(tail -1 "$tmp/s.tsv" | grep -q 'prikkjob\|child' && echo yes || echo no)"
check "ps is asked for command names only: no arguments, no paths" "yes" "$(grep -q 'comm=' "$tmp/psargs" && ! grep -q 'args\|cmd\|command' "$tmp/psargs" && echo yes || echo no)"
# the same sensors under other hwmon numbers
mv "$tmp/sys1/class/hwmon/hwmon2" "$tmp/sys1/class/hwmon/hwmon7"; mv "$tmp/sys1/class/hwmon/hwmon0" "$tmp/sys1/class/hwmon/hwmon3"
rm -f "$tmp/s.tsv" "$tmp/s.tsv.prev"; hs 2000
check "...whatever the hwmon numbers" "61.0 40.0" "$(tail -1 "$tmp/s.tsv" | cut -f3,4 | tr '\t' ' ')"
rm -rf "$tmp/sys1/class/hwmon/hwmon7"
rm -f "$tmp/s.tsv" "$tmp/s.tsv.prev"; hs 2000
check "without k10temp the coretemp package is used" "70.0" "$(tail -1 "$tmp/s.tsv" | cut -f3)"
rm -rf "$tmp/sys1/class/hwmon/hwmon1"
mkdir -p "$tmp/sys1/class/thermal/thermal_zone0" "$tmp/sys1/class/thermal/thermal_zone1"
put "$tmp/sys1/class/thermal/thermal_zone0/type" acpitz; put "$tmp/sys1/class/thermal/thermal_zone0/temp" 30000
put "$tmp/sys1/class/thermal/thermal_zone1/type" x86_pkg_temp; put "$tmp/sys1/class/thermal/thermal_zone1/temp" 55000
rm -f "$tmp/s.tsv" "$tmp/s.tsv.prev"; hs 2000
check "without either, /sys/class/thermal is the fallback (the package zone first)" "55.0" "$(tail -1 "$tmp/s.tsv" | cut -f3)"
# none found: said once, the run goes on, the exit status is the command's
mkdir -p "$tmp/sys0"
out=$(RUN_CAPPED_SYSFS="$tmp/sys0" RUN_CAPPED_PROC="$tmp/proc1" RUN_CAPPED_PS="$tmp/fakeps" FAKEPS_ARGS="$tmp/psargs" FAKEPS_OUT="$tmp/psout" RUN_CAPPED_SAMPLE_INTERVAL=1 RUN_CAPPED_SAMPLE_DIR="$tmp/samp0" STUB_LOG="$tmp/log" PATH="$tmp/bin:$PATH" sh "$rc" -- sh -c 'sleep 3; exit 7' 2>&1 > /dev/null)
rc0=$?
check "no sensor: the file says so once" "1" "$(grep -c '^# no temperature sensor' "$tmp/samp0/samples.tsv")"
check "...the block says so, and the run was not failed by it" "yes" "$(case "$out" in *"heat report"*"no temperature sensor"*) echo yes ;; *) echo no ;; esac)"
check "...samples were still taken (load)" "yes" "$([ "$(grep -vc '^#' "$tmp/samp0/samples.tsv")" -ge 2 ] && echo yes || echo no)"
# a command that ends at once (a refusal) is gone before the first sample: the block says so, and no tool complains of a missing file.
# Deterministic by construction (RFC 010 Amendment 1): the runner says so when `samples.tsv` does not exist when the command has ended, and the real
# sampler creates that file (with its header) a moment after it starts, so a case that runs `true` against it is a race between two processes (it failed
# on CI runners three times). Here the name `samples.tsv` is taken by a directory, so that no sampler, however quick, can create the file: it does not
# exist whatever the timing, which is the state the sentence describes. The stand-in sysfs and proc of the neighbouring cases keep the real machine out.
mkdir -p "$tmp/samp-quick/samples.tsv"
out=$(RUN_CAPPED_SYSFS="$tmp/sys0" RUN_CAPPED_PROC="$tmp/proc1" RUN_CAPPED_SAMPLE_INTERVAL=5 RUN_CAPPED_SAMPLE_DIR="$tmp/samp-quick" STUB_LOG="$tmp/log" PATH="$tmp/bin:$PATH" sh "$rc" -- true 2>&1 > /dev/null)
check "a command that ends before the first sample: the block says so" "yes" "$(case "$out" in *"ended before the first sample was written"*) echo yes ;; *) echo no ;; esac)"
check "...and nothing says a file is missing" "no" "$(case "$out" in *"No such file"*|*"cannot open"*) echo yes ;; *) echo no ;; esac)"
check "the exit status is the command's, with the sampler on" "7" "$(RUN_CAPPED_SAMPLE_INTERVAL=1 RUN_CAPPED_SAMPLE_DIR="$tmp/samp1" STUB_LOG="$tmp/log" PATH="$tmp/bin:$PATH" sh "$rc" -- sh -c 'sleep 1; exit 7' > /dev/null 2>&1; echo $?)"
check "...and the command still reads the standard input" "typed" "$(echo typed | RUN_CAPPED_SAMPLE_INTERVAL=1 RUN_CAPPED_SAMPLE_DIR="$tmp/samp2" STUB_LOG="$tmp/log" PATH="$tmp/bin:$PATH" sh "$rc" -- sh -c 'cat' 2> /dev/null)"
if [ "$(id -u)" != 0 ]; then
  mkdir -p "$tmp/sys2/class/hwmon/hwmon0"; put "$tmp/sys2/class/hwmon/hwmon0/name" k10temp; put "$tmp/sys2/class/hwmon/hwmon0/temp1_label" Tctl; put "$tmp/sys2/class/hwmon/hwmon0/temp1_input" 50000
  chmod 000 "$tmp/sys2/class/hwmon/hwmon0/temp1_input"
  rm -f "$tmp/s.tsv" "$tmp/s.tsv.prev"
  RUN_CAPPED_SYSFS="$tmp/sys2" RUN_CAPPED_PROC="$tmp/proc1" RUN_CAPPED_PS="$tmp/fakeps" FAKEPS_ARGS="$tmp/psargs" FAKEPS_OUT="$tmp/psout" RUN_CAPPED_NOW=3000 sh "$rc" --sample-once "$tmp/s.tsv" 900 cgroup
  check "an unreadable sensor is no sensor, and the sample is still taken" "3000 1.50 -" "$(tail -1 "$tmp/s.tsv" | cut -f1,2,3 | tr '\t' ' ')"
  chmod 600 "$tmp/sys2/class/hwmon/hwmon0/temp1_input"
fi
# the block, from a file made by hand: loads 1, 3 (mean 2); CPU 60, 80 (mean 70, no limit); NVMe 70, 74 (limit 86.85, so above 71.85: one sample)
{
  echo "# run-capped heat samples: x; every 10 s"; echo "# cpu sensor: k10temp Tctl; limit none reported"; echo "# nvme: limit 86.85"; echo "# mode: cgroup"
  printf '100\t1.00\t60.0\t70.0\tclaude:120,x:50\n'
  printf '110\t3.00\t80.0\t74.0\tclaude:160\n'
} > "$tmp/hand.tsv"
want="run-capped: heat report (development machine): 2 sample(s) over 10 s, file $tmp/hand.tsv
run-capped:   load average (1 min): peak 3.00, mean 2.00
run-capped:   CPU temperature: peak 80.0 C, mean 70.0 C; no threshold applied: the sensor reports no limit
run-capped:   NVMe temperature (hottest): peak 74.0 C, mean 72.0 C; 10 s above the device limit 86.85 minus 15 C
run-capped:   hot outside the run (100% of a core or more in a sample): claude (2 sample(s), peak 160%)"
check "the block's text" "$want" "$(sh "$rc" --report "$tmp/hand.tsv")"
check "a run shorter than one interval says so and prints no numbers" "yes" "$(: > "$tmp/empty.tsv"; sh "$rc" --report "$tmp/empty.tsv" | grep -q 'no sample was taken' && echo yes || echo no)"
check "nothing in the block changes a default (the default interval is ten seconds)" "yes" "$(grep -q 'RUN_CAPPED_SAMPLE_INTERVAL:-10' "$rc" && echo yes || echo no)"

# --- without systemd-run: a PATH with only what the script uses
mkdir "$tmp/nobin"
for t in sh nice getconf sed head echo env cat flock mkdir id date kill; do p=$(command -v "$t") && [ -x "$p" ] && ln -sf "$p" "$tmp/nobin/$t"; done
out=$(PATH="$tmp/nobin" RUN_CAPPED_JOBS=6 /bin/sh "$rc" -- sh -c 'echo jobs=$CARGO_BUILD_JOBS' 2> "$tmp/err2")
check "without systemd-run the command still runs, with the jobs" "jobs=6" "$out"
check "without systemd-run it says it is not capped" "yes" "$(grep -q 'NOT capped' "$tmp/err2" && echo yes || echo no)"

[ "$fails" -eq 0 ] && echo "all run-capped tests passed" && exit 0
echo "$fails failed"
exit 1
