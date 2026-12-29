#!/bin/bash
# Prints the licence texts of the Rust packages inside Gnomac (bundle.sh puts them in the app, next to the engine's).
# A package without a text of its own needs one in licences/<package>.txt; objc2.txt stands for all of that project's.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo tree --locked -e normal --prefix none -f '{p}|{l}' --target aarch64-apple-darwin | sed 's/ (\*)$//' | grep -v '^gnomac ' | sort -u | while IFS='|' read -r p l; do
  n=${p%% *} v=${p#* v}
  d=$(ls -d "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"$n-$v" | head -1)
  t=$(find "$d" -maxdepth 1 -type f \( -iname 'licen[sc]e*' -o -iname 'copying*' -o -iname 'notice*' -o -iname 'unlicense*' \) | sort)
  case $n in objc2*|block2) [ -n "$t" ] || t=licences/objc2.txt ;; esac
  [ -n "$t" ] || t=licences/$n.txt
  printf '\n==== %s %s (%s)\n' "$n" "$v" "$l"
  tr '\n' '\0' <<<"$t" | xargs -0 cat
done
