#!/bin/bash
# engine.sh [FOLDER]: what the released Gnomac runs on, as one file: engine-COMMIT.tar.xz and .sha256, here. Uploads nothing
# Built in FOLDER (new; about 2 GB) from this commit and the sources it names. Same commit, folder and tools (VERSIONS in it): same file
cd "$(dirname "$0")" || exit 1; set -e -o pipefail; D=${1:-/private/tmp/gnomac-engine}; E=engine-$(git rev-parse --short=12 HEAD)
[ -z "$(git status --porcelain)" ] || { echo "commit first"; exit 1; }; [ ! -e "$D" ] || { echo "$D is there already: delete it or name another folder"; exit 1; }
git clone -q . "$D"; (cd "$D"; ./setup.sh build; ./app-bundle.sh)
C="$D/Gnomac Next.app/Contents"; (cd "$C"; rm Resources/icon.icns; find MacOS Frameworks Resources -exec touch -h -t 202601010000 {} +) # Gnomac has its own icon
(cd "$C"; find MacOS Frameworks Resources | LC_ALL=C sort | tar -cJf - --options xz:compression-level=9 -n --no-mac-metadata --uid 0 --gid 0 --uname '' --gname '' --format ustar -T -) > "$E.tar.xz"
shasum -a 256 "$E.tar.xz" | tee "$E.tar.xz.sha256"; ls -lh "$E.tar.xz"
[ -n "$(git branch -r --contains HEAD)" ] || echo "Push this commit before anybody gets the file: its licences promise them this source."
