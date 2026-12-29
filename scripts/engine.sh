#!/bin/bash
# Puts the engine in target/engine: the window, Linux's virtual machine, graphics and network. Building it takes 5 GB, Homebrew
# and a recent macOS, so releases use a file made on a Mac by the engine's own engine.sh; engine.sha256 here names it and its checksum.
#   scripts/engine.sh                  that file, downloaded once
#   ENGINE=<file> scripts/engine.sh    that file, from this Mac: same checksum
#   ENGINE=<folder> scripts/engine.sh  a checkout of the branch open-base with its build: made again and taken as it is, for trying changes
set -euo pipefail
cd "$(dirname "$0")/.."
E=target/engine; mkdir -p target
if [ -d "${ENGINE:-}" ]; then
  "$ENGINE/app-bundle.sh"
  rm -rf "$E"; mkdir "$E"
  cp -Rc "$ENGINE/Gnomac Next.app/Contents/"{MacOS,Frameworks,Resources} "$E/"
  exit
fi
[ -s engine.sha256 ] || { echo "no engine.sha256: build with ENGINE=<checkout of the branch open-base>, or make a release's engine (docs/releasing.md)" >&2; exit 1; }
read -r SHA FILE < engine.sha256
[ "$(cat "$E/sha256" 2>/dev/null)" != "$SHA" ] || exit 0  # there already
if [ -z "${ENGINE:-}" ]; then
  ENGINE=target/$FILE
  curl -fsSL -o "$ENGINE" "https://github.com/sscarduzio/gnomac/releases/download/${FILE%.tar.xz}/$FILE"
fi
echo "$SHA  $ENGINE" | shasum -a 256 -c - >/dev/null || { echo "$ENGINE is not the engine that engine.sha256 names" >&2; exit 1; }
rm -rf "$E"; mkdir "$E"
tar -xf "$ENGINE" -C "$E"
echo "$SHA" > "$E/sha256"
