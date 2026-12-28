#!/bin/bash
# app-bundle.sh: makes "Gnomac Next.app" here, with everything it runs inside: no Homebrew, no source folder. The machine itself is not in it (app-start.sh)
# SIGN="Developer ID Application: ..." signs it for other Macs; app-check.sh tries it
cd "$(dirname "$0")" || exit 1; make >/tmp/gk-win.log 2>&1 || { tail -20 /tmp/gk-win.log; exit 1; }
set -e; A="Gnomac Next.app"; C=$A/Contents M=$A/Contents/MacOS R=$A/Contents/Resources F=$A/Contents/Frameworks B=$(brew --prefix); rm -rf "$A"; mkdir -p "$M" "$R/art" "$R/licences" "$F"
T=$(mktemp -d); mkdir $T/i.iconset; for s in 16 32 128 256 512; do for k in 1 2; do n=$((s*k)); [ $k = 1 ] && x= || x=@2x; sips -s format png -z $n $n art/icon.png --out $T/i.iconset/icon_${s}x$s$x.png >/dev/null; done; done; iconutil -c icns -o "$R/icon.icns" $T/i.iconset; rm -rf $T
own() { local l; for l in $(otool -L "$1" | awk 'NR > 1 && $1 !~ "^(/usr/lib/|/System/|@)" {print $1}'); do [ "${l%/*}" = "$l" ] || lib "$l"; install_name_tool -change "$l" "@rpath/${l##*/}" "$1"; done; } # its libraries come along, and theirs
lib() { local f=$F/${1##*/}; [ -e "$f" ] && return; cp -L "$1" "$f"; chmod 755 "$f"; install_name_tool -id "@rpath/${1##*/}" "$f"; own "$f"; }
cp -L win dep/pfx/libexec/virgl_render_server $B/bin/gvproxy "$M/"; chmod 755 "$M"/*
for x in win virgl_render_server; do own "$M/$x"; install_name_tool -add_rpath @executable_path/../Frameworks "$M/$x"; done
lib dep/pfx/lib/libvulkan_kosmickrisp.dylib; lib $B/lib/libvulkan.dylib # opened at run time, by name
sed 's|"library_path": .*|"library_path": "../Frameworks/libvulkan_kosmickrisp.dylib"|' dep/pfx/share/vulkan/icd.d/*.json > "$R/kosmickrisp.json"
cp $B/share/krunkit/KRUN_EFI.silent.fd ssh.sh "$R/"; cp app-start.sh "$R/start.sh"; cp art/hills.svg "$R/art/"
for l in libkrun:dep/libkrun/LICENSE virglrenderer:dep/virglrenderer/COPYING mesa:dep/mesa/docs/license.rst gvproxy:$B/opt/gvproxy/LICENSE krunkit:$B/opt/krunkit/LICENSE libepoxy:$B/opt/libepoxy/COPYING spirv-tools:$B/opt/spirv-tools/LICENSE vulkan-loader:$B/opt/vulkan-loader/LICENSE.txt; do cp ${l#*:} "$R/licences/${l%%:*}.txt"; done
cat > "$C/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>CFBundleExecutable</key><string>win</string><key>CFBundleIdentifier</key><string>io.github.sscarduzio.gnomac.next</string><key>CFBundleName</key><string>Gnomac Next</string><key>CFBundlePackageType</key><string>APPL</string><key>CFBundleShortVersionString</key><string>0.1</string><key>CFBundleVersion</key><string>1</string><key>CFBundleIconFile</key><string>icon</string><key>NSHighResolutionCapable</key><true/><key>LSMinimumSystemVersion</key><string>$(for f in "$M"/* "$F"/*; do otool -l "$f" | awk '/minos/ {print $2}'; done | sort -V | tail -1)</string></dict></plist>
P
sign() { codesign -f -s "${SIGN--}" ${SIGN:+-o runtime --timestamp} "$@" 2>&1 | grep -v replacing || true; }
sign "$F"/* "$M/virgl_render_server" "$M/gvproxy"; sign --entitlements hv.plist "$A"
codesign --verify --strict --deep "$A"; ! otool -L "$M"/* "$F"/* | grep -E '^\s' | grep -vE '^\s+(/usr/lib/|/System/|@rpath/)'
du -sh "$PWD/$A"
