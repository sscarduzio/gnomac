#!/bin/bash
# With the user: Plasma while its window can't be seen (guest/kde/hidden.c). It says what to do, one line at a time; meanwhile it writes down each
# second how many frames an app in Plasma gets and how much OrbStack's graphics helper holds. Needs an unlocked Mac and a KDE test machine.
# No key to press here: it sees each step in the frames.
#   scripts/e2e-hidden.sh <machine>     (ONE_SPACE=1: the Mac has no second Space)
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. scripts/e2e-lib.sh
# "<longest stretch hidden, s> <s shown since> <graphics memory at its lowest, highest, MB> <1: too much>" since second $1. Hidden: under 5 frames
# a second, as OrbStack still asks for one or two. Memory counts from the stretch's third second: a new size takes some of its own
judge() {
  awk -v a="$1" '
    NR == FNR { if ($1 < a) next; if ($2 < 5) { if (++run > best) { best = run; end = $1 } } else run = 0; back = $2 > 25 ? back + 1 : 0; next }
    $1 >= a && /TOO MUCH/ { much = 1; next }
    $1 > end - best + 2 && $1 <= end { if (!low || $2 < low) low = $2; if ($2 > high) high = $2 }
    END { print best + 0, back + 0, low + 0, high + 0, much + 0 }' "$2" "$3"
}
[ "${1:-}" != --judge ] || { judge "$2" "$3" "$4"; exit; }  # scripts/test_hidden.sh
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

# what to do; it goes on by itself once the window was hidden for $2 s and has been moving again for 5
step() {
  local name=$1 want=$2 from best=0 back=0 low=0 high=0 much=0; shift 2
  from=$(date +%s); printf '\n>>> %s\n' "$*"
  while [ $(($(date +%s) - from)) -lt 300 ] && [ "$much" = 0 ]; do
    sleep 1; read -r best back low high much <<<"$(judge "$from" "$LOG" "$MEM")"
    [ "$best" -lt "$want" ] || [ "$back" -lt 5 ] || break
  done
  ok "hidden: $name: $best s hidden, then moving again for $back s, graphics memory $low to $high MB meanwhile" \
    test "$best" -ge "$want" -a "$back" -ge 5 -a $((high - low)) -lt 400 -a "$much" = 0 | tee -a "$OUT/$M-hidden.txt"
}
: > "$OUT/$M-hidden.txt"
echo "The window named '$M' is the test's. Leave your own alone."
step 'locked' 40 'Lock the Mac, wait a minute, unlock it.'
step 'covered' 40 "Cover the test window completely with another one for a minute, then uncover it."
step 'minimized' 40 'Minimize the test window (yellow button) for a minute, then open it again from the Dock.'
if [ -n "${ONE_SPACE:-}" ]; then skip 1 'hidden: another Space: this Mac has only one' | tee -a "$OUT/$M-hidden.txt"
else step 'another Space' 40 'Switch to another Space (Ctrl+Right) for a minute, then back.'; fi
step 'resized while covered' 5 'Cover it halfway, change its size, cover it completely for 20 seconds, then uncover it.'
printf '\n>>> Last one: minimize the test window and leave it there.\n'; from=$(date +%s)
for _ in $(seq 300); do sleep 1; read -r best _ <<<"$(judge "$from" "$LOG" "$MEM")"; [ "$best" -lt 5 ] || break; done
ok 'hidden: minimized for the last check' test "$best" -ge 5 | tee -a "$OUT/$M-hidden.txt"
t=$(date +%s); "$BIN" close; s=$(($(date +%s) - t))
{ if [ $s -le 8 ]; then echo "PASS hidden: closing while hidden: $s s"; else echo "FAIL hidden: closing while hidden took $s s"; fi; } | tee -a "$OUT/$M-hidden.txt"
finish "$OUT/$M-hidden.txt" 7
