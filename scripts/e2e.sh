#!/bin/bash
# End-to-end run on a NEW machine (default gnomac-e2e; never point it at a machine you use: step 1 deletes it).
#   scripts/e2e.sh [machine]      (GNOMAC_DESKTOP=kde: KDE Plasma, default machine gnomac-kde-e2e)
#   results: target/e2e/<machine>-run.txt, screenshots in target/e2e/shots/
# Exit status: 0 only when every step and check passed (a summary is printed last). Curated results and shrunk
# screenshots (sips -Z 1600) are copied into docs/e2e by hand.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
export GNOMAC_DESKTOP=${GNOMAC_DESKTOP:-gnome}
if [ "$GNOMAC_DESKTOP" = kde ]; then M=${1:-gnomac-kde-e2e}; else M=${1:-gnomac-e2e}; fi; export GNOMAC_MACHINE=$M
BIN=${BIN:-dist/Gnomac.app/Contents/MacOS/Gnomac}; OUT=target/e2e; mkdir -p $OUT/shots
ORB=/Applications/OrbStack.app/Contents/MacOS/bin/orbctl
t() { local s; s=$(date +%s); "$@"; local rc=$?; echo "  -> exit $rc in $(( $(date +%s) - s )) s"; return $rc; }
WINID=${TMPDIR:-/tmp}/gnomac-winid
[ -x $WINID ] || echo 'import CoreGraphics
for w in CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]] where (w["kCGWindowName"] as? String) == CommandLine.arguments[1] { print(w["kCGWindowNumber"]!); break }' > $WINID.swift && swiftc -O -o $WINID $WINID.swift
# the desktop's window title as OrbStack lists it (KWin's is fixed, see Desktop::window_rule)
title() { if [ "$GNOMAC_DESKTOP" = kde ]; then grep -o 'KDE Wayland Compositor WL-0 — Press right control[a-z ]*pointer' | head -1; else grep -o "GNOME — $M" | head -1; fi <<<"$($ORB apps list)"; }
winshot() { # screenshot the on-screen window with this title (needs Screen Recording for the terminal)
  local id; id=$($WINID "$1")
  [ -n "$id" ] && screencapture -x -o -l"$id" "$2" && echo "  screenshot $2"
}
{
echo "== $(date '+%F %T') Gnomac e2e on '$M' ($($ORB version | head -1))"
if grep -q "^$M " <<<"$($ORB list)"; then echo "== 0. delete old '$M'"; t $BIN delete; fi
echo "== 1. setup from zero"; t $BIN setup || exit 1
echo "== 2. setup again (must be all '(done)')"; t $BIN setup
echo "== 3. open the desktop"; t $BIN open; sleep 8
echo "== 3b. close + reopen (session must really stop)"; t $BIN close; sleep 2; [ -n "$(title)" ] && echo "  FAIL window still open" || echo "  PASS window gone"; t $BIN open; sleep 8
winshot "$(title)" "$OUT/shots/$M-$GNOMAC_DESKTOP.png"
echo "== 4. checks inside the machine"; { echo "GNOMAC_REPO='$PWD'"; cat scripts/e2e-verify.sh; } | $ORB run -m "$M" bash -s; echo "  -> exit $? (checks)"
[ "$GNOMAC_DESKTOP" = kde ] && { echo "== 4b. clipboard, both ways"; BIN=$BIN ORB=$ORB bash scripts/e2e-clip.sh "$M"; }
echo "== 5. machine restart: the desktop autostarts"; s=$(date +%s); $ORB restart $M
for _ in $(seq 180); do [ -n "$(title)" ] && break; sleep 1; done; [ -n "$(title)" ] || echo "  FAIL no window after a restart"; echo "  window back after $(( $(date +%s) - s )) s"
echo "== 6. status"; $BIN status
if [ "$GNOMAC_DESKTOP" = kde ]; then
  state() { $ORB list | awk -v m="$M" '$1==m{print $2}'; }
  power() { $ORB run -m "$M" bash -c "DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/\$(id -u)/bus busctl --user call org.kde.Shutdown /Shutdown org.kde.Shutdown $1"; }
  boot() { $ORB run -m "$M" cat /proc/sys/kernel/random/boot_id /proc/1/stat | awk 'NR==1{b=$1} NR==2{print b, $22}'; }
  echo "== 7. Restart from Plasma: the machine reboots and Plasma comes back"; B=$(boot); power logoutAndReboot
  for _ in $(seq 120); do sleep 1; [ "$(state)" = running ] && [ "$(boot 2>/dev/null)" != "$B" ] && [ -n "$(title)" ] && break; done
  if [ -n "$(title)" ] && [ "$(boot)" != "$B" ]; then echo "  PASS Restart: rebooted, window back"; else echo "  FAIL Restart ($(state))"; fi
  echo "== 8. Shut Down from Plasma stops the machine"; sleep 5; power logoutAndShutdown
  for _ in $(seq 60); do [ "$(state)" = stopped ] && break; sleep 1; done
  if [ "$(state)" = stopped ]; then echo "  PASS Shut Down: machine stopped"; else echo "  FAIL Shut Down: $(state)"; fi
fi
} 2>&1 | sed -u "s|$HOME|/Users/me|g; s/ as $USER / as the user /" | tee $OUT/$M-run.txt   # no personal paths in the committed log
# Summary: any failed step (non-zero exit) or failed check fails the run
LOG=$OUT/$M-run.txt
BAD=$(grep -cE '^ *FAIL|-> exit [1-9]' "$LOG")
echo "== summary: $(grep -cE '^ *PASS' "$LOG") passed, $BAD failed (log: $LOG)"
grep -E '^ *(FAIL|SKIP)|-> exit [1-9]' "$LOG"
[ "$BAD" = 0 ]
