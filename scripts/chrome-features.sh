#!/bin/bash
# Does the installed Chrome know every feature that Gnomac's launchers and chrome-camera.py switch on? It ignores a name it doesn't know without a
# word, and minds upper and lower case: that is how the Mac's camera went missing up to 0.2.1. Prints the names; fails on an unknown or missing one.
#   scripts/chrome-features.sh        in the machine (e2e-verify.sh) or a container (the canary)
cd "$(dirname "$0")/.." || exit 1
names=$(cat ~/.local/share/applications/*chrome*.desktop | grep -oE -- '--enable-features=[A-Za-z0-9,]+' | cut -d= -f2 | tr , '\n' | sort -u)
flag=$(sed -n "s/.*flag = .*'\(enable-[a-z-]*\)'$/\1/p" guest/chrome-camera.py)
[ -n "$names" ] && [ -n "$flag" ] || { echo "no feature names found"; exit 1; }
for n in $names $flag; do
  grep -qaF "$n" /opt/google/chrome/chrome || { echo "Chrome doesn't know $n"; exit 1; }
  echo "$n"
done
