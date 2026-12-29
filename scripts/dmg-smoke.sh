#!/bin/bash
# Smoke-tests the built DMG as a user gets it: mounts it, checks what is in the app (scripts/app-check.sh), that the bundle version
# matches Cargo.toml (and the tag, in a release), and runs the binary's CLI once.
#   scripts/dmg-smoke.sh [dist/Gnomac-<version>.dmg]
set -euo pipefail
cd "$(dirname "$0")/.."
VER=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
DMG=${1:-dist/Gnomac-$VER.dmg}
MNT=$(mktemp -d)
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$MNT" "$DMG"
trap 'hdiutil detach -quiet "$MNT" || true; rmdir "$MNT" 2>/dev/null || true' EXIT
APP=$MNT/Gnomac.app
scripts/app-check.sh "$APP"
PV=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$APP/Contents/Info.plist")
[ "$PV" = "$VER" ] || { echo "Info.plist version $PV != Cargo.toml $VER" >&2; exit 1; }
if [[ "${GITHUB_REF_NAME:-}" == v* ]]; then [ "v$PV" = "$GITHUB_REF_NAME" ] || { echo "Info.plist $PV != tag $GITHUB_REF_NAME" >&2; exit 1; }; fi
"$APP/Contents/MacOS/Gnomac" --help >/dev/null
echo "dmg-smoke: $DMG ok (version $PV, signature valid, CLI runs)"
