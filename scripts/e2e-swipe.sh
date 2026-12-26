#!/bin/bash
# Two fingers on the trackpad, on a machine that is set up: Linux Chrome goes back and forward on a sideways swipe, a wide table
# scrolls instead, scrolling runs on after the fingers lift, a mouse wheel stays a wheel. No window on the Mac.
#   scripts/e2e-swipe.sh <machine>        (STOCK=1: without Gnomac's fix, to see what it is for)
# Not covered: what OrbStack makes of a real trackpad (macOS lets no program play one for it).
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. scripts/e2e-lib.sh
M=$1; [[ $M == *e2e* ]] || { echo "'$M' is not a test machine: use a name with e2e in it" >&2; exit 1; }
{
about "two fingers: '$M'${STOCK:+, without the fix}"
$ORB run -m "$M" bash -c '
  # its PipeWire would answer for the test'"'"'s: the viewer gets the camera instead of the screen
  pgrep -x gnome-shell >/dev/null && { echo "FAIL GNOME is open: close it first"; exit 1; }
  W=/tmp/e2e-swipe-build; mkdir -p $W; cd $W || exit
  rpm -q sway wlr-protocols-devel wayland-devel gcc >/dev/null || sudo -n dnf install -yq sway wlr-protocols-devel wayland-devel gcc >/dev/null 2>&1
  X=/usr/share/wlr-protocols/unstable/wlr-virtual-pointer-unstable-v1.xml
  wayland-scanner client-header $X wlr-virtual-pointer-unstable-v1-client-protocol.h && wayland-scanner private-code $X vp.c &&
  gcc -O2 -I. -o e2e-swipe "$0/scripts/e2e-swipe.c" vp.c -lwayland-client &&
  STOCK=$1 timeout 110 python3 "$0/scripts/e2e-swipe.py" $W/e2e-swipe' "$PWD" "${STOCK:-}" 2>&1
} | clean | tee "$OUT/$M-swipe${STOCK:+-stock}.txt"
finish "$OUT/$M-swipe${STOCK:+-stock}.txt" 9
