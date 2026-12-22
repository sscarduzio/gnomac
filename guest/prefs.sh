# shellcheck shell=bash
# Applies the Mac app's preferences inside the machine (after pref.sh); live when GNOME runs (uses the session's D-Bus).
# Vars from the app: P_FULLSCREEN P_DARK P_XKB ("" = leave the layout alone) P_LARGE_TEXT P_AUTOSTART P_NOW P_SWITCHED
set -uo pipefail
# Read by the session unit (EnvironmentFile) and the patched viewer: takes effect the next time GNOME opens.
window_env "MDK_FULLSCREEN=$P_FULLSCREEN"
SH=$(pgrep -xu "$(id -u)" gnome-shell | head -1 || true)
if [ -n "$SH" ]; then
  export "$(tr '\0' '\n' < /proc/$SH/environ | grep ^DBUS_SESSION_BUS_ADDRESS=)"
  gs() { gsettings "$@"; }
else
  gs() { dbus-run-session gsettings "$@"; }
fi
pref dark "$P_DARK" gs set org.gnome.desktop.interface color-scheme "$([ "$P_DARK" = 1 ] && echo prefer-dark || echo default)"
pref large_text "$P_LARGE_TEXT" gs set org.gnome.desktop.interface text-scaling-factor "$([ "$P_LARGE_TEXT" = 1 ] && echo 1.25 || echo 1.0)"
layout() { gs set org.gnome.desktop.input-sources sources "[('xkb', '$P_XKB')]"; }
# not recorded without one: the same layout coming back is no change
[ -z "$P_XKB" ] || pref keyboard_match "$P_XKB" layout
autostart "$P_AUTOSTART"
echo prefs applied
