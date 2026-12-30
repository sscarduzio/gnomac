#!/bin/bash
# End-to-end run on a NEW machine (default gnomac-e2e; never point it at a machine you use: step 1 deletes it).
#   scripts/e2e.sh [machine]      (GNOMAC_DESKTOP=kde: KDE Plasma, default machine gnomac-kde-e2e)
#   GNOMAC_DATA, GNOMAC_SHARE: other folders than the user's, best for a test. BIN, GNOMAC_ENGINE: another Gnomac than dist/'s
#   results: target/e2e/<machine>-run.txt, screenshots in target/e2e/shots/
# Exit status: 0 only when every step and check passed and none was missing (a summary is printed last). More
# scenarios: e2e-app.sh (the real app: Restart in Linux, a killed window).
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. scripts/e2e-lib.sh
export GNOMAC_DESKTOP=${GNOMAC_DESKTOP:-gnome}
if [ "$GNOMAC_DESKTOP" = kde ]; then M=${1:-gnomac-kde-e2e}; LEAST=$((95 + CAMERA_CHECKS)); else M=${1:-gnomac-e2e}; LEAST=$((98 + CAMERA_CHECKS)); fi; export GNOMAC_MACHINE=$M
setup() { "$BIN" setup --extras chrome,t3code; }
again() { local o; o=$(setup) || return 1; echo "$o"; grep -q 'setup complete' <<<"$o" && ! grep -q '[0-9]/[0-9].*[^)]$' <<<"$o"; }
{
about "Gnomac e2e: $GNOMAC_DESKTOP on '$M'"
if exists; then echo "== 0. delete old '$M'"; t "$BIN" delete; fi
echo "== 1. setup from zero"; t setup || exit 1
echo "== 2. setup again"; ok "second setup: every step already done" again
echo "== 3. open the desktop"; t "$BIN" open; ok "window open" opened; sleep 8
echo "== 3b. close + reopen (session must really stop)"; t "$BIN" close; sleep 2; ok "window gone" closed; t "$BIN" open; ok "window back" opened; ok "with the desktop" within 60 desktop_up; sleep 8
if [ "$GNOMAC_DESKTOP" = gnome ]; then
  echo "== 3c. GNOME crashes"; shell_pid() { guest 'pgrep -xo gnome-shell'; }; back() { local p; p=$(shell_pid) && [ "$p" != "$OLD" ] && opened; }
  OLD=$(shell_pid); guest "kill -KILL $OLD"; ok "it comes back by itself" within 60 back; sleep 8
fi
sky_is light light
echo "== 3d. Cmd shortcuts let go of their keys"; is "K, K, plain K, Ctrl-T: every key goes down and up in Linux" '125+ 37+ 37- 125- 125+ 37+ 37- 125- 37+ 37- 29+ 125+ 20+ 20- 29- 125-' "$(keys)"; tell key 53   # Escape: Plasma searches for a K typed on its desktop
echo "== 3e. the trackpad"; pointers; scrolled firefox; scrolled google-chrome-stable; [ "$GNOMAC_DESKTOP" = kde ] || scrolled gtk
echo "== 4. checks inside the machine"; copy_scripts
V=e2e-verify; [ "$GNOMAC_DESKTOP" = kde ] && V=$V-kde; bash scripts/$V.sh "$DATA/$M"; echo "  -> exit $? (checks)"; ok "a file the Mac makes just after Linux looked for it is there in a second" seen_soon; ok "Linux doesn't get out of the shared folder through links" contained
echo "== 4b. clipboard, both ways"; bash scripts/e2e-clip.sh "$M"
echo "== 4c. the Apps page's installs and removals"
t "$BIN" install telegram; ok "Telegram is installed" guest 'flatpak info --user org.telegram.desktop >/dev/null 2>&1'
t "$BIN" install whatsapp; ok "WhatsApp has a launcher and its icon" guest 'desktop-file-validate ~/.local/share/applications/chrome-web.whatsapp.com__-Default.desktop && [ -f ~/.local/share/icons/hicolor/scalable/apps/gnomac-whatsapp.svg ]'
runs_both() { # 10 s in the desktop; Chrome with a profile of its own, without its first-start questions. (On stdin: pkill -f would find a bash -c)
  ssh_ bash -s <<'S'
export XDG_RUNTIME_DIR=/run/user/$(id -u) DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$(id -u)/bus
export $(systemctl --user show-environment | grep ^WAYLAND_DISPLAY=)
flatpak run org.telegram.desktop >/dev/null 2>&1 &
google-chrome-stable --user-data-dir=/tmp/e2e-wa --no-first-run --app=https://web.whatsapp.com/ >/dev/null 2>&1 &
sleep 10; pgrep -x Telegram >/dev/null && pgrep -f 'type=renderer.*e2e-wa|e2e-wa.*type=renderer' >/dev/null; r=$?
flatpak kill org.telegram.desktop; pkill -f user-data-dir=/tmp/e2e-wa; sleep 1; rm -rf /tmp/e2e-wa; exit $r
S
}
ok "both start in the desktop" runs_both
echo "== 4d. the Mac's camera and microphone in Chrome"; camera "$M"
t "$BIN" remove chrome; ok "removing Chrome takes WhatsApp along, not Telegram" guest '! rpm -q google-chrome-stable >/dev/null && ! ls ~/.local/share/applications | grep -q chrome && flatpak info --user org.telegram.desktop >/dev/null 2>&1'
t "$BIN" remove telegram; ok "Telegram is gone, its data stays" guest '! flatpak info --user org.telegram.desktop >/dev/null 2>&1 && [ -d ~/.var/app/org.telegram.desktop ]'
guest 'rm ~/Applications/t3code/T3-Code-arm64.AppImage'; ok "an app removed inside Linux is not shown as installed" grep -qx 'apps: ' <<<"$("$BIN" status)"
t "$BIN" setup | tail -1; ok "Repair doesn't bring it back, and clears its launcher" guest '! ls ~/Applications/t3code/*.AppImage ~/.local/share/applications/t3code* 2>/dev/null'
echo "== 5. off and on: the desktop starts with Linux"; B=$(boot_id); t "$BIN" stop; t "$BIN" start
ok "Linux really restarted" within 60 rebooted_since "$B"; ok "the desktop is back by itself" within 60 desktop_up
B=$(boot_id); guest 'sudo systemctl reboot'; ok "Restart in Linux: it comes back, though no Gnomac is open" within 90 rebooted_since "$B"; ok "with the desktop" within 60 desktop_up
echo "== 6. update: a snapshot, then Fedora, Flatpak and setup"
for n in 20200101-000000 20200102-000000; do "$BIN" snapshot "pre-update-$n" >/dev/null; done
t "$BIN" update | tail -4
is "the new snapshot and one older one are kept" "pre-update-20200102-000000 1" "$("$BIN" snapshots | awk '/^pre-update-2020/{o=o $1} /^pre-update-20[3-9]|^pre-update-202[1-9]/{n++} END{print o, n+0}')"
t "$BIN" close; t "$BIN" open; ok "the updated desktop opens" opened
echo "== 6b. what is changed inside Linux stays"; SIZE=$([ "$GNOMAC_DESKTOP" = kde ] && echo 11 || echo 1.1); linux_text $SIZE
"$BIN" set dark on; sleep 3; sky_is dark dark; "$BIN" set dark off; pick_wallpaper; ok "a wallpaper of the user's own" picked
t "$BIN" close; ok "closed" within 30 closed; t "$BIN" open; within 60 desktop_up; is "a text size set in Linux survives closing and opening" "light $SIZE" "$(looks)"; ok "and the wallpaper" picked; sleep 5; sky_is red own
t "$BIN" setup | tail -1; ok "Repair leaves the wallpaper alone" picked
echo "== 7. a stopped machine is left alone"; t "$BIN" stop; ok "stopped" within 30 in_state stopped
t "$BIN" close; "$BIN" set dark on; ok "status says stopped, no window" closed; sleep 3; ok "close, set and status didn't start it" in_state stopped
"$BIN" rename "E2E  $M"; is "renamed: commands find it by the new name" "machine: $M stopped" "$("$BIN" --machine "e2E $M" status | sed -n 's/^\(machine: [^ ]* [a-z]*\).*/\1/p')"; ok "an empty name is refused" not "$BIN" rename ""
echo "== 7b. a preference changed while it was stopped, and the desktop starts with the machine"
t "$BIN" start; ok "the desktop starts by itself" within 60 desktop_up
t "$BIN" open; ok "opens" opened; is "dark is applied, the text size left alone" "dark $SIZE" "$(looks)"
"$BIN" set dark off; is "and back, live" "light $SIZE" "$(looks)"
t "$BIN" stop; ok "stopped again" within 30 in_state stopped; t "$BIN" open; ok "open starts it" opened
echo "== 8. the other desktop's setup is refused"
O=$(GNOMAC_DESKTOP=$([ "$GNOMAC_DESKTOP" = kde ] && echo gnome || echo kde) "$BIN" setup 2>&1); ok "setup refuses this machine for the other desktop" grep -q 'needs a machine of its own' <<<"$O"
if [ "$GNOMAC_DESKTOP" = kde ]; then
  echo "== 9. Restart from Plasma"; within 60 desktop_up; sleep 5; B=$(boot_id); plasma logoutAndReboot
  ok "Restart: Linux comes back" within 120 rebooted_since "$B"; within 60 desktop_up
  echo "== 10. Log Out ends Plasma, not the machine"; sleep 8; B=$(boot_id); P=$(guest 'pgrep -xo plasmashell'); plasma logout
  new_plasma() { local p; p=$(guest 'pgrep -xo plasmashell') && [ "$p" != "$P" ]; }; ok "Log Out: a new Plasma" within 60 new_plasma; is "Log Out: the same Linux" "$B" "$(boot_id)"
  echo "== 11. Shut Down in Plasma's own dialog stops the machine"; sleep 8
  guest "busctl --user call org.kde.LogoutPrompt /LogoutPrompt org.kde.LogoutPrompt promptShutDown" & sleep 6
  ok "Plasma shows its dialog" guest "pgrep -f ksmserver-logout-greeter >/dev/null"
  tell key 36   # Return: Shut Down Now
  ok "Shut Down: machine stopped" within 60 in_state stopped; sleep 20; ok "Shut Down: still stopped 20 s later" in_state stopped
fi
echo "== last. status"; "$BIN" status
} 2>&1 | clean | tee $OUT/"$M"-run.txt
finish "$OUT/$M-run.txt" $LEAST
