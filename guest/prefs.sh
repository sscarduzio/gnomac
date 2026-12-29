# shellcheck shell=bash
# Applies the Mac app's preferences inside the machine (after pref.sh); live when GNOME runs.
# Vars from the app: P_DARK P_XKB ("" = leave the layout alone) P_LARGE_TEXT P_NOW P_SWITCHED
set -uo pipefail
export DBUS_SESSION_BUS_ADDRESS=unix:path=$XDG_RUNTIME_DIR/bus GIO_USE_VFS=local
gs() { gsettings "$@"; }
pref dark "$P_DARK" gs set org.gnome.desktop.interface color-scheme "$([ "$P_DARK" = 1 ] && echo prefer-dark || echo default)"
pref large_text "$P_LARGE_TEXT" gs set org.gnome.desktop.interface text-scaling-factor "$([ "$P_LARGE_TEXT" = 1 ] && echo 1.25 || echo 1.0)"
layout() { gs set org.gnome.desktop.input-sources sources "[('xkb', '$P_XKB')]"; }
# not recorded without one: the same layout coming back is no change
[ -z "$P_XKB" ] || pref keyboard_match "$P_XKB" layout
echo prefs applied
