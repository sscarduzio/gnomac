#!/bin/bash
# End-to-end run on a NEW machine (default gnomac-e2e; never point it at a machine you use: step 1 deletes it).
#   scripts/e2e.sh [machine]      results: docs/e2e/<machine>-*.txt, screenshots in docs/e2e/shots/
set -uo pipefail
cd "$(dirname "$0")/.."
M=${1:-gnomac-e2e}; export GNOMAC_MACHINE=$M
BIN=${BIN:-dist/Gnomac.app/Contents/MacOS/Gnomac}; OUT=docs/e2e; mkdir -p $OUT/shots
ORB=/Applications/OrbStack.app/Contents/MacOS/bin/orbctl
t() { local s=$(date +%s); "$@"; local rc=$?; echo "  -> exit $rc in $(( $(date +%s) - s )) s"; return $rc; }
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
echo "== 4. checks inside the machine"; { echo "GNOMAC_REPO='$PWD'"; cat scripts/e2e-verify.sh; } | $ORB run -m $M bash -s
echo "== 5. machine restart: GNOME autostarts"; s=$(date +%s); $ORB restart $M
for i in $(seq 180); do grep -q "GNOME — $M" <<<"$($ORB apps list)" && break; sleep 1; done; echo "  window back after $(( $(date +%s) - s )) s"
echo "== 6. status"; $BIN status
} 2>&1 | sed -u "s|$HOME|/Users/me|g; s/ as $USER / as the user /" | tee $OUT/$M-run.txt   # no personal paths in the committed log
