#!/bin/bash
# The switches for the Mac's camera and microphone, seen from Chrome in Linux: off at first, on and off while Linux runs and while Chrome films. On a
# machine that is set up, with Chrome. The engine makes up a red picture and a 440 Hz tone: the Mac's own are never opened.
#   scripts/e2e-camera.sh <machine>     (GNOMAC_DESKTOP=kde or omarchy for one of those)
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. scripts/e2e-lib.sh
M=$1; export GNOMAC_MACHINE=$M GNOMAC_DESKTOP=${GNOMAC_DESKTOP:-gnome}
{
about "camera and microphone in Chrome: '$M'"
camera "$M" 2>&1
} | clean | tee "$OUT/$M-camera.txt"
finish "$OUT/$M-camera.txt" $CAMERA_CHECKS
