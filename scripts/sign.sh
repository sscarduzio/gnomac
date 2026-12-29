#!/bin/bash
# Signs dist/Gnomac.app, each program in it with its own rights, and signs + notarizes the DMG. Skips (exit 0) without SIGN_IDENTITY.
#   SIGN_IDENTITY   "Developer ID Application: Name (TEAMID)" (the release workflow imports DEVELOPER_ID_CERT_P12), the SHA-1
#                   of the Gnomac certificate, or - for ad-hoc: scripts/bundle.sh gives one of these two
#   APPLE_ID, APPLE_TEAM_ID, APPLE_APP_PASSWORD   for notarytool (app-specific password from appleid.apple.com)
# scripts/sign.sh app   -> signs the app (before scripts/dmg.sh)
# scripts/sign.sh dmg   -> signs, notarizes and staples the DMG
set -euo pipefail
cd "$(dirname "$0")/.."
[ -n "${SIGN_IDENTITY:-}" ] || { echo "sign: no SIGN_IDENTITY, leaving the signature as it is"; exit 0; }
VER=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
case "$1" in
app)
  C=dist/Gnomac.app/Contents; ID=dev.gnomac.app
  how=(-o runtime --timestamp); req=()
  case $SIGN_IDENTITY in
  -) how=() ;;
  *[!0-9a-f]*) ;;
  *) how=(); req=(-r="designated => identifier \"$ID\" and certificate leaf = H\"$SIGN_IDENTITY\"") ;;
  esac
  sign() { codesign -f -s "$SIGN_IDENTITY" ${how[@]+"${how[@]}"} --prefix "$ID." "$@" 2>&1 | grep -v 'replacing existing signature' || [ "${PIPESTATUS[0]}" = 0 ]; }
  # from the inside out: the app's own signature covers the others
  sign "$C"/Frameworks/* "$C/MacOS/gvproxy" "$C/MacOS/virgl_render_server"
  sign --entitlements "$C/Resources/win.plist" "$C/MacOS/win"  # the only one that may run a virtual machine
  sign --identifier "$ID" --entitlements scripts/gnomac.entitlements ${req[@]+"${req[@]}"} dist/Gnomac.app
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
