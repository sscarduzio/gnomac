#!/bin/bash
# The Mac's camera and microphone in Linux Chrome itself, on a machine that is set up with Chrome and WhatsApp: made-up picture and
# sound go in where Gnomac would send the Mac's, a page in Chrome gets them out; the desktop's question about the camera, allowed, denied and left open.
# The machine's own desktop runs, on a screen nobody sees: no window on the Mac, and never its real camera or microphone.
#   scripts/e2e-camera.sh <machine>
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. scripts/e2e-lib.sh
M=$1; [[ $M == *e2e* ]] || { echo "'$M' is not a test machine: use a name with e2e in it" >&2; exit 1; }
{
about "camera and microphone in Chrome: '$M'"
camera "$M" 2>&1
} | clean | tee "$OUT/$M-camera.txt"
finish "$OUT/$M-camera.txt" $CAMERA_CHECKS
