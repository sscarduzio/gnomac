#!/bin/bash
# The camera's and the microphone's services in a machine that is set up: apps come and go, the Mac reconnects, the sound system restarts or
# hangs, and the desktop opens, closes and opens again after Gnomac connected. Made-up picture and sound; the desktop runs on a screen nobody sees.
#   scripts/e2e-bridges.sh <machine>
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. scripts/e2e-lib.sh
M=$1; [[ $M == *e2e* ]] || { echo "'$M' is not a test machine: use a name with e2e in it" >&2; exit 1; }
{
about "camera and microphone services: '$M'"
bridges "$M" 2>&1
} | clean | tee "$OUT/$M-bridges.txt"
finish "$OUT/$M-bridges.txt" $BRIDGE_CHECKS
