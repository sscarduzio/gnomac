#!/bin/bash
# End-to-end run of Omarchy on a NEW machine (default gnomac-omarchy-e2e; never one you use: step 1 deletes it). KEEP=1: on the one there is.
#   GNOMAC_DATA, GNOMAC_SHARE: other folders than the user's, best for a test. BIN, GNOMAC_ENGINE: another Gnomac than dist/'s
#   results: target/e2e/<machine>-run.txt, pictures in target/e2e/shots/: look at them
# Exit status: 0 only when every check passed and none was missing.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. scripts/e2e-lib.sh
M=${1:-gnomac-omarchy-e2e}; export GNOMAC_DESKTOP=omarchy GNOMAC_MACHINE=$M
again() { local o; o=$("$BIN" setup) || return 1; echo "$o"; grep -q 'setup complete' <<<"$o" && ! grep -q '[0-9]/[0-9].*[^)]$' <<<"$o"; }
size() { hypr 'monitors -j' | python3 -c 'import json, sys; m = json.load(sys.stdin)[0]; print("%dx%d scale %g" % (m["width"], m["height"], m["scale"]))'; }
sized() { [ "$(size)" = "$1" ]; }
windows() { hypr 'clients -j' | python3 -c 'import json, sys; print(" ".join(sorted(c["class"] for c in json.load(sys.stdin))))'; }
shown() { grep -qw "$1" <<<"$(windows)"; }
picture() { local f="$OUT/shots/$M-$1.png"; ok "a picture of it: $f" winshot "$f"; }
# A program with unsaved work: asked to close, it asks in a window of its own; Return there is "Cancel"
unsaved() { guest 'cat > /tmp/e2e-ask.py; systemd-run --user -q --collect --unit e2e-ask python3 /tmp/e2e-ask.py' <<'E'
import gi
gi.require_version('Gtk', '3.0')
from gi.repository import Gtk
def ask(w, _):
    d = Gtk.MessageDialog(transient_for=w, modal=True, buttons=Gtk.ButtonsType.CANCEL, text='Not saved')
    d.run(); d.destroy(); return True
w = Gtk.Window(title='e2e-unsaved'); w.connect('delete-event', ask); w.add(Gtk.TextView()); w.show_all(); Gtk.main()
E
}
{
about "Gnomac e2e: Omarchy on '$M'"
if [ -z "${KEEP:-}" ] && exists; then echo "== 0. delete old '$M'"; t "$BIN" delete; fi
echo "== 1. setup"; t "$BIN" setup || exit 1
echo "== 2. setup again"; ok "second setup: every step already done" again
echo "== 3. open, close, open"; t "$BIN" open; ok "window open" opened; ok "with the desktop" within 60 desktop_up; sleep 8; picture desktop
t "$BIN" close; ok "window gone, Linux off" within 30 closed; t "$BIN" open; ok "window back" opened; ok "with the desktop" within 60 desktop_up; sleep 8
echo "== 4. checks inside the machine"; bash scripts/e2e-verify-omarchy.sh "$DATA/$M"; echo "  -> exit $? (checks)"; ok "a file the Mac makes just after Linux looked for it is there in a second" seen_soon; ok "Linux doesn't get out of the shared folder through links" contained
echo "== 5. the window's size"
for s in "1000 650" "1203 751" "700 420" "1440 900"; do
  # shellcheck disable=SC2086
  set -- $s; tell size "$s"; W="$(($1 * 2 / 8 * 8))x$(($2 * 2)) scale 2"; within 10 sized "$W"; is "Omarchy follows the window: $s points" "$W" "$(size)"
done; sleep 2; picture resized
echo "== 6. keyboard, pointer, scrolling, through the window"; pointers
guest 'seq 1 400 > /tmp/e2e-lines; systemd-run --user -q --collect --unit e2e-foot foot -a e2e-foot bash -c "read -r l; echo \"\$l\" > /tmp/e2e-typed; less /tmp/e2e-lines"'
ok "a terminal opens" within 10 shown e2e-foot; sleep 1; tell move 720 450
for k in 4 14 37 37 31 36; do tell key $k; done; sleep 2; is "typed on the Mac, read in Linux" hello "$(guest 'cat /tmp/e2e-typed')"
picture less; F1=$(shasum "$OUT/shots/$M-less.png"); for _ in 1 2 3 4 5; do tell scroll -200; sleep 0.1; done; sleep 1; picture scrolled
ok "two fingers scroll" test "$(shasum "$OUT/shots/$M-scrolled.png" | cut -c1-40)" != "${F1:0:40}"; guest 'systemctl --user stop e2e-foot'; scrolled google-chrome-stable
is "Cmd shortcuts let go of their keys: K, K, plain K, Ctrl-T" '125+ 37+ 37- 125- 125+ 37+ 37- 125- 37+ 37- 29+ 125+ 20+ 20- 29- 125-' "$(keys)"; tell key 53; sleep 1; tell key 53; sleep 1
two() { [ "$(windows | wc -w | tr -d ' ')" = "$1" ]; }; for k in 36 36; do tell chord $k 1048576; sleep 2; done; ok "Cmd-Return twice: two terminals" within 10 two 2; picture chords
for k in 13 13; do tell chord $k 1048576; sleep 1; done; ok "Cmd-W twice: both closed" within 10 two 0
echo "== 7. closing with unsaved work"
unsaved; ok "a program with unsaved text is open" within 10 shown e2e-ask.py; sleep 2; tell close
asks() { [ "$(windows)" = "e2e-ask.py e2e-ask.py" ]; }; ok "the window's red button: it asks" within 10 asks; sleep 1; picture unsaved
sleep 3; ok "Linux waits for the answer" opened; tell key 36; ok "Cancel" within 10 not asks; sleep 5; is "everything stays as it was, and it is not asked again" e2e-ask.py "$(windows)"; ok "and Linux runs" opened
guest 'systemctl --user stop e2e-ask'; tell close; ok "nothing unsaved: Linux goes off" within 30 closed; t "$BIN" open; within 60 desktop_up; sleep 5
echo "== 8. clipboard, both ways"; bash scripts/e2e-clip.sh "$M"
echo "== 9. the Mac's camera and microphone in Chrome"; camera "$M"
echo "== 10. Omarchy's own menu: Restart, Log Out, Shut Down"
oma() { guest "PATH=/usr/share/omarchy/bin:\$PATH OMARCHY_PATH=/usr/share/omarchy HYPRLAND_INSTANCE_SIGNATURE=\$(systemctl --user show-environment | sed -n s/^HYPRLAND_INSTANCE_SIGNATURE=//p) $1"; }
within 60 desktop_up; sleep 5; B=$(boot_id); P=$(guest 'pgrep -xo Hyprland'); oma "omarchy-system logout"
new() { local p; p=$(guest 'pgrep -xo Hyprland') && [ "$p" != "$P" ]; }; ok "Log Out: a new Omarchy" within 60 new; ok "Log Out: with its shell" within 60 desktop_up; is "Log Out: the same Linux" "$B" "$(boot_id)"; sleep 8
oma "omarchy-system reboot"; ok "Restart: Linux comes back by itself" within 90 rebooted_since "$B"; ok "Restart: with the desktop" within 60 desktop_up; sleep 8
oma "omarchy-system shutdown"; ok "Shut Down: machine stopped" within 60 in_state stopped; sleep 10; ok "Shut Down: still stopped 10 s later" in_state stopped
echo "== 11. update: a snapshot, then Omarchy's own"; for n in 20200101-000000 20200102-000000; do "$BIN" snapshot "pre-update-$n" >/dev/null; done; t "$BIN" update | tail -4
is "the new snapshot and one older one are kept" "pre-update-20200102-000000 1" "$("$BIN" snapshots | awk '/^pre-update-2020/{o=o $1} /^pre-update-20[3-9]|^pre-update-202[1-9]/{n++} END{print o, n+0}')"
t "$BIN" close; t "$BIN" open; ok "the updated desktop opens" within 60 desktop_up
ok "the update brought no lock screen back" guest '[ ! -e /etc/pam.d/omarchy-lock-password ]'; ok "nor greetd" guest '! systemctl is-active -q greetd'; sleep 8; picture updated
echo "== 12. what is changed inside Linux stays"
looks() { oma 'echo $(omarchy-theme-current), $(omarchy-font-current)'; }; oma 'omarchy-theme-set Nord; omarchy-font-set "Liberation Mono"' >/dev/null; is "a theme and a font of the user's own" "Nord, Liberation Mono" "$(looks)"
t "$BIN" close; ok "closed" within 30 closed; t "$BIN" open; within 60 desktop_up; sleep 8; is "they survive closing and opening" "Nord, Liberation Mono" "$(looks)"; picture nord
t "$BIN" setup | tail -1; is "Repair leaves them alone" "Nord, Liberation Mono" "$(looks)"
echo "== 13. a stopped machine is left alone, and the desktop starts with Linux"; t "$BIN" stop; ok "stopped" within 30 in_state stopped
t "$BIN" close; "$BIN" set immersive off; ok "status says stopped, no window" closed; sleep 3; ok "close, set and status didn't start it" in_state stopped
"$BIN" rename "E2E  $M"; is "renamed: commands find it by the new name" "machine: $M stopped" "$("$BIN" --machine "e2E $M" status | sed -n 's/^\(machine: [^ ]* [a-z]*\).*/\1/p')"
t "$BIN" start; ok "the desktop starts by itself" within 60 desktop_up
echo "== 14. what it is not for"
O=$(GNOMAC_DESKTOP=gnome "$BIN" setup 2>&1); ok "GNOME's setup refuses this machine" grep -q 'not Fedora' <<<"$O"
O=$("$BIN" install telegram 2>&1); ok "Gnomac's apps are refused" grep -q 'installer of its own' <<<"$O"
echo "== last. status"; "$BIN" status; t "$BIN" stop
} 2>&1 | clean | tee $OUT/"$M"-run.txt
finish "$OUT/$M-run.txt" $((107 + CAMERA_CHECKS))
