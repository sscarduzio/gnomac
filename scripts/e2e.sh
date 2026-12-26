#!/bin/bash
# End-to-end run on a NEW machine (default gnomac-e2e; never point it at a machine you use: step 1 deletes it).
#   scripts/e2e.sh [machine]      (GNOMAC_DESKTOP=kde: KDE Plasma, default machine gnomac-kde-e2e)
#   results: target/e2e/<machine>-run.txt, screenshots in target/e2e/shots/
# Exit status: 0 only when every step and check passed and none was missing (a summary is printed last). More
# scenarios: e2e-upgrade.sh (from an older Gnomac), e2e-app.sh (the real app, two machines).
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. scripts/e2e-lib.sh
export GNOMAC_DESKTOP=${GNOMAC_DESKTOP:-gnome}
if [ "$GNOMAC_DESKTOP" = kde ]; then M=${1:-gnomac-kde-e2e}; LEAST=$((118 + CAMERA_CHECKS + BRIDGE_CHECKS)); else M=${1:-gnomac-e2e}; LEAST=$((79 + CAMERA_CHECKS + BRIDGE_CHECKS)); fi; export GNOMAC_MACHINE=$M
setup() { "$BIN" setup --extras chrome,t3code; }
again() { local o; o=$(setup) || return 1; echo "$o"; grep -q 'setup complete' <<<"$o" && ! grep -q '[0-9]/[0-9].*[^)]$' <<<"$o"; }
{
about "Gnomac e2e: $GNOMAC_DESKTOP on '$M'"
if exists; then echo "== 0. delete old '$M'"; t "$BIN" delete; fi
echo "== 1. setup from zero"; t setup || exit 1
echo "== 2. setup again"; ok "second setup: every step already done" again
echo "== 3. open the desktop"; t "$BIN" open; ok "window open" opened; sleep 8
echo "== 3b. close + reopen (session must really stop)"; t "$BIN" close; sleep 2; ok "window gone" closed; t "$BIN" open; ok "window back" opened; sleep 8
if [ "$GNOMAC_DESKTOP" = gnome ]; then
  echo "== 3c. GNOME crashes"; shell_pid() { guest 'pgrep -xo gnome-shell'; }; back() { local p; p=$(shell_pid) && [ "$p" != "$OLD" ] && opened; }
  OLD=$(shell_pid); guest "kill -KILL $OLD"; ok "it comes back by itself" within 60 back; sleep 8
fi
sky_is light light
echo "== 4. checks inside the machine"; { echo "GNOMAC_REPO='$PWD' LOCKED=$(screen_locked && echo 1)"; cat scripts/e2e-verify.sh; } | $ORB run -m "$M" bash -s; echo "  -> exit $? (checks)"
echo "== 4b. clipboard, both ways"; if [ "$GNOMAC_DESKTOP" = kde ]; then bash scripts/e2e-clip.sh "$M"; else bash scripts/e2e-clip-gnome.sh "$M"; fi
echo "== 4c. the Apps page's installs and removals"
t "$BIN" install telegram; ok "Telegram is installed" guest 'flatpak info --user org.telegram.desktop >/dev/null 2>&1'
t "$BIN" install whatsapp; ok "WhatsApp has a launcher and its icon" guest 'desktop-file-validate ~/.local/share/applications/chrome-web.whatsapp.com__-Default.desktop && [ -f ~/.local/share/icons/hicolor/scalable/apps/gnomac-whatsapp.svg ]'
runs_both() { # 10 s in the desktop; Chrome with a profile of its own, without its first-start questions. (On stdin: pkill -f would find a bash -c)
  { [ "$GNOMAC_DESKTOP" = kde ] || echo 'WD=gnome-wl'; cat <<'S'
export XDG_RUNTIME_DIR=/run/user/$(id -u) DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$(id -u)/bus
export WAYLAND_DISPLAY=${WD:-$(systemctl --user show-environment | sed -n 's/^WAYLAND_DISPLAY=//p')}
flatpak run org.telegram.desktop >/dev/null 2>&1 &
google-chrome-stable --user-data-dir=/tmp/e2e-wa --no-first-run --app=https://web.whatsapp.com/ >/dev/null 2>&1 &
sleep 10; pgrep -x Telegram >/dev/null && pgrep -f 'type=renderer.*e2e-wa|e2e-wa.*type=renderer' >/dev/null; r=$?
flatpak kill org.telegram.desktop; pkill -f user-data-dir=/tmp/e2e-wa; sleep 1; rm -rf /tmp/e2e-wa; exit $r
S
  } | $ORB run -m "$M" bash -s
}
ok "both start in the desktop" runs_both
echo "== 4d. the Mac's camera and microphone in Chrome"; t "$BIN" close; camera "$M"
echo "== 4e. their services: reconnects, the sound system restarts and hangs"; bridges "$M"; t "$BIN" open; sleep 5
t "$BIN" remove chrome; ok "removing Chrome takes WhatsApp along, not Telegram" guest '! rpm -q google-chrome-stable >/dev/null && ! ls ~/.local/share/applications | grep -q chrome && flatpak info --user org.telegram.desktop >/dev/null 2>&1'
t "$BIN" remove telegram; ok "Telegram is gone, its data stays" guest '! flatpak info --user org.telegram.desktop >/dev/null 2>&1 && [ -d ~/.var/app/org.telegram.desktop ]'
guest 'rm ~/Applications/t3code/T3-Code-arm64.AppImage'; ok "an app removed inside Linux is not shown as installed" grep -qx 'apps: ' <<<"$("$BIN" status)"
t "$BIN" setup | tail -1; ok "Repair doesn't bring it back, and clears its launcher" guest '! ls ~/Applications/t3code/*.AppImage ~/.local/share/applications/t3code* 2>/dev/null'
echo "== 5. machine restart: the desktop autostarts"; B=$(boot_id); t $ORB restart "$M"
ok "machine really restarted" within 60 rebooted_since "$B"; ok "window back by itself" within 180 opened
MDK=/opt/gnomac/mdk; mutter() { guest "rpm -q --qf '%{VERSION}-%{RELEASE}' mutter-devkit"; }
if [ "$GNOMAC_DESKTOP" = gnome ]; then
  echo "== 5b. an update whose new window viewer does not build"; NEW=$(mutter)
  guest "sudo -n dnf downgrade -y -q mutter mutter-devkit gnome-shell" | tail -3; HAVE=$(mutter)
  if [ "$NEW" = "$HAVE" ]; then skip 6 "an update of mutter: Fedora has no older one to come from"; else
    t "$BIN" setup | tail -2; guest "sudo -n cp $MDK/build.sh $MDK/build.good; echo 'exit 1' | sudo -n tee $MDK/build.sh >/dev/null"
    O=$("$BIN" update 2>&1); tail -2 <<<"$O"; ok "update says GNOME was left as it is" grep -q 'left at its version' <<<"$O"
    is "mutter was not moved" "$HAVE" "$(mutter)"; t "$BIN" close; t "$BIN" open; ok "GNOME still opens" opened
    echo "== 5c. Fedora moves mutter by itself, and the viewer does not build"
    guest "sudo -n dnf upgrade -y -q mutter mutter-devkit gnome-shell; sed -i '/^files /d' ~/.local/state/gnomac/steps"; O=$("$BIN" setup 2>&1); tail -2 <<<"$O"
    ok "setup says so" grep -q 'Everything else is set up' <<<"$O"; ok "a later step ran" guest "grep -q '^files ' ~/.local/state/gnomac/steps"
    guest "sudo -n mv $MDK/build.good $MDK/build.sh"; t "$BIN" setup | tail -2; t "$BIN" open; ok "opens once it builds" opened
    guest "sudo -n dnf downgrade -y -q mutter mutter-devkit gnome-shell" | tail -3; t "$BIN" setup | tail -2   # for the real update
  fi
fi
echo "== 6. update: a snapshot, then Fedora, Flatpak and setup"
"$BIN" snapshots | awk '/^pre-update-/{print $1}' | while read -r n; do $ORB snapshot delete "$M" "$n" </dev/null; done  # 5b's
for n in 20200101-000000 20200102-000000; do $ORB snapshot create "$M" "pre-update-$n" >/dev/null; done
t "$BIN" update | tail -4
is "the new snapshot and one older one are kept" "pre-update-20200102-000000 1" "$("$BIN" snapshots | awk '/^pre-update-2020/{o=o $1} /^pre-update-20[3-9]|^pre-update-202[1-9]/{n++} END{print o, n+0}')"
[ "$GNOMAC_DESKTOP" = kde ] || is "mutter is the newest again" "$NEW" "$(mutter)"
t "$BIN" close; t "$BIN" open; ok "the updated desktop opens" opened
echo "== 6b. what is changed inside Linux stays"; SIZE=$([ "$GNOMAC_DESKTOP" = kde ] && echo 11 || echo 1.1); linux_text $SIZE
"$BIN" set dark on; sleep 3; sky_is dark dark; "$BIN" set dark off; pick_wallpaper; ok "a wallpaper of the user's own" picked
t "$BIN" close; ok "closed" within 30 closed; t "$BIN" open; is "a text size set in Linux survives closing and opening" "light $SIZE" "$(looks)"; ok "and the wallpaper" picked; sleep 5; sky_is red own
t "$BIN" setup | tail -1; ok "Repair leaves the wallpaper alone" picked
echo "== 7. a stopped machine is left alone"; t "$BIN" stop; ok "stopped" within 30 in_state stopped
t "$BIN" close; "$BIN" set dark on; ok "status says stopped, no window" closed; sleep 3; ok "close, set and status didn't start it" in_state stopped
echo "== 7b. a preference changed while it was stopped, and the desktop starts with the machine"
$ORB start "$M"; ok "the desktop starts by itself" within 60 guest 'systemctl --user is-active -q gnomac-session'
t "$BIN" open; ok "opens" opened; is "dark is applied, the text size left alone" "dark $SIZE" "$(looks)"
"$BIN" set dark off; is "and back, live" "light $SIZE" "$(looks)"
t "$BIN" stop; ok "stopped again" within 30 in_state stopped; t "$BIN" open; ok "open starts it" opened
echo "== 8. the other desktop's setup is refused"
O=$(GNOMAC_DESKTOP=$([ "$GNOMAC_DESKTOP" = kde ] && echo gnome || echo kde) "$BIN" setup 2>&1); ok "setup refuses this machine for the other desktop" grep -q 'needs a machine of its own' <<<"$O"
if [ "$GNOMAC_DESKTOP" = kde ]; then
  echo "== 9. Restart from Plasma: the machine reboots and Plasma comes back"; sleep 5; B=$(boot_id); plasma logoutAndReboot
  ok "Restart: rebooted" within 120 rebooted_since "$B"; ok "Restart: window back" within 120 opened
  echo "== 10. Log Out ends Plasma, not the machine"; sleep 8; plasma logout; ok "Log Out: window gone" within 40 closed; sleep 5
  ok "Log Out: machine still runs" in_state running; t "$BIN" open; ok "Log Out: opens again" opened
  echo "== 11. Shut Down in Plasma's own dialog stops the machine"; sleep 8
  guest "busctl --user call org.kde.LogoutPrompt /LogoutPrompt org.kde.LogoutPrompt promptShutDown" & sleep 6
  ok "Plasma shows its dialog" guest "pgrep -f ksmserver-logout-greeter >/dev/null"
  { echo "GNOMAC_REPO='$PWD'"; echo 'set -- 28'; cat scripts/bridge-key.sh; } | $ORB run -m "$M" bash -s   # Return: Shut Down Now
  ok "Shut Down: machine stopped" within 60 in_state stopped; sleep 20; ok "Shut Down: still stopped 20 s later" in_state stopped
fi
echo "== last. status"; "$BIN" status
} 2>&1 | clean | tee $OUT/"$M"-run.txt
finish "$OUT/$M-run.txt" $LEAST
