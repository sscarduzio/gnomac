# shellcheck shell=bash
# KDE Plasma checks, sourced by e2e-verify.sh on KDE machines (uses its r()). Behaviour where possible: real keys
# through the bridge into a real window, prefs applied while Plasma runs. Shut Down/Restart are in e2e.sh (they
# stop the machine).
XDG_RUNTIME_DIR=/run/user/$(id -u); DBUS_SESSION_BUS_ADDRESS=unix:path=$XDG_RUNTIME_DIR/bus
export XDG_RUNTIME_DIR DBUS_SESSION_BUS_ADDRESS
KW() { WAYLAND_DISPLAY=$(systemctl --user show-environment | sed -n 's/^WAYLAND_DISPLAY=//p') XDG_CURRENT_DESKTOP=KDE "$@"; }
SUP=$(timeout 10 qdbus-qt6 org.kde.KWin /KWin org.kde.KWin.supportInformation 2>&1)
GL=$(sed -n 's/^OpenGL renderer string: //p' <<<"$SUP")
r "kwin: composites on the GPU" "grep -q 'Venus' <<<\"\$GL\"" "$GL"
r "kwin: Retina scale 2" "grep -qx 'Scale: 2' <<<\"\$SUP\"" "$(grep -E '^(Geometry|Scale|Refresh Rate):' <<<"$SUP" | tr '\n' ' ')"
r "session: Plasma runs under gnomac-session" "systemctl --user is-active -q gnomac-session && systemctl --user is-active -q plasma-kwin_wayland && systemctl --user is-active -q plasma-plasmashell" "units active"
WD=$(systemctl --user show-environment | sed -n 's/^WAYLAND_DISPLAY=//p')
r "session: apps started by systemd or D-Bus open inside Plasma" "[ -n \"\$WD\" ] && WAYLAND_DISPLAY=\$WD timeout 10 wayland-info | grep -q org_kde_plasma_shell" "WAYLAND_DISPLAY=$WD"
r "no lock, dim, blank or sleep (fixed in /etc/xdg)" "[ \"\$(kreadconfig6 --file kscreenlockerrc --group Daemon --key Autolock)\" = false ] && [ \"\$(kreadconfig6 --file powerdevilrc --group AC --group Display --key TurnOffDisplayWhenIdle)\" = false ] && [ \"\$(kreadconfig6 --file powerdevilrc --group AC --group SuspendAndShutdown --key AutoSuspendAction)\" = 0 ]" "Autolock, TurnOffDisplayWhenIdle, AutoSuspendAction"
kwriteconfig6 --file kscreenlockerrc --group Daemon --key Autolock --type bool true 2>/dev/null
r "no lock: a user setting can't turn it back on" "[ \"\$(kreadconfig6 --file kscreenlockerrc --group Daemon --key Autolock)\" = false ]" "immutable"
busctl --user call org.kde.Shutdown /Shutdown org.freedesktop.DBus.Peer Ping >/dev/null 2>&1
SD=$(busctl --user status org.kde.Shutdown 2>/dev/null | sed -n 's/^CommandLine=//p')
r "power: Shut Down / Restart go to Gnomac's stand-in" "grep -q /opt/gnomac/kde/shutdown.py <<<\"\$SD\"" "$SD"
r "secrets: KWallet off, passwordless keyring answers" "[ \"\$(kreadconfig6 --file kwalletrc --group Wallet --key Enabled)\" = false ] && timeout 10 busctl --user call org.freedesktop.secrets /org/freedesktop/secrets org.freedesktop.Secret.Service Unlock ao 1 /org/freedesktop/secrets/collection/login | grep -qF 'collection/login\" \"/\"'" "login keyring unlocks without a prompt"
PT=$(busctl --user status org.freedesktop.portal.Desktop 2>/dev/null | sed -n 's/^CommandLine=//p')
r "portal: Plasma's, not OrbStack's settings-only one" "[ \"\${PT%% --replace}\" = /usr/libexec/xdg-desktop-portal ] && timeout 10 busctl --user introspect org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop | grep -q portal.FileChooser" "$PT"
rpm -q sl >/dev/null && sudo -n dnf remove -y -q sl >/dev/null 2>&1
r "software: non-root RPM install through PackageKit (Discover's path)" "timeout 60 pkcon -y -p refresh; timeout 120 pkcon -y -p install sl; rpm -q sl" "$(id -un), no sudo"
r "files: Mac Home in Dolphin's places" "grep -q 'Mac Home' ~/.local/share/user-places.xbel" "user-places.xbel"
r "settings: Gnomac Settings launcher" "[ -f ~/.local/share/applications/gnomac-settings.desktop ]" "gnomac-settings.desktop"

# --- preferences, live ---
prefs() { env P_FULLSCREEN=0 P_AUTOSTART=1 P_DARK="$1" P_LARGE_TEXT="$2" P_XKB="$3" bash /opt/gnomac/prefs.sh; }
layout() { timeout 5 busctl --user call org.kde.keyboard /Layouts org.kde.KeyboardLayouts getLayoutsList 2>&1; }
prefs 1 1 de+mac >/dev/null 2>&1; sleep 2
SCHEME=$(timeout 10 busctl --user call org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop org.freedesktop.portal.Settings ReadOne ss org.freedesktop.appearance color-scheme 2>&1)
r "prefs: dark style, live (apps are told)" "[ \"\$SCHEME\" = 'v u 1' ]" "portal color-scheme $SCHEME"
r "prefs: large text" "kreadconfig6 --group General --key font | grep -q 'Sans,12.5,'" "$(kreadconfig6 --group General --key font)"
LAY=$(layout); r "prefs: keyboard layout de(mac), live" "grep -q '\"de\"' <<<\"\$LAY\"" "$LAY"

# --- keys through the bridge ---
keys() { python3 - "$@" <<'PY'
import os, socket, sys, time
s = socket.create_connection(('127.0.0.1', 5602), 5)
s.sendall(open(os.path.expanduser('~/.config/gnomac/bridge.token')).read().strip().encode() + b'\n')
assert s.recv(3) == b'ok\n', 'key-sink did not accept'
for a in sys.argv[1:]:                       # "29+125": hold 29, tap 125
    ks = [int(k) for k in a.split('+')]
    for k in ks: s.sendall(f'{k} 1\n'.encode()); time.sleep(.03)
    for k in reversed(ks): s.sendall(f'{k} 0\n'.encode()); time.sleep(.03)
time.sleep(.3)
PY
}
type_test() { # keys... -> what a focused terminal received
  rm -f /tmp/og-typed; KW konsole --separate --hide-menubar -e bash -c 'read -r l; echo "$l" > /tmp/og-typed' >/dev/null 2>&1 &
  sleep 4; keys "$@" 28; sleep 1; cat /tmp/og-typed 2>/dev/null; kill %% 2>/dev/null; wait 2>/dev/null
}
T=$(type_test 21 35 42+30); r "keys: typed through the bridge, German layout" "[ \"\$T\" = zhA ]" "KEY_Y KEY_H Shift+KEY_A -> '$T'"
prefs 0 0 us+mac >/dev/null 2>&1; sleep 2
T=$(type_test 21 35 42+30); r "keys: same keys after switching to US, live" "[ \"\$T\" = yhA ]" "-> '$T'"
SCHEME=$(timeout 10 busctl --user call org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop org.freedesktop.portal.Settings ReadOne ss org.freedesktop.appearance color-scheme 2>&1)
r "prefs: back to light and normal text" "[ \"\$SCHEME\" != 'v u 1' ] && kreadconfig6 --group General --key font | grep -q 'Sans,10,'" "$SCHEME"
pkill -xu "$(id -u)" dolphin; sleep 1; keys 125+18; sleep 4
r "keys: Super+E opens Dolphin" "pgrep -xu $(id -u) dolphin" "dolphin pid $(pgrep -xu "$(id -u)" dolphin | head -1)"
pkill -xu "$(id -u)" dolphin
r "crashes: none this boot" "! coredumpctl list --no-pager --no-legend 2>/dev/null | grep -q ." "$(coredumpctl list --no-pager --no-legend 2>/dev/null | awk '{print $NF, $(NF-1)}' | sort | uniq -c | tr '\n' ' ')"
