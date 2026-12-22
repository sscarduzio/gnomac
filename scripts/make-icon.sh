#!/bin/bash
# Regenerates the app icon, README banner and DMG background from the SVGs in assets/.
set -euo pipefail
cd "$(dirname "$0")/.."
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
swiftc -O -o "$T/render" scripts/render-svg.swift
"$T/render" assets/logo.svg "$T/1024.png" 1024
mkdir "$T/AppIcon.iconset"
for s in 16 32 128 256 512; do
  sips -z $s $s "$T/1024.png" --out "$T/AppIcon.iconset/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) "$T/1024.png" --out "$T/AppIcon.iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$T/AppIcon.iconset" -o assets/AppIcon.icns
cp "$T/1024.png" assets/logo.png
"$T/render" assets/logo-christmas.svg assets/logo-christmas.png 512  # the app shows it from 20 to 27 December
cp assets/logo.svg assets/logo-christmas.svg docs/
# the banner embeds logo.svg by reference, which NSImage does not follow: render it with the logo drawn in
sed "s|<image href=\"logo.svg\" x=\"60\" y=\"40\" width=\"320\" height=\"320\"/>|<g transform=\"translate(60 40) scale(0.3125)\">$(sed -n '/<defs>/,$p' assets/logo.svg | sed '$d' | tr '\n' ' ')</g>|" assets/banner.svg > "$T/banner.svg"
"$T/render" "$T/banner.svg" assets/banner.png 1600 500
! command -v magick >/dev/null || magick assets/banner.png -strip +dither -colors 256 PNG8:assets/banner.png  # a quarter of the size
"$T/render" assets/dmg-background.svg assets/dmg-background.png 1320 800
sips -s dpiWidth 144 -s dpiHeight 144 assets/dmg-background.png >/dev/null   # @2x: Finder shows it at 660x400
echo "icons written to assets/"
