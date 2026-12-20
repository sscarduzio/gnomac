#!/bin/bash
# Build dist/Gnomac.app: the Rust app (every guest asset is compiled into the binary) plus the CamBridge helper.
# Signed ad-hoc here; scripts/sign.sh re-signs with a Developer ID when one is configured (docs/releasing.md).
set -euo pipefail
cd "$(dirname "$0")/.."
NAME=Gnomac; ID=dev.gnomac; VER=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
APP=dist/$NAME.app; C=$APP/Contents; H=$C/Helpers/CamBridge.app/Contents
cargo build --release
rm -rf "$APP"; mkdir -p "$C/MacOS" "$C/Resources" "$H/MacOS"
cp target/release/gnomac "$C/MacOS/$NAME"
cp assets/AppIcon.icns "$C/Resources/"  # regenerate with: swift scripts/make-icon.swift
swiftc -O -o "$H/MacOS/CamBridge" helper/CamBridge.swift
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
plist "$ID.cambridge" CamBridge CamBridge '<key>LSUIElement</key><true/>
<key>NSCameraUsageDescription</key><string>Streams this camera into the Linux machine (GNOME camera).</string>
<key>NSMicrophoneUsageDescription</key><string>Streams this microphone into the Linux machine (GNOME microphone).</string>' > "$H/Info.plist"
plist "$ID.app" "$NAME" "$NAME" '<key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
<key>CFBundleIconFile</key><string>AppIcon</string>
<key>CFBundleURLTypes</key><array><dict><key>CFBundleURLName</key><string>Gnomac</string><key>CFBundleURLSchemes</key><array><string>gnomac</string></array></dict></array>' > "$C/Info.plist"
# Identifier-based designated requirement: macOS camera/mic permission survives rebuilds of the helper.
codesign -s - -f --identifier "$ID.cambridge" -r="designated => identifier \"$ID.cambridge\"" "$C/Helpers/CamBridge.app"
codesign -s - -f --identifier "$ID.app" "$APP"
codesign --verify --strict "$APP" && echo "built $APP ($(du -sh "$APP" | cut -f1))"
