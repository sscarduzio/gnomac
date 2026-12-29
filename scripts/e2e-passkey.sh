#!/bin/bash
# Phone passkeys with a made-up phone, on a test machine that is set up, has Chrome and runs, its desktop on or not. No Bluetooth, no phone, no window on the
# Mac: Linux Chrome runs in a GNOME, KWin or sway without a screen; Gnomac's own connection (src/bridge.rs, made_up_phone) carries what the phone says.
#   GNOMAC_DATA=... GNOMAC_SUPPORT_DIR=... GNOMAC_SHARE=... GNOMAC_ENGINE=... scripts/e2e-passkey.sh <machine> <gnome|kde|omarchy>
# It restarts Linux. No Gnomac may run on this machine. Not covered: the Mac's Bluetooth itself (macOS asks for it, and it takes a phone).
set -uo pipefail
: "${GNOMAC_DATA:?not on your own machines}" "${GNOMAC_SUPPORT_DIR:?}" "${GNOMAC_SHARE:?}" "${GNOMAC_ENGINE:?}"
cd "$(dirname "$0")/.." || exit 1
D=$GNOMAC_DATA/machines/$1 W=$(mktemp -d) BAD=0; export GNOMAC_MACHINE=$1 GNOMAC_DESKTOP=$2 GNOMAC_PHONE=$W KRUN_SND_MIC=tone GNOMAC_CAMERA=fake GNOMAC_BACKGROUND=1
export GNOMAC_PASTEBOARD=${GNOMAC_PASTEBOARD:-gnomac-e2e-passkey-$$}
gnomac() { "${CARGO_TARGET_DIR:-target}/debug/gnomac" "$@"; }
ok() { local what=$1; shift; if "$@"; then echo "ok   $what"; else echo "FAIL $what"; BAD=$((BAD + 1)); fi; }
is() { ok "$1 (want '$2', got '${3:0:80}')" [ "$2" = "$3" ]; }
within() { local end=$(($(date +%s) + $1)); shift; until "$@"; do [ "$(date +%s)" -lt $end ] || return 1; sleep 0.5; done; }
inside() { ssh -q -i "$D/key" -p "$(cat "$D/port")" -o BatchMode=yes -o ConnectTimeout=3 -o UserKnownHostsFile="\"$D/known_hosts\"" t@127.0.0.1 "$@"; }
phone() { inside python3 - "$@" < scripts/e2e-phone.py; }
chromelog() { inside "sed -n 's/.*\\] \\(FIDO\\|Bluetooth\\): //p' /tmp/e2e-passkey.log" | grep "$1" >/dev/null; }
not() { ! "$@"; }
state() { [ "$(tail -1 "$W/state")" = "$1" ]; }
bluez() { inside 'busctl --system --no-legend list --acquired | grep -qw org.bluez'; }
qr() { swift - "$1" <<'S'
import Foundation
import Vision
let r = VNDetectBarcodesRequest(); try VNImageRequestHandler(url: URL(fileURLWithPath: CommandLine.arguments[1])).perform([r])
for b in r.results ?? [] { print(b.payloadStringValue ?? "") }
S
}
T=$(cargo test --no-run --message-format=json 2>/dev/null | sed -n 's/.*"executable":"\([^"]*\)".*/\1/p' | tail -1); cargo build 2>/dev/null
trap 'touch "$W/end"; sleep 1; rm -rf "$W"' EXIT
inside true || { echo "FAIL Linux is not running: open it first"; exit 1; }
if [ "$2" = omarchy ]; then # its Chrome without a window must learn of the Bluetooth: started anew, at once or when its windows are closed
  inside 'sudo -n pacman -S --noconfirm --needed sway grim' >/dev/null 2>&1
  user() { inside "export XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus \$(systemctl --user show-environment | grep ^WAYLAND_DISPLAY=); $1"; }
  hidden() { user 'systemctl --user show -P MainPID omarchy-browser-prewarm'; }; anew() { local p; p=$(hidden); [ "$p" != 0 ] && [ "$p" != "$H" ]; }
  windows() { user 'hyprctl -i 0 clients -j | jq length'; }
  gnomac set passkey off; user 'systemctl --user start omarchy-browser-prewarm; sleep 3'; H=$(hidden)
  gnomac set passkey on; ok "on: the Chrome without a window is started anew" within 5 anew
  gnomac set passkey off; H=$(hidden); user 'systemd-run --user -q --collect google-chrome-stable about:blank'; within 15 eval '[ "$(windows)" -gt 0 ]'
  gnomac set passkey on; sleep 6; is "on, under an open window: it stays" "$H" "$(hidden)"
  user 'for a in $(hyprctl -i 0 clients -j | jq -r ".[].address"); do hyprctl -i 0 -q dispatch "hl.dsp.window.close({ window = \"address:$a\" })"; done'
  ok "its window closed: then it is started anew" within 15 anew
fi
gnomac set passkey off
ok "off: nobody stands in for BlueZ" not bluez
phone chrome; ok "off: Chrome doesn't offer a phone" not chromelog 'BLE adapter address'
gnomac set passkey on; ok "on: the service stands in for BlueZ" within 20 bluez
is "to all but Chrome there is no Bluetooth" "{}" "$(phone others)"
"$T" --ignored --exact bridge::tests::made_up_phone >"$W/log" 2>&1 & PHONE=$!
ok "Gnomac connects, and isn't asked to listen" within 10 state Ready
phone chrome; ok "Chrome finds the adapter" chromelog 'BLE adapter address'
ok "while Chrome asks, the Mac listens" state InUse
phone phone /tmp/e2e-qr.png; inside cat /tmp/e2e-qr.png > "$W/qr.png"; Q=$(qr "$W/qr.png")
is "Chrome shows a QR code for a phone" FIDO:/ "${Q:0:6}"
python3 -c 'import os; print("fff9" + os.urandom(20).hex())' > "$W/new"; mv "$W/new" "$W/advert"
ok "another phone's message is not taken" within 5 chromelog 'no v2 match'; ok "and Chrome still waits" not chromelog kCableV2Connecting
python3 scripts/e2e-phone.py advert "$Q" > "$W/new" && mv "$W/new" "$W/advert"
ok "the right phone's message matches the QR code" within 5 chromelog 'matches QR code'; ok "and Chrome connects to that phone" within 5 chromelog kCableV2Connecting
inside 'pkill -f user-data-dir=/tmp/e2e-passkey'; ok "Chrome gone: the Mac stops listening" within 10 state Ready
is "nothing listens on a port for it, in Linux" "" "$(inside 'sudo ss -Hlntup | grep -E "passkey|:5604"')"
is "nor on the Mac" "" "$(lsof -nP -a -p $PHONE -iTCP -sTCP:LISTEN 2>/dev/null)"
S='import socket; socket.socket(socket.AF_UNIX).connect("/run/user/1000/gnomac-passkey")'
is "another user in Linux is refused" "PermissionError: [Errno 13] Permission denied" "$(inside "sudo -u nobody python3 -c '$S' 2>&1 | tail -1")"
is "and asked for nothing else than a passkey message" 1 "$(inside "printf 'feaa%020d' 0 | python3 /opt/gnomac/passkey-sink.py mac >/dev/null; journalctl --user -u mac-passkey --since -10s -o cat | grep -c 'connection dropped'")"
ok "Gnomac is back after that" within 10 state Ready
N=$(wc -l < "$W/state"); again() { [ "$(wc -l < "$W/state")" -gt "$N" ] && state Ready; }
inside 'sudo pkill -f "^sshd-session: t"'; ok "ssh cut: it connects again" within 20 again
N=$(wc -l < "$W/state"); inside sudo systemctl reboot; sleep 5; within 60 gnomac start; ok "Linux restarted: it connects again" within 60 again
phone chrome; ok "and Chrome finds the adapter" chromelog 'BLE adapter address'; ok "and the Mac listens" state InUse
inside 'systemctl --user stop e2e-passkey; rm -rf /tmp/e2e-*'
gnomac set passkey off; ok "off again" not bluez
[ $BAD = 0 ] && echo "all good" || { echo "$BAD failed"; cat "$W/log" "$W/state"; exit 1; }
