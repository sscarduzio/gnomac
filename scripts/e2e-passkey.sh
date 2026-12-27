#!/bin/bash
# Phone passkeys with a made-up phone, on a machine that is set up (GNOMAC_DESKTOP=kde or omarchy: one of those). No Bluetooth, no phone, no window on the Mac:
# Linux Chrome runs in a GNOME, KWin or sway without a screen, inside the machine; a stand-in for Gnomac "hears" the advertisement.
#   scripts/e2e-passkey.sh <machine>
# Not covered: the Mac's Bluetooth itself (macOS asks for it, and it takes a phone).
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. scripts/e2e-lib.sh
M=$1; [[ $M == *e2e* ]] || { echo "'$M' would lose data: use a name with e2e in it" >&2; exit 1; }
export GNOMAC_MACHINE=$M GNOMAC_DESKTOP=${GNOMAC_DESKTOP:-gnome}
W=$PWD/target/e2e/passkey-$M; rm -rf "$W"; mkdir -p "$W"
[ -x target/e2e/qr ] || { cat > target/e2e/qr.swift <<'S'
import Foundation
import Vision
let r = VNDetectBarcodesRequest(); try VNImageRequestHandler(url: URL(fileURLWithPath: CommandLine.arguments[1])).perform([r])
for b in r.results ?? [] { print(b.payloadStringValue ?? "") }
S
swiftc -O -o target/e2e/qr target/e2e/qr.swift; }
inside() { $ORB run -m "$M" python3 "$PWD/scripts/e2e-phone.py" "$@" 2>&1; }
chromelog() { guest "sed -n 's/.*\\] \\(FIDO\\|Bluetooth\\): //p' /tmp/e2e-passkey.log"; }
{
about "phone passkeys: '$M'"
[ "$GNOMAC_DESKTOP" != omarchy ] || guest 'command -v sway grim >/dev/null || sudo -n pacman -S --noconfirm sway grim >/dev/null 2>&1'
guest 'systemctl --user disable --now mac-passkey' >/dev/null 2>&1
is "off: nobody stands in for BlueZ" "" "$(guest 'busctl --system --no-legend list --acquired | grep -w org.bluez')"
inside chrome "$W"
ok "off: Chrome doesn't offer a phone" [ -z "$(chromelog | grep 'BLE adapter address')" ]
"$BIN" set passkey on; within 20 guest 'busctl --system --no-legend list --acquired | grep -qw org.bluez'
is "on: the service runs" active "$(guest 'systemctl --user is-active mac-passkey')"
is "to all but Chrome there is no Bluetooth" "{}" "$(inside others)"
inside mac & sleep 2     # Gnomac's place: connects with the token, notes what the machine asks for, sends what is in /tmp/e2e-adverts
is "the Mac isn't asked to listen yet" 0 "$(guest 'tail -c1 /tmp/e2e-demand')"
inside chrome "$W"
ok "Chrome finds the adapter" [ -n "$(chromelog | grep 'BLE adapter address')" ]
is "while Chrome asks, the Mac is told to listen" 1 "$(guest 'tail -c1 /tmp/e2e-demand')"
inside phone "$W/qr.png"; Q=$(target/e2e/qr "$W/qr.png")
ok "Chrome shows a QR code for a phone" [ "${Q:0:6}" = FIDO:/ ]
A=$(python3 scripts/e2e-phone.py advert "$Q"); BAD=$(python3 -c 'import os; print("fff9" + os.urandom(20).hex())')
guest "echo $BAD > /tmp/e2e-adverts"; sleep 2
ok "another phone's advertisement is not taken" [ -n "$(chromelog | grep 'no v2 match')" ]
ok "and Chrome still waits" [ -z "$(chromelog | grep kCableV2Connecting)" ]
guest "echo $A > /tmp/e2e-adverts"; sleep 3
ok "the right phone's advertisement matches the QR code" [ -n "$(chromelog | grep 'matches QR code')" ]
ok "and Chrome connects to that phone" [ -n "$(chromelog | grep kCableV2Connecting)" ]
sleep 3; guest 'pkill -f user-data-dir=/tmp/e2e-passkey'; sleep 3
is "Chrome gone: the Mac stops listening" 0 "$(guest 'tail -c1 /tmp/e2e-demand')"
guest 'echo feaa0102030405060708090a0b0c0d0e0f1011121314 > /tmp/e2e-adverts'; sleep 2
ok "anything but a passkey advertisement ends the connection" [ -n "$(guest 'journalctl --user -u mac-passkey --since -10s -o cat | grep "connection dropped"')" ]
"$BIN" set passkey off; sleep 1
is "off again" inactive "$(guest 'systemctl --user is-active mac-passkey')"
guest 'systemctl --user stop e2e-passkey 2>/dev/null; rm -rf /tmp/e2e-passkey* /tmp/e2e-adverts /tmp/e2e-demand /tmp/e2e-bus'
} 2>&1 | clean | tee "$OUT/$M-passkey.txt"
rm -rf "$W"
finish "$OUT/$M-passkey.txt" 15
