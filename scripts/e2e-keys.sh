#!/bin/bash
# The Mac's keyboard layouts in Linux: what macOS says every key types on 4 levels (e2e-keys.swift), against what a GTK program gets
# (e2e-keys.py); that Linux follows while it runs; and that a file xkb refuses changes nothing. The Mac's own layout stays as it is.
#   GNOMAC_DESKTOP=gnome|kde|omarchy scripts/e2e-keys.sh <machine> [LAYOUT...]     (names as in com.apple.keylayout.Finnish)
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. scripts/e2e-lib.sh
export GNOMAC_DESKTOP=${GNOMAC_DESKTOP:-gnome} GNOMAC_MACHINE=${1:?machine}; M=$1; shift; [ $# -gt 0 ] || set -- British German French US PolishPro Russian Finnish
as() { GNOMAC_LAYOUT=com.apple.keylayout.$1 "${@:2}"; }
newest() { grep -q "$1" <<<"$(guest 'cat "$(ls -t /etc/xkb/symbols/mac_* | head -1)"')"; }
{
about "Gnomac keyboard layouts: $GNOMAC_DESKTOP on '$M'"; "$BIN" stop; as Finnish "$BIN" open || exit 1; within 60 desktop_up; sleep 15
# a machine from before: no /etc/xkb when its desktop starts, and a layout of its own
own=:
case $GNOMAC_DESKTOP in
  kde) own='kwriteconfig6 --file kxkbrc --group Layout --key LayoutList fi; kwriteconfig6 --file kxkbrc --group Layout --key Use true'
    now() { guest 'busctl --user call org.kde.keyboard /Layouts org.kde.KeyboardLayouts getLayoutsList' | cut -d'"' -f2; };;
  omarchy) own="printf 'XKBLAYOUT=fi\nXKBVARIANT=\n' > ~/.config/omarchy/keyboard-layouts"
    now() { hypr 'getoption input:kb_layout' | sed -n 's/^str: //p'; };;
  *) gset set org.gnome.desktop.input-sources sources "\"[('xkb', 'fi')]\""
    now() { gset get org.gnome.desktop.input-sources sources | cut -d"'" -f4; };;
esac
guest "$own; sudo -n rm -r /etc/xkb; sed -i /^keyboard_match=/d ~/.local/state/gnomac/prefs"; "$BIN" stop; "$BIN" start; within 60 desktop_up; sleep 15
is "without /etc/xkb: the desktop has its own layout" "fi no" "$(now) $(guest '[ -e /etc/xkb ] && echo yes || echo no')"
as German "$BIN" open; sleep 5; is "the first open leaves it alone" "fi" "$(now)"
"$BIN" stop; as German "$BIN" open; within 60 desktop_up; ok "after a restart it is the Mac's" within 30 eval '[[ $(now) == mac_? ]]'
guest 'cat > /tmp/e2e-keys.py' < scripts/e2e-keys.py
for x in "$@"; do
  as "$x" "$BIN" set keyboard on; sleep 1; swift scripts/e2e-keys.swift "$x" | guest 'cat > /tmp/keys.txt'
  O=$(guest 'timeout 200 python3 /tmp/e2e-keys.py /tmp/keys.txt 2>&1'); echo "$O"
  ok "$x: every key as on the Mac" eval 'read -r a _ b _ <<<"$(tail -1 <<<"$O")"; [ "${a:-0}" -gt 150 ] && [ "$a" = "$b" ]'; ok "$x: Ctrl+A" grep -q 'works: True' <<<"$O"
done
as French "$BIN" set keyboard on; ok "French is set" newest '<AD01> { \[ U0061'
swift -e 'import Foundation; DistributedNotificationCenter.default().postNotificationName(.init("dev.gnomac.test.layout"), object: nil, userInfo: nil, deliverImmediately: true)'
ok "the Mac says its layout changed: Linux follows (Finnish)" within 15 newest '<AC10> { \[ U00F6'
B=$(guest 'cat ~/.local/state/gnomac/prefs; ls /etc/xkb/symbols | grep -v mac_; ls -t /etc/xkb/symbols/mac_* | head -1')
{ echo "P_KEYS='key <AC01> { [ oops' P_NOW=keyboard_match; layout() { mac_keys && echo SET; }"; cat guest/pref.sh; echo keyboard; } | guest 'bash -s'
is "a file that xkb refuses is not taken" "$B" "$(guest 'cat ~/.local/state/gnomac/prefs; ls /etc/xkb/symbols | grep -v mac_; ls -t /etc/xkb/symbols/mac_* | head -1')"
"$BIN" stop
} 2>&1 | tee "$OUT/$M-keys.txt"
finish "$OUT/$M-keys.txt" $((2 * $# + 6))
