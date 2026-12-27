#!/bin/bash
# Runs inside an open Omarchy machine (piped by scripts/e2e-omarchy.sh). Prints "PASS|FAIL <what>: <evidence>" lines.
unset PIPEWIRE_RUNTIME_DIR PULSE_SERVER
XDG_RUNTIME_DIR=/run/user/$(id -u); DBUS_SESSION_BUS_ADDRESS=unix:path=$XDG_RUNTIME_DIR/bus
WAYLAND_DISPLAY=$(systemctl --user show-environment | sed -n 's/^WAYLAND_DISPLAY=//p')
HYPRLAND_INSTANCE_SIGNATURE=$(systemctl --user show-environment | sed -n 's/^HYPRLAND_INSTANCE_SIGNATURE=//p')
export OMARCHY_PATH=/usr/share/omarchy XDG_RUNTIME_DIR DBUS_SESSION_BUS_ADDRESS WAYLAND_DISPLAY HYPRLAND_INSTANCE_SIGNATURE GIO_USE_VFS=local
r() { if eval "$2" >/dev/null 2>&1; then echo "PASS $1: $3"; else echo "FAIL $1: $3"; fi; }
key() { bash "$GNOMAC_REPO/scripts/bridge-key.sh" "$@"; }
prefs() { env P_FULLSCREEN=0 P_AUTOSTART=1 P_XKB="$1" bash <(cat "$GNOMAC_REPO"/guest/pref.sh "$GNOMAC_REPO"/guest/omarchy/prefs.sh) >/dev/null 2>&1; sleep 2; }
H=$(pgrep -xu "$(id -u)" Hyprland | head -1); Q=$(pgrep -xu "$(id -u)" quickshell | head -1)

r "setup marked the machine's desktop" "[ \"\$(cat ~/.config/gnomac/desktop)\" = omarchy ]" "omarchy"
r "session: Hyprland runs under gnomac-session, with Omarchy's own units" "systemctl --user is-active -q gnomac-session omarchy-hyprland omarchy-session.target graphical-session.target" "$(systemctl --user is-active gnomac-session omarchy-hyprland omarchy-session.target graphical-session.target | xargs)"
r "full screen: an app's picture goes to the Mac undrawn (window.c)" "hyprctl getoption render:direct_scanout | grep -q 'int: 1' && ! hyprctl configerrors | grep -q gnomac" "render:direct_scanout = 1"
r "session: apps started by systemd or D-Bus open inside Omarchy" "[ -n '$WAYLAND_DISPLAY' ] && [ '$WAYLAND_DISPLAY' != wayland-0 ] && hyprctl version" "WAYLAND_DISPLAY=$WAYLAND_DISPLAY"
M=$(hyprctl monitors -j | jq -r '.[0] | "\(.width)x\(.height) scale \(.scale)"')
r "screen: Retina, scale 2" "grep -q 'scale 2$' <<<'$M'" "$M"
GL=$(grep -aoiE "renderer: .*" "$XDG_RUNTIME_DIR/hypr/$HYPRLAND_INSTANCE_SIGNATURE/hyprland.log" | head -1)
r "gpu: Hyprland and Omarchy's shell draw on it" "[ -n '$H' ] && [ -n '$Q' ] && grep -q renderD128 <(ls -l /proc/$H/fd) && grep -q renderD128 <(ls -l /proc/$Q/fd) && ! tr '\0' '\n' < /proc/$H/environ | grep -q LIBGL_ALWAYS_SOFTWARE" "${GL:-renderD128 open}"
r "window helper: in Hyprland, and in nothing it starts" "sudo -n grep -q libgnomac-window /proc/$H/maps && ! grep -q libgnomac-window /proc/$Q/maps && ! systemctl --user show-environment | grep -q LD_PRELOAD" "libgnomac-window.so"
r "Omarchy's own packages are untouched" "[ -z \"\$(pacman -Qkkq hyprland aquamarine quickshell 2>/dev/null)\" ]" "pacman -Qkk"
LK=$(omarchy-shell lock lock 2>&1); sleep 1
r "no lock: it is refused, and there is no screensaver" "[ \"\$LK\" = missing-pam ] && ! omarchy-hyprland-session-locked && [ -f ~/.local/state/omarchy/indicators/stay-awake ]" "$LK"
PT=$(busctl --user status org.freedesktop.portal.Desktop 2>/dev/null | sed -n 's/^CommandLine=//p')
r "portal: Omarchy's, not OrbStack's settings-only one" "grep -q '^/usr/lib/xdg-desktop-portal' <<<'$PT' && timeout 10 busctl --user introspect org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop | grep -q portal.FileChooser" "$PT"
LG=$(systemctl --user show-environment | sed -n "s/^LANG=//p"); r "language: UTF-8 everywhere" "grep -qi utf <<<'$LG'" "$LG"
r "trust: polkit allows admin actions without a password" "pkcheck --action-id org.freedesktop.timedate1.set-timezone --process \$\$" "pkcheck yes"
NET=$(python3 -c 'import os; os.environ["GIO_USE_NETWORK_MONITOR"]="netlink"
from gi.repository import Gio; print(int(Gio.NetworkMonitor.get_default().get_connectivity()))')
r "software: apps see the network as online" "[ '$NET' = 4 ] && tr '\0' '\n' < /proc/$Q/environ | grep -q GIO_USE_NETWORK_MONITOR=netlink" "$NET (4 = full)"
SINK=$(timeout 5 pactl get-default-sink 2>/dev/null); VOL=$(timeout 5 wpctl get-volume @DEFAULT_AUDIO_SINK@ 2>/dev/null)
r "sound: the Mac's, at 100%" "grep -q orbsnd <<<'$SINK' && [ '$VOL' = 'Volume: 1.00' ]" "$SINK $VOL"
head -c 192000 /dev/zero > /tmp/og-silence.raw
r "sound: plays through PipeWire" "timeout 10 pw-cat --playback --raw --format s16 --rate 48000 --channels 1 /tmp/og-silence.raw" "pw-cat exit 0"
r "files: Downloads and Documents are the Mac's, and Mac Home" "[ \"\$(xdg-user-dir DOWNLOAD)\" = /Users/$USER/Downloads ] && [ \"\$(xdg-user-dir DOCUMENTS)\" = /Users/$USER/Documents ] && grep -q 'Mac Home' ~/.config/gtk-3.0/bookmarks" "$(xdg-user-dir DOWNLOAD)"
r "settings: Gnomac Settings launcher" "[ -f ~/.local/share/applications/gnomac-settings.desktop ]" "gnomac-settings.desktop"

# --- keys through the bridge ---
type_test() { # keys... -> what a focused terminal received
  rm -f /tmp/og-typed; foot -a og-type bash -c 'read -r l; echo "$l" > /tmp/og-typed' >/dev/null 2>&1 &
  sleep 2; key "$@" 28; sleep 1; cat /tmp/og-typed 2>/dev/null; kill %% 2>/dev/null; wait 2>/dev/null
}
prefs de+mac; T=$(type_test 21 35 42+30); r "keys: typed through the bridge, German layout" "[ '$T' = zhA ]" "KEY_Y KEY_H Shift+KEY_A -> '$T'"
prefs us+mac; T=$(type_test 21 35 42+30); r "keys: same keys after switching to US, live" "[ '$T' = yhA ]" "-> '$T'"
N=$(hyprctl clients -j | jq length); key 125+28; sleep 3; N2=$(hyprctl clients -j | jq length)
r "keys: Cmd+Return (Super) opens a terminal" "[ '$N2' = $((N + 1)) ]" "$N -> $N2 windows"
key 125+17; sleep 2; N3=$(hyprctl clients -j | jq length); r "keys: Cmd+W closes it" "[ '$N3' = '$N' ]" "$N2 -> $N3 windows"
r "keys: none held after that" "[ \"\$(timeout 3 hyprctl devices -j | jq '[.keyboards[] | select(.capsLock)] | length')\" = 0 ]" "no lock keys on"

if [ -n "${LOCKED:-}" ]; then echo "SKIP smooth: the Mac's screen is locked, Omarchy draws nothing [1 checks]"; else
  echo '<body style="margin:0"><canvas id=c width=900 height=600></canvas><script>let n=0,t0=0,x=c.getContext("2d");function f(t){t0=t0||t;n++;x.fillStyle="hsl("+n+",80%,50%)";x.fillRect(0,0,900,600);t-t0<4000?requestAnimationFrame(f):document.title="FPS "+Math.round(1000*(n-1)/(t-t0))}setTimeout(()=>requestAnimationFrame(f),2000)</script>' > /tmp/og-raf.html
  google-chrome-stable --user-data-dir=/tmp/og-chrome --no-first-run --no-default-browser-check --remote-debugging-port=9333 file:///tmp/og-raf.html >/dev/null 2>&1 &
  for _ in $(seq 25); do sleep 1; FPS=$(curl -s http://127.0.0.1:9333/json/list | sed -n 's/.*"title": "FPS \([0-9]*\)".*/\1/p' | head -1); [ -z "$FPS" ] || break; done
  r "smooth: Chrome animates at 60 frames a second" "[ '${FPS:-0}' -ge 54 ]" "${FPS:-0} fps"
  pkill -u "$(id -u)" -f 'user-data-dir=/tmp/og-chrome'; sleep 1; rm -rf /tmp/og-chrome
fi
F=$({ systemctl --user --failed --no-legend --plain; systemctl --failed --no-legend --plain; } | awk '{print $1}' | xargs); r "no service failed" "[ -z '$F' ]" "${F:-none}"
CR=$(journalctl --user -b --no-pager -o cat | grep -E "code=(dumped|killed), status=[0-9]+/(SEGV|ABRT|BUS|ILL|FPE|TRAP|SYS)|core-dump" | sort | uniq -c | head -5; ls ~/.cache/hyprland/*rash* 2>/dev/null)
r "crashes: none this boot" "[ -z \"\$CR\" ]" "${CR:-none}"
