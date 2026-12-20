#!/bin/bash
# Builds dist/Gnomac-<version>.dmg from dist/Gnomac.app (run scripts/bundle.sh first): the app, an Applications
# link and a background. Uses create-dmg (brew install create-dmg) for the Finder layout, plain hdiutil otherwise.
set -euo pipefail
cd "$(dirname "$0")/.."
VER=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
APP=dist/Gnomac.app; DMG=dist/Gnomac-$VER.dmg
[ -d "$APP" ] || { echo "no $APP: run scripts/bundle.sh" >&2; exit 1; }
rm -f "$DMG"
if command -v create-dmg >/dev/null; then
  # --skip-jenkins skips the AppleScript Finder layout on headless CI only when asked (DMG_HEADLESS=1)
  create-dmg --volname "Gnomac $VER" --volicon assets/AppIcon.icns --background assets/dmg-background.png \
    --window-size 660 400 --icon-size 112 --icon Gnomac.app 165 225 --app-drop-link 495 225 --hide-extension Gnomac.app \
    --no-internet-enable ${DMG_HEADLESS:+--skip-jenkins} "$DMG" "$APP" >/dev/null
else
  T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
  cp -R "$APP" "$T/"; ln -s /Applications "$T/Applications"
  hdiutil create -quiet -volname "Gnomac $VER" -srcfolder "$T" -fs HFS+ -format UDZO "$DMG"
fi
(cd dist && shasum -a 256 "${DMG#dist/}") | tee "$DMG.sha256"   # bare file name: shasum -c works next to the download
