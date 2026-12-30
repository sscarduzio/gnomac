#!/bin/bash
# app-bundle.sh: makes "Gnomac Next.app" here, with everything it runs inside: no Homebrew, no source folder. The machine itself is not in it (app-start.sh)
# SIGN="Developer ID Application: ..." signs it for other Macs; app-check.sh tries it
cd "$(dirname "$0")" || exit 1; make >/tmp/gk-win.log 2>&1 || { tail -20 /tmp/gk-win.log; exit 1; }
set -e; A="Gnomac Next.app"; C=$A/Contents M=$A/Contents/MacOS R=$A/Contents/Resources F=$A/Contents/Frameworks B=$(brew --prefix) P=$PWD/dep/pins; rm -rf "$A"; mkdir -p "$M" "$R/art" "$R/licences" "$F"
T=$(mktemp -d); mkdir $T/i.iconset; for s in 16 32 128 256 512; do for k in 1 2; do n=$((s*k)); [ $k = 1 ] && x= || x=@2x; sips -s format png -z $n $n art/icon.png --out $T/i.iconset/icon_${s}x$s$x.png >/dev/null; done; done; iconutil -c icns -o "$R/icon.icns" $T/i.iconset; rm -rf $T
# Homebrew's libraries and the firmware are not taken from this Mac, but by checksum: pins.txt
while read -r h u n v; do [ -e "$P/$n" ] && [ "$(cat "$P/$n/pin")" = "$h" ] && continue; rm -rf "${P:?}/$n"; mkdir -p "$P/$n"
    case $u in https://ghcr.io/*) curl -fsSL -H 'Authorization: Bearer QQ==' -o "$P/$n/file" "$u";; *) curl -fsSL -o "$P/$n/file" "$u";; esac
    echo "$h  $P/$n/file" | shasum -a 256 -c - >/dev/null; case $u in https://ghcr.io/*) tar -xf "$P/$n/file" --strip-components 2 -C "$P/$n";; esac; echo "$h" > "$P/$n/pin"; done < pins.txt
own() { local l; for l in $(otool -L "$1" | awk 'NR > 1 && $1 !~ "^(/usr/lib/|/System/|@)" {print $1}'); do [ "${l%/*}" = "$l" ] || lib "$l"; install_name_tool -change "$l" "@rpath/${l##*/}" "$1"; done; } # its libraries come along, and theirs
lib() { local f=$F/${1##*/} s=$1; [ -e "$f" ] && return; case $s in "$B"/*) s=$(ls "$P"/*/lib/"${1##*/}");; esac; cp -L "$s" "$f"; chmod 755 "$f"; install_name_tool -id "@rpath/${1##*/}" "$f"; own "$f"; }
cp -L win dep/pfx/libexec/virgl_render_server dep/pfx/bin/gvproxy "$M/"; chmod 755 "$M"/*
for x in win virgl_render_server; do own "$M/$x"; install_name_tool -add_rpath @executable_path/../Frameworks "$M/$x"; done
lib dep/pfx/lib/libvulkan_kosmickrisp.dylib; lib $B/lib/libvulkan.dylib # opened at run time, by name
for x in "$F"/*; do strip -S "$x" 2>&1 | grep -v 'invalidate the code signature' || true; done # the names of the object files: folders of this Mac
x=$PWD/dep/pfx/libexec/virgl_render_server; X=$x LC_ALL=C perl -pi -e 's/\Q$ENV{X}\E/"virgl_render_server" . "\0" x (length($ENV{X}) - 19)/ge' "$F"/libvirglrenderer.*; # start.sh always says where it is
sed 's|"library_path": .*|"library_path": "../Frameworks/libvulkan_kosmickrisp.dylib"|' dep/pfx/share/vulkan/icd.d/*.json > "$R/kosmickrisp.json"
cp "$P/krunkit/file" "$R/KRUN_EFI.silent.fd"; cp ssh.sh ports.sh wall.sb "$R/"; cp app-start.sh "$R/start.sh"; cp art/hills.svg "$R/art/"
cp hv.plist "$R/win.plist" # what win may do, for whoever signs it again
cp licences/* "$R/licences/"; textutil -convert rtf -output "$R/Credits.rtf" art/Credits.html # as HTML it needs a service that the wall keeps out
# the oldest macOS all of this has run on. The files themselves would load on MACOSX_DEPLOYMENT_TARGET: lower it here once somebody has tried
OLDEST=27.0
{ echo "macos $OLDEST"; echo "source https://github.com/sscarduzio/gnomac/tree/$(git describe --always --abbrev=40 --dirty --exclude='*')"; for d in patches/*/BASE; do d=${d%/BASE}; echo "${d#*/} $(cat $d/BASE) and $d"; done; awk '{print $3, $4, $2, $1}' pins.txt
echo "built with $(RUSTUP_TOOLCHAIN=1.100.1 rustc --version), $(go version | cut -d' ' -f3), $(clang --version | head -1), SDK $(xcrun --show-sdk-version), LLVM $($B/opt/llvm/bin/llvm-config --version), meson $($B/bin/meson --version)"; } > "$R/VERSIONS"
cat > "$C/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>CFBundleExecutable</key><string>win</string><key>CFBundleIdentifier</key><string>io.github.sscarduzio.gnomac.next</string><key>CFBundleName</key><string>Gnomac Next</string><key>CFBundlePackageType</key><string>APPL</string><key>CFBundleShortVersionString</key><string>0.1</string><key>CFBundleVersion</key><string>1</string><key>NSHumanReadableCopyright</key><string>© 2026 Simone Scarduzio. GNU GPL version 2 or later.</string><key>NSMicrophoneUsageDescription</key><string>Programs in Linux can then hear you, for example in a video call. The microphone is on only while one of them records.</string><key>NSCameraUsageDescription</key><string>Programs in Linux can then see you, for example in a video call. The camera is on only while one of them uses it.</string><key>CFBundleIconFile</key><string>icon</string><key>NSHighResolutionCapable</key><true/><key>LSMinimumSystemVersion</key><string>$OLDEST</string></dict></plist>
P
sign() { codesign -f -s "${SIGN--}" ${SIGN:+-o runtime --timestamp} "$@" 2>&1 | grep -v replacing || true; }
sign "$F"/* "$M/virgl_render_server" "$M/gvproxy"; sign --entitlements hv.plist "$A"
codesign --verify --strict --deep "$A"; ! otool -L "$M"/* "$F"/* | grep -E '^\s' | grep -vE '^\s+(/usr/lib/|/System/|@rpath/)'
du -sh "$PWD/$A"
