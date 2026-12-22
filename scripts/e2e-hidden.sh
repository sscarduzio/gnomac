#!/bin/bash
# With the user: Plasma while its window can't be seen (guest/kde/hidden.c). It says what to do, one line at a time; meanwhile it writes down each
# second how many frames an app in Plasma gets and how much OrbStack's graphics helper holds. Needs an unlocked Mac and a KDE test machine.
#   scripts/e2e-hidden.sh <machine>
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. scripts/e2e-lib.sh
M=$1; [[ $M == *e2e* ]] || { echo "'$M' is not a test machine: use a name with e2e in it" >&2; exit 1; }
export GNOMAC_MACHINE=$M GNOMAC_DESKTOP=kde
T=$(mktemp -d); LOG=$T/frames MEM=$T/memory
held() { footprint -p "$(pgrep -f 'MacOS/OrbStack Graphics Helper')" 2>/dev/null | awk '/phys_footprint:/{print int(($3=="GB") ? $2*1024 : $2); exit}'; }
stop() { kill "$W" "$A" 2>/dev/null; guest 'pkill -f scripts/e2e-hidden.py; systemctl --user stop gnomac-session'; rm -rf "$T"; }
$ORB run -m "$M" bash -c 'rpm -q gtk4 >/dev/null || sudo -n dnf install -yq gtk4' || exit 1
"$BIN" open || exit 1
trap stop EXIT
sleep 8
guest "exec python3 '$PWD/scripts/e2e-hidden.py'" > "$LOG" 2>/dev/null & A=$!
while sleep 1; do
  m=$(held); echo "$(date +%s) ${m:-0}"
  [ "${m:-0}" -lt 12000 ] || { echo "$(date +%s) TOO MUCH"; guest 'systemctl --user stop gnomac-session'; break; }
done > "$MEM" & W=$!

# what to do, and what must have happened: at least $2 s without frames, no growth meanwhile, and frames again before Return
step() {
  local name=$1 want=$2 from to; shift 2
  from=$(date +%s)
  printf '\n>>> %s\n    Then come back here with Cmd+Tab, without the mouse over the Plasma window, wait 5 seconds and press Return. ' "$*"; read -r _
  to=$(date +%s)
  awk -v a="$from" -v b="$to" -v want="$want" -v name="$name" '
    NR == FNR { if ($1 >= a && $1 <= b) { if ($2 == 0) still++; if ($1 > b - 5) { last += $2; k++ } } next }
    $1 >= a && $1 <= b { if (!low || $2 < low) low = $2; if ($2 > high) high = $2 }
    /TOO MUCH/ { much = 1 }
    END {
      fps = k ? last / k : 0; grew = high - low; got = still " s without a frame, " int(fps) " a second at the end, graphics memory " low " to " high " MB"
      print ((still >= want && fps > 25 && grew < 400 && !much) ? "PASS " : "FAIL ") "hidden: " name ": " got
    }' "$LOG" "$MEM" | tee -a "$OUT/$M-hidden.txt"
}
: > "$OUT/$M-hidden.txt"
echo "The window named '$M' is the test's. Leave your own alone."
step 'locked' 40 'Lock the Mac (Ctrl+Cmd+Q), wait a minute, unlock it.'
step 'covered' 40 "Cover the test window completely with another one for a minute, then uncover it."
step 'minimized' 40 'Minimize the test window (yellow button) for a minute, then open it again from the Dock.'
step 'another Space' 40 'Switch to another Space (Ctrl+Right) for a minute, then back.'
step 'resized while covered' 5 'Cover it halfway, change its size, cover it completely for 20 seconds, then uncover it.'
printf '\n>>> Last one: minimize the test window and press Return. '; read -r _
t=$(date +%s); "$BIN" close; s=$(($(date +%s) - t))
{ if [ $s -le 8 ]; then echo "PASS hidden: closing while hidden: $s s"; else echo "FAIL hidden: closing while hidden took $s s"; fi; } | tee -a "$OUT/$M-hidden.txt"
finish "$OUT/$M-hidden.txt" 6
