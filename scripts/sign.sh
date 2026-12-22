#!/bin/bash
# Developer ID signing + notarization for dist/Gnomac.app and the DMG. Skips (exit 0) when the secrets are absent.
#   SIGN_IDENTITY   "Developer ID Application: Name (TEAMID)" (the release workflow imports DEVELOPER_ID_CERT_P12)
#   APPLE_ID, APPLE_TEAM_ID, APPLE_APP_PASSWORD   for notarytool (app-specific password from appleid.apple.com)
# scripts/sign.sh app   -> signs the app (before scripts/dmg.sh)
# scripts/sign.sh dmg   -> signs, notarizes and staples the DMG
set -euo pipefail
cd "$(dirname "$0")/.."
[ -n "${SIGN_IDENTITY:-}" ] || { echo "sign: no SIGN_IDENTITY, leaving the ad-hoc signature"; exit 0; }
VER=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
case "$1" in
app)
  E=$(mktemp); trap 'rm -f "$E"' EXIT
  cat > "$E" <<'P'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>com.apple.security.device.camera</key><true/>
<key>com.apple.security.device.audio-input</key><true/>
<key>com.apple.security.device.bluetooth</key><true/>
</dict></plist>
P
  codesign -f -s "$SIGN_IDENTITY" -o runtime --timestamp --entitlements "$E" dist/Gnomac.app  # the capture runs in-process
  codesign --verify --strict --deep dist/Gnomac.app ;;
dmg)
  DMG=dist/Gnomac-$VER.dmg
  codesign -f -s "$SIGN_IDENTITY" --timestamp "$DMG"
  if [ -n "${APPLE_ID:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ] && [ -n "${APPLE_APP_PASSWORD:-}" ]; then
    xcrun notarytool submit "$DMG" --apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" --password "$APPLE_APP_PASSWORD" --wait
    xcrun stapler staple "$DMG"
  else
    echo "sign: no notarization secrets, DMG signed but not notarized"
  fi
  # after the last change to the DMG (codesign and staple both modify it): the cask uses this
  (cd dist && shasum -a 256 "${DMG#dist/}") > "$DMG.sha256" ;;
*) echo "usage: $0 app|dmg" >&2; exit 2 ;;
esac
