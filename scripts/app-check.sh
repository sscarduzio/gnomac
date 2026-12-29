#!/bin/bash
# Checks a built Gnomac.app: signature, each program's rights, no folder of the Mac that built it, nothing loaded from outside, licences.
#   scripts/app-check.sh [dist/Gnomac.app]
# With GNOMAC_DATA=<folder> that has a set-up machine (GNOMAC_MACHINE, GNOMAC_DESKTOP; a copy, not yours) it also runs it: a copy of
# the app that can read neither Homebrew nor the sources starts Linux, draws the desktop on the Mac's GPU, closes, and leaves nothing.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
APP=${1:-dist/Gnomac.app}; C=$APP/Contents; bad=0
is() { if "${@:2}"; then echo "ok     $1"; else echo "WRONG  $1"; bad=1; fi; }  # what, the command that shows it
none() { [ -z "$2" ] || head -20 <<<"$2"; is "$1" test -z "$2"; }  # what, what was found of it
rights() { codesign -d --entitlements - --xml "$1" 2>/dev/null | grep -o 'com.apple.security[a-z.-]*' | sort | xargs; }
programs=("$C"/MacOS/* "$C"/Frameworks/*)

is "signature" codesign --verify --strict --deep "$APP"
r=$(rights "$C/MacOS/win"); is "win may run a virtual machine; it has: $r" test "${r/com.apple.security.hypervisor/}" != "$r"
for p in Gnomac gvproxy virgl_render_server; do r=$(rights "$C/MacOS/$p"); is "$p may not; it has: ${r:-nothing}" test "${r/hypervisor/}" = "$r"; done
for k in NSCameraUsageDescription NSMicrophoneUsageDescription NSBluetoothAlwaysUsageDescription; do
  is "$k: $(plutil -extract $k raw "$C/Info.plist")" plutil -extract $k raw -o /dev/null "$C/Info.plist"; done
none "names no folder of the Mac that built it" "$(LC_ALL=C grep -raoE "(/Users/[A-Za-z0-9]|$HOME|$PWD)[^[:cntrl:]]{0,80}" "$APP" | sort -u)"
none "loads nothing from outside" "$(otool -l "${programs[@]}" | awk '$1 == "name" || $1 == "path" {print $2}' | grep '^[@/]' | grep -vE '^(/usr/lib/|/System/|@rpath/|@executable_path/|@loader_path/)' | sort -u)"
none "no links" "$(find "$APP" -type l)"
MIN=$(plutil -extract LSMinimumSystemVersion raw "$C/Info.plist"); newest=$(otool -l "${programs[@]}" | awk '/minos/ {print $2}' | sort -V | tail -1)
is "asks for macOS $MIN, its files for $newest" test "$(printf '%s\n' "$newest" "$MIN" | sort -V | tail -1)" = "$MIN"
for l in gnomac gnomac-gpl-3 gnomac-crates libkrun libkrun-crates mesa virglrenderer gvproxy gvproxy-modules libepoxy spirv-tools vulkan-loader edk2-firmware go; do
  is "licence $l" test -s "$C/Resources/licences/$l.txt"; done
is "VERSIONS names the engine's exact source" grep -qE '^source https.*/[0-9a-f]{40}$' "$C/Resources/VERSIONS"
is "VERSIONS names Gnomac's exact source" grep -qE '^gnomac .*/[0-9a-f]{40}$' "$C/Resources/VERSIONS"
[ -n "${GNOMAC_DATA:-}" ] || exit $bad

export GNOMAC_BACKGROUND=1 GNOMAC_PASTEBOARD=gnomac-app-check
T=$(cd "$(mktemp -d)" && pwd -P); trap 'rm -rf "$T"' EXIT
export GNOMAC_SHARE=$T/share GNOMAC_SUPPORT_DIR=$T/support; mkdir "$GNOMAC_SUPPORT_DIR"
cp -Rc "$APP" "$T/"; A=$T/Gnomac.app/Contents; V=$GNOMAC_DATA/machines/$GNOMAC_MACHINE
box() { (cd "$T" && sandbox-exec -p "(version 1) (allow default) (deny file-read* (subpath \"/opt/homebrew\") (subpath \"/usr/local\") (subpath \"$HOME/src\") (subpath \"$HOME/.cargo\"))" "$@"); }
none "Homebrew is unreadable" "$(box ls /opt/homebrew 2>/dev/null)"
rm -f "$V/win.log" "$V/shot.png"
is "Linux started" box "$A/MacOS/Gnomac" start
for _ in $(seq 60); do grep -q '^picture 1:' "$V/win.log" 2>/dev/null && break; sleep 1; done
is "the desktop is on the Mac's GPU" grep '^picture 1:' "$V/win.log"
sleep 8; echo shot > "$V/ctl"; sleep 2; is "picture in $V/shot.png" test -s "$V/shot.png"
pids=$(pgrep -f "$T/Gnomac.app|^./win vm/.*$V|$V/net.sock" | xargs); ps -o pid=,comm= -p "${pids// /,}"
none "has no file open from Homebrew or the sources" "$(lsof -Fn -p "${pids// /,}" 2>/dev/null | sed -n 's|^n/|/|p' | grep -E "^(/opt/homebrew|/usr/local|$HOME/src)" | sort -u)"
is "Linux shut down" box "$A/MacOS/Gnomac" close
sleep 2; none "nothing is left running" "$(pgrep -fl "$T/Gnomac.app|$V/net.sock")"
exit $bad
