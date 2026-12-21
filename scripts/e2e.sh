#!/bin/bash
# End-to-end run on a NEW machine (default gnomac-e2e; never point it at a machine you use: step 1 deletes it).
#   scripts/e2e.sh [machine]      results: target/e2e/<machine>-run.txt, screenshots in target/e2e/shots/
# Exit status: 0 only when every step and check passed (a summary is printed last). Curated results and shrunk
# screenshots (sips -Z 1600) are copied into docs/e2e by hand.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
M=${1:-gnomac-e2e}; export GNOMAC_MACHINE=$M
BIN=${BIN:-dist/Gnomac.app/Contents/MacOS/Gnomac}; OUT=target/e2e; mkdir -p $OUT/shots
ORB=/Applications/OrbStack.app/Contents/MacOS/bin/orbctl
t() { local s; s=$(date +%s); "$@"; local rc=$?; echo "  -> exit $rc in $(( $(date +%s) - s )) s"; return $rc; }
WINID=${TMPDIR:-/tmp}/gnomac-winid
[ -x $WINID ] || echo 'import CoreGraphics
for w in CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]] where (w["kCGWindowName"] as? String) == CommandLine.arguments[1] { print(w["kCGWindowNumber"]!); break }' > $WINID.swift && swiftc -O -o $WINID $WINID.swift
winshot() { # screenshot the on-screen window with this title (needs Screen Recording for the terminal)
  local id; id=$($WINID "$1")
  [ -n "$id" ] && screencapture -x -o -l"$id" "$2" && echo "  screenshot $2"
}
{
echo "== $(date '+%F %T') Gnomac e2e on '$M' ($($ORB version | head -1))"
if grep -q "^$M " <<<"$($ORB list)"; then echo "== 0. delete old '$M'"; t $BIN delete; fi
echo "== 1. setup from zero"; t $BIN setup || exit 1
echo "== 2. setup again (must be all '(done)')"; t $BIN setup
echo "== 3. open GNOME"; t $BIN open; sleep 8
echo "== 3b. close + reopen (session must really stop)"; t $BIN close; sleep 2; grep -q "GNOME — $M" <<<"$($ORB apps list)" && echo "  FAIL window still open" || echo "  PASS window gone"; t $BIN open; sleep 8
winshot "GNOME — $M" $OUT/shots/$M-gnome.png
echo "== 4. checks inside the machine"; { echo "GNOMAC_REPO='$PWD'"; cat scripts/e2e-verify.sh; } | $ORB run -m "$M" bash -s; echo "  -> exit $? (checks)"
echo "== 5. machine restart: GNOME autostarts"; s=$(date +%s); $ORB restart $M
for _ in $(seq 180); do grep -q "GNOME — $M" <<<"$($ORB apps list)" && break; sleep 1; done; echo "  window back after $(( $(date +%s) - s )) s"
echo "== 6. status"; $BIN status
} 2>&1 | sed -u "s|$HOME|/Users/me|g; s/ as $USER / as the user /" | tee $OUT/$M-run.txt   # no personal paths in the committed log
# Summary: any failed step (non-zero exit) or failed check fails the run
LOG=$OUT/$M-run.txt
BAD=$(grep -cE '^ *FAIL|-> exit [1-9]' "$LOG")
echo "== summary: $(grep -cE '^ *PASS' "$LOG") passed, $BAD failed (log: $LOG)"
grep -E '^ *FAIL|-> exit [1-9]' "$LOG"
[ "$BAD" = 0 ]
