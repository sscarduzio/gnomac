#!/bin/bash
# Build dist/Gnomac.app: one binary (every guest asset and the Swift camera/mic capture are compiled into it).
# Signed with the Gnomac certificate when its key is available (ad-hoc otherwise; GNOMAC_REQUIRE_CERT=1 makes that an error);
# scripts/sign.sh re-signs with a Developer ID when one is configured (docs/releasing.md).
set -euo pipefail
cd "$(dirname "$0")/.."
NAME=Gnomac; ID=dev.gnomac; VER=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
APP=dist/$NAME.app; C=$APP/Contents
cargo build --release
rm -rf "$APP"; mkdir -p "$C/MacOS" "$C/Resources"
cp target/release/gnomac "$C/MacOS/$NAME"
cp assets/AppIcon.icns "$C/Resources/"  # regenerate with: scripts/make-icon.sh
plist() { # id name exe extra-keys
  cat <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>$1</string>
<key>CFBundleName</key><string>$2</string>
<key>CFBundleExecutable</key><string>$3</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$VER</string>
<key>CFBundleVersion</key><string>$VER</string>
<key>LSMinimumSystemVersion</key><string>14.0</string>
<key>NSHighResolutionCapable</key><true/>
$4
</dict></plist>
P
}
plist "$ID.app" "$NAME" "$NAME" '<key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
<key>CFBundleIconFile</key><string>AppIcon</string>
<key>CFBundleURLTypes</key><array><dict><key>CFBundleURLName</key><string>Gnomac</string><key>CFBundleURLSchemes</key><array><string>gnomac</string></array></dict></array>
<key>NSCameraUsageDescription</key><string>Streams the Mac camera into Linux.</string>
<key>NSMicrophoneUsageDescription</key><string>Streams the Mac microphone into Linux.</string>
<key>NSLocalNetworkUsageDescription</key><string>Reaches your Linux machine, which macOS counts as the local network: camera, microphone, clipboard and Cmd keys. This connection stays on your Mac.</string>
<key>NSBluetoothAlwaysUsageDescription</key><string>Hears your phone when you sign in to a website in Linux Chrome with a passkey on it.</string>' > "$C/Info.plist"
# Without the usage strings macOS kills the app (SIGABRT) on its first camera/mic access.
# Signed with the project's self-signed certificate when its key is in a keychain (login keychain here, a temporary
# one in CI from the GNOMAC_SIGN_P12 secret): macOS ties camera/mic/Accessibility/data grants to that certificate,
# so they survive updates and no other app can claim them. Without the key: ad-hoc, grants tied to this exact build.
CERT=40a76beb10ef20e653551805455b9077487441f2  # SHA-1 of "Gnomac Self-Signed" (public; the key is the secret)
if grep -qi "$CERT" <<<"$(security find-identity -p codesigning)"; then
  codesign -s "$CERT" -f --identifier "$ID.app" -r="designated => identifier \"$ID.app\" and certificate leaf = H\"$CERT\"" "$APP"
elif [ -n "${GNOMAC_REQUIRE_CERT:-}" ]; then  # releases: an ad-hoc build would reset every user's permissions
  echo "error: Gnomac signing key not found and GNOMAC_REQUIRE_CERT is set" >&2; exit 1
else
  echo "warning: Gnomac signing key not found, signing ad-hoc (permissions reset with every build)" >&2
  codesign -s - -f --identifier "$ID.app" "$APP"
fi
codesign --verify --strict "$APP" && echo "built $APP ($(du -sh "$APP" | cut -f1))"
