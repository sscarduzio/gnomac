#!/bin/bash
# The real app with two machines that are already set up and running: its connections follow the selected desktop, it
# never boots a machine that was shut down, and it reads the Mac's clipboard only while a Linux window is in front.
#   scripts/e2e-app.sh <GNOME machine> <KDE machine>
# Opens dist/Gnomac.app with settings of its own and a private pasteboard. macOS ties the camera, microphone and
# Accessibility permissions to the app's signature; parts without permission, or needing an unlocked screen, are SKIPped.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. scripts/e2e-lib.sh
G=$1; K=$2; [ "$G" != gnome ] && [ "$K" != gnomac-kde ] || { echo "use machines whose names are not the default ones: a forgotten name must show" >&2; exit 1; }
APP=${APP:-$PWD/dist/Gnomac.app}; GLOG=$GNOMAC_SUPPORT_DIR/gnomac.log; touch "$GLOG"
BIN=$APP/Contents/MacOS/Gnomac; export GNOMAC_PASTEBOARD=gnomac-e2e-app-$$
if pgrep -xq Gnomac; then echo "quit Gnomac first: two of them would fight over the keyboard" >&2; exit 1; fi
use() { printf 'desktop=%s\nmachine=%s\nmachine.gnome=%s\nmachine.kde=%s\ncamera=1\nmic=1\nclipboard=1\ncmd_capture=1\nimmersive=0\nupdate_check=0\n' "$1" "$2" "$G" "$K" > "$GNOMAC_SUPPORT_DIR/settings"; M=$2; }
T=$(mktemp -d); trap 'kill "$(cat "$T/pid" 2>/dev/null)" 2>/dev/null; "$T/tool" clear; rm -rf "$T"' EXIT
cat > "$T/tool.swift" <<'S'
import AppKit
let a = CommandLine.arguments, b = NSPasteboard(name: .init(ProcessInfo.processInfo.environment["GNOMAC_PASTEBOARD"]!))
switch a[1] {
case "hide": NSRunningApplication(processIdentifier: Int32(a[2])!)!.hide()
case "mode": // macOS's own shortcuts: 0 on, 2 off
  let l = dlopen("/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight", RTLD_LAZY); var m: Int32 = -1
  typealias C = @convention(c) () -> Int32; typealias G = @convention(c) (Int32, UnsafeMutablePointer<Int32>) -> Int32
  _ = unsafeBitCast(dlsym(l, "SLSGetGlobalHotKeyOperatingMode"), to: G.self)(unsafeBitCast(dlsym(l, "SLSMainConnectionID"), to: C.self)(), &m); print(m)
case "front": print(NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? "")
case "finder": NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.finder").first?.activate()
case "text": b.clearContents(); b.setString(a[2], forType: .string)
default: b.clearContents()
}
S
swiftc -o "$T/tool" "$T/tool.swift" || exit 1
# "5602 camera mic ...": the bridges with a connection to the Mac, in machine $1: the port it came to, or what a helper there dialled out for
# shellcheck disable=SC2016
ports() { $ORB run -m "$1" bash -c 'ss -Htn state established | grep -oE ":560[2-4] " | tr -d ": "; for p in $(pgrep -x mac-media); do ss -Htnp state established dport = :5610 | grep -q "pid=$p," && tr "\0" "\n" < /proc/$p/cmdline | sed -n 2p; done' 2>/dev/null | sort -u | tr '\n' ' '; }
has() { [[ " $(ports "$1")" == *" $2 "* ]]; }
none() { [ "$(in_state running "$1" && ports "$1")" = "" ]; }
lock_key() { grep "lock key: $1" <<<"$(tail -n "+$FROM" "$GLOG" | grep "lock key:" | tail -1)" >/dev/null; }  # who has Ctrl+Cmd+Q now. Pressing it is for a person: it locks the Mac
logged() { grep -q "$1" <<<"$(tail -n "+$FROM" "$GLOG")"; }
bridges() { # machine: camera and mic are connected there
  for p in "camera camera" "mic microphone"; do read -r port what <<<"$p"
    if logged "$what access denied"; then skip 1 "$what follows the selected machine: macOS has not allowed Gnomac to use it"
    else ok "$what connected to $1" within 45 has "$1" "$port"; fi; done
}
{
about "the app, with '$G' (GNOME) and '$K' (KDE)"
FROM=$(( $(wc -l < "$GLOG") + 1 ))
echo "== 0. GNOME, then KDE, then GNOME again, with machine names of one's own"
C="$GNOMAC_SUPPORT_DIR/settings"; printf 'machine=%s\nmachine.kde=%s\nupdate_check=0\n' "$G" "$K" > "$C"   # as Gnomac 0.1 wrote it, plus KDE's name
t "$BIN" setup --desktop kde | tail -2; is "KDE's machine is selected" "machine=$K" "$(grep '^machine=' "$C")"
is "GNOME's name is remembered" "machine.gnome=$G" "$(grep '^machine.gnome=' "$C")"
t "$BIN" setup --desktop gnome | tail -2; is "back to GNOME's own machine" "machine=$G" "$(grep '^machine=' "$C")"
is "the machines are still what they were" "gnome kde" "$(for m in "$G" "$K"; do $ORB run -m "$m" bash -c 'cat ~/.config/gnomac/desktop'; done | xargs)"
# with the camera and microphone on in the settings, so that opening starts their services in the machine
use gnome "$G"; "$BIN" open; ok "$G open" opened; use kde "$K"; "$BIN" open; ok "$K open" opened
echo "== 1. KDE selected"
open -n -g --env GNOMAC_SUPPORT_DIR="$GNOMAC_SUPPORT_DIR" --env GNOMAC_PASTEBOARD=$GNOMAC_PASTEBOARD "$APP"; within 10 pgrep -xq Gnomac; PID=$(pgrep -x Gnomac); echo "$PID" > "$T/pid"
ok "the app runs" test -n "$PID"; ok "clipboard connected to $K" within 20 has "$K" 5603; bridges "$K"; ok "nothing connected to $G" none "$G"
echo "== 2. GNOME selected"; use gnome "$G"; bridges "$G"; ok "nothing left connected to $K" within 20 none "$K"
echo "== 3. KDE again"; use kde "$K"; ok "clipboard back" within 45 has "$K" 5603; bridges "$K"; ok "nothing left connected to $G" within 20 none "$G"
if screen_locked; then skip 11 "the lock key, keys follow the front window, clipboard only read with Linux in front: the Mac's screen is locked"; else
  echo "== 4. the front window"; "$T/tool" finder; sleep 1; F=$("$T/tool" front)
  "$T/tool" text "copied in $$"; sleep 3; is "a Mac app is in front" com.apple.finder "$F"; ok "Ctrl+Cmd+Q is macOS's own" within 5 lock_key "macOS"
  plasma_is() { [ "$(guest 'timeout 5 wl-paste -n 2>/dev/null')" = "$1" ]; }
  ok "the Mac's copy isn't read while a Mac app is in front" not plasma_is "copied in $$"
  "$BIN" open; ok "it crosses once Plasma's window is in front" within 10 plasma_is "copied in $$"
  ok "Ctrl+Cmd+Q is Gnomac's with $K in front" within 5 lock_key "Gnomac"; echo "macOS's shortcuts with $K in front: mode $("$T/tool" mode)"
  use gnome "$G"; "$BIN" open; ok "and with $G in front" within 5 lock_key "Gnomac"; echo "macOS's shortcuts with $G in front: mode $("$T/tool" mode)"; use kde "$K"; "$BIN" open
  if logged "cmd capture: enabled"; then
    ok "keys connected to $K" within 10 has "$K" 5602
    use gnome "$G"; "$BIN" open; ok "keys follow to $G" within 15 has "$G" 5602; ok "keys left $K" within 10 not has "$K" 5602
    use kde "$K"; "$BIN" open; ok "keys back to $K" within 15 has "$K" 5602
    guest 'systemctl --user restart gnomac-session'; within 30 opened; "$BIN" open; ok "keys reconnect after Plasma restarts" within 20 has "$K" 5602
  else skip 5 "keys follow the selected machine: Gnomac has no Accessibility permission"; fi
fi
echo "== 5. Plasma's Shut Down while the app is hidden (it then looks only every 30 s)"
"$T/tool" hide "$PID"; sleep 2; plasma logoutAndShutdown; ok "stopped" within 60 in_state stopped
B=$(date +%s); while [ $(( $(date +%s) - B )) -lt 65 ]; do in_state stopped || break; sleep 5; done; ok "still stopped 65 s later" in_state stopped
echo "== 6. Log Out"; "$BIN" open; ok "opens" opened; ok "clipboard reconnects by itself" within 75 has "$K" 5603
sleep 5; plasma logout; ok "window gone" within 40 closed; sleep 35; ok "stays closed, machine still runs" closed; in_state running || echo "FAIL machine $(state) after Log Out"
ok "the app is still alive" kill -0 "$PID"
} 2>&1 | clean | tee $OUT/app-run.txt
finish $OUT/app-run.txt 36
