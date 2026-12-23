#!/bin/bash
# Clipboard between the Mac and GNOME, both ways: through the patched viewer and OrbStack, no Gnomac bridge. That path
# only knows the Mac's real clipboard: it is kept in memory meanwhile and put back at the end, every type of it (the
# only data that ever reaches a disk is this test's). Needs an unlocked screen and takes the keyboard focus for about
# 30 s. Usage: scripts/e2e-clip-gnome.sh <machine>
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. scripts/e2e-lib.sh; M=$1; export GNOMAC_MACHINE=$M GNOMAC_DESKTOP=gnome
if screen_locked; then skip 2 "clipboard with GNOME: the Mac's screen is locked (GNOME draws nothing and has no focus)"; exit 0; fi
T=$(mktemp -d); mkfifo "$T/hold"
cat > "$T/pb.swift" <<'S'
import AppKit
let b = NSPasteboard.general
switch CommandLine.arguments[1] {
case "hold": // everything on the clipboard, until stdin closes
  let kept = (b.pasteboardItems ?? []).map { i in i.types.compactMap { t in i.data(forType: t).map { (t, $0) } } }
  print("held"); fflush(stdout)
  _ = FileHandle.standardInput.readDataToEndOfFile()
  b.clearContents()
  b.writeObjects(kept.map { ds in let i = NSPasteboardItem(); ds.forEach { i.setData($0.1, forType: $0.0) }; return i })
case "finder": // a Mac app comes to the front, as when someone copies there
  let f = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.finder").first!
  for _ in 0..<20 { f.activate(); RunLoop.current.run(until: Date() + 0.25); if NSWorkspace.shared.frontmostApplication == f { exit(0) } }
  exit(1)
case "set": b.clearContents(); b.setData(FileHandle.standardInput.readDataToEndOfFile(), forType: .string)
default: print(b.string(forType: .string) ?? "<empty>")
}
S
swiftc -o "$T/pb" "$T/pb.swift" || exit 1
"$T/pb" hold < "$T/hold" > "$T/held" & HOLD=$!; exec 9> "$T/hold"
trap 'exec 9>&-; wait $HOLD; rm -rf "$T"' EXIT
within 10 grep -q held "$T/held" || { echo "FAIL clipboard with GNOME: could not keep the Mac's clipboard"; exit 1; }

# not under someone's hands: it needs GNOME in front, and would take the keyboard from them
untouched() { [ $(( $(ioreg -c IOHIDSystem -d 4 | sed -n 's/.*"HIDIdleTime" = //p' | head -1) / 1000000000 )) -ge 10 ]; }
within 600 untouched || echo "the Mac is in use: GNOME may not be in front"
"$BIN" open; sleep 2
# close the overview (nothing gets focus there), then run the command on GNOME's Wayland socket
ingnome() { $ORB run -m "$M" bash -c 'export XDG_RUNTIME_DIR=/run/user/$(id -u)
  SB=$(tr "\0" "\n" < /proc/$(pgrep -xu $(id -u) gnome-shell | head -1)/environ | sed -n "s/^DBUS_SESSION_BUS_ADDRESS=//p")
  DBUS_SESSION_BUS_ADDRESS=$SB timeout 5 gdbus call --session -d org.gnome.Shell -o /org/gnome/Shell -m org.freedesktop.DBus.Properties.Set org.gnome.Shell OverviewActive "<false>" >/dev/null; sleep 1
  export WAYLAND_DISPLAY=gnome-wl; '"$1"; }
mac_is() { [ "$("$T/pb" get)" = "$1" ]; }
gnome_is() { [ "$(ingnome 'timeout 5 wl-paste -n')" = "$1" ]; }
# Copied in a Mac app, then over to GNOME. Not with GNOME in front: if the Mac's clipboard was empty when its window opened, OrbStack passes
# on nothing until the next switch to it (2.3.0, also with Gnomac 0.2.1)
"$T/pb" finder; sleep 1; printf 'Mac to GNOME: größe 漢字' | "$T/pb" set; "$BIN" open
ok "clipboard: Mac -> GNOME, Unicode" within 8 gnome_is 'Mac to GNOME: größe 漢字'
ingnome 'printf "GNOME to Mac: größe 漢字" | timeout 8 wl-copy >/dev/null 2>&1'   # offers UTF8_STRING first: once emptied the Mac's
ok "clipboard: GNOME -> Mac, Unicode (wl-copy doesn't empty the Mac's clipboard)" within 8 mac_is 'GNOME to Mac: größe 漢字'
