#!/bin/bash
# End-to-end run of Omarchy on a NEW machine (default gnomac-omarchy-e2e; never one you use: step 1 deletes it). KEEP=1: on the one there is.
# Results: target/e2e/<machine>-run.txt. Exit status: 0 only when every check passed and none was missing.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. scripts/e2e-lib.sh
M=${1:-gnomac-omarchy-e2e}; export GNOMAC_DESKTOP=omarchy GNOMAC_MACHINE=$M
again() { local o; o=$("$BIN" setup) || return 1; echo "$o"; grep -q 'setup complete' <<<"$o" && ! grep -q '[0-9]/[0-9].*[^)]$' <<<"$o"; }
oma() { guest "export HYPRLAND_INSTANCE_SIGNATURE=\$(ls -t /run/user/\$(id -u)/hypr | head -1); bash -lc '$1'"; }
{
about "Gnomac e2e: Omarchy on '$M'"
if [ -z "${KEEP:-}" ] && exists; then echo "== 0. delete old '$M'"; t "$BIN" delete; fi
echo "== 1. setup"; t "$BIN" setup || exit 1
echo "== 2. setup again"; ok "second setup: every step already done" again
echo "== 3. open, close, open"; t "$BIN" open; ok "window open" opened; sleep 5
t "$BIN" close; ok "window gone" within 20 closed; ok "the session is gone too" guest '! pgrep -xu $(id -u) Hyprland'; t "$BIN" open; ok "window back" opened; sleep 8
echo "== 3b. full screen without the Mac's Accessibility permission"
if screen_locked; then skip 1 "full screen: the Mac's screen is locked"; else
  size() { oma "hyprctl monitors" | awk 'NR==2{print $1}'; }; W=$(size); "$BIN" close; within 20 closed
  guest 'cp ~/.config/gnomac/prefs.env /tmp/prefs.env; echo GNOMAC_FULLSCREEN=1 > ~/.config/gnomac/prefs.env; systemctl --user start gnomac-session'; within 30 opened; sleep 6
  F=$(size); echo "  $W -> $F"; ok "it fills the screen" [ "${F%%x*}" -gt "${W%%x*}" ]
  "$BIN" close; within 20 closed; guest 'mv /tmp/prefs.env ~/.config/gnomac/prefs.env'; "$BIN" open; within 30 opened; sleep 8
fi
echo "== 4. checks inside the machine"; { echo "GNOMAC_REPO='$PWD' LOCKED=$(screen_locked && echo 1)"; cat scripts/e2e-verify-omarchy.sh; } | $ORB run -m "$M" bash -s
echo "== 5. clipboard, both ways"; bash scripts/e2e-clip.sh "$M"
echo "== 5b. the Mac's camera and microphone in Chrome, and their services"; t "$BIN" close; camera "$M"; bridges "$M"; t "$BIN" open; sleep 5
echo "== 6. Omarchy's own menu: Restart, Log Out, Shut Down"
B=$(boot_id); oma "omarchy-system reboot"; ok "Restart: rebooted" within 60 rebooted_since "$B"; ok "Restart: window back by itself" within 120 opened; sleep 8
oma "omarchy-system logout"; ok "Log Out: window gone" within 40 closed; sleep 5; ok "Log Out: stays closed, machine still runs" closed; t "$BIN" open; ok "Log Out: opens again" opened; sleep 8
oma "omarchy-system shutdown"; ok "Shut Down: machine stopped" within 60 in_state stopped; sleep 10; ok "Shut Down: still stopped 10 s later" in_state stopped
echo "== 7. update: a snapshot, then Omarchy's own"; t "$BIN" update | tail -4; t "$BIN" open; ok "the updated desktop opens" opened
ok "the update brought no lock screen back" guest '[ ! -e /etc/pam.d/omarchy-lock-password ]'
echo "== 8. what it is not for"
O=$(GNOMAC_DESKTOP=gnome "$BIN" setup 2>&1); ok "GNOME's setup refuses this machine" grep -q 'not Fedora' <<<"$O"
O=$("$BIN" install telegram 2>&1); ok "Gnomac's apps are refused" grep -q 'installer of its own' <<<"$O"
echo "== last. status"; "$BIN" status
} 2>&1 | clean | tee $OUT/"$M"-run.txt
finish "$OUT/$M-run.txt" 100
