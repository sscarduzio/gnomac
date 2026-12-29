#!/bin/bash
# Build dist/Gnomac.app: Gnomac itself (every file for Linux and the Bluetooth part in Swift are compiled into it) and the
# engine that runs Linux (scripts/engine.sh; ENGINE=<folder or file> takes it from this Mac). It needs nothing else installed.
#   scripts/bundle.sh          the app, signed ad-hoc: macOS asks again for camera and microphone after every build
#   SIGN=<identity>            signed with that identity instead; GNOMAC_REQUIRE_CERT=1 is the Gnomac certificate (releases)
#   scripts/bundle.sh build    only download and compile: what a release does before any key is in reach
set -euo pipefail
cd "$(dirname "$0")/.."
NAME=Gnomac; ID=dev.gnomac; VER=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
APP=dist/$NAME.app; C=$APP/Contents; E=target/engine
scripts/engine.sh
RUSTFLAGS="--remap-path-prefix=$HOME=/home" cargo build --locked --release  # no name of this Mac's user in the program
[ "${1:-}" != build ] || exit 0
MACOS=$(sed -n 's/^macos //p' "$E/Resources/VERSIONS")  # the oldest macOS the engine has run on: on an older one macOS says so and opens nothing
rm -rf "$APP"; mkdir -p "$C"
cp -Rc "$E"/{MacOS,Frameworks,Resources} "$C/"
cp target/release/gnomac "$C/MacOS/$NAME"
cp assets/AppIcon.icns "$C/Resources/"  # regenerate with: scripts/make-icon.sh
sed -i '' 's/Gnomac Next/Gnomac/g' "$C/Resources/Credits.html"
scripts/licences.sh > "$C/Resources/licences/gnomac-crates.txt"
cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$C/Resources/licences/rust-library.html"
echo "gnomac $VER https://github.com/sscarduzio/gnomac/tree/$(git describe --always --abbrev=40 --dirty --exclude='*')" >> "$C/Resources/VERSIONS"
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
<key>LSMinimumSystemVersion</key><string>$MACOS</string>
<key>NSHighResolutionCapable</key><true/>
$4
</dict></plist>
P
}
plist "$ID.app" "$NAME" "$NAME" '<key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
<key>CFBundleIconFile</key><string>AppIcon</string>
<key>CFBundleURLTypes</key><array><dict><key>CFBundleURLName</key><string>Gnomac</string><key>CFBundleURLSchemes</key><array><string>gnomac</string></array></dict></array>
<key>NSCameraUsageDescription</key><string>Programs in Linux can then see you, for example in a video call. The camera is on only while one of them uses it.</string>
<key>NSMicrophoneUsageDescription</key><string>Programs in Linux can then hear you, for example in a video call. The microphone is on only while one of them records.</string>
<key>NSLocalNetworkUsageDescription</key><string>Lets programs in Linux reach other devices on your network. Gnomac itself needs none of them.</string>
<key>NSBluetoothAlwaysUsageDescription</key><string>Hears your phone when you sign in to a website in Linux Chrome with a passkey on it.</string>' > "$C/Info.plist"
# Without the usage strings macOS kills the app (SIGABRT) on its first use of camera, microphone or Bluetooth.
# The Gnomac certificate: macOS ties the camera, microphone and data permissions to it, so they survive updates and no other app can
# claim them. Its key is in a keychain (login keychain here, a temporary one in CI from the GNOMAC_SIGN_P12 secret).
CERT=40a76beb10ef20e653551805455b9077487441f2  # SHA-1 of "Gnomac Self-Signed" (public; the key is the secret)
if [ -n "${GNOMAC_REQUIRE_CERT:-}" ]; then  # releases: an ad-hoc build would reset every user's permissions
  grep -qi "$CERT" <<<"$(security find-identity -p codesigning)" || { echo "error: Gnomac signing key not found and GNOMAC_REQUIRE_CERT is set" >&2; exit 1; }
  SIGN=$CERT
fi
SIGN_IDENTITY=${SIGN:--} scripts/sign.sh app
echo "built $APP ($(du -sh "$APP" | cut -f1), macOS $MACOS or newer)"
