# shellcheck shell=bash
# Applies the Mac app's preferences inside the machine; live when GNOME runs (uses the session's D-Bus).
# Vars from the app: P_FULLSCREEN P_DARK P_XKB ("" = leave the layout alone) P_LARGE_TEXT P_AUTOSTART
set -uo pipefail
# KDE Plasma machines have their own writer
[ "$(cat ~/.config/gnomac/desktop 2>/dev/null)" != kde ] || { export P_FULLSCREEN P_DARK P_XKB P_LARGE_TEXT P_AUTOSTART; exec bash /opt/gnomac/kde/prefs.sh; }
mkdir -p ~/.config/gnomac
# Read by the session unit (EnvironmentFile) and the patched viewer: takes effect the next time GNOME opens.
printf 'MDK_FULLSCREEN=%s\n' "$P_FULLSCREEN" > ~/.config/gnomac/prefs.env
SH=$(pgrep -xu "$(id -u)" gnome-shell | head -1 || true)
if [ -n "$SH" ]; then
  export "$(tr '\0' '\n' < /proc/$SH/environ | grep ^DBUS_SESSION_BUS_ADDRESS=)"
  gs() { gsettings "$@"; }
else
  gs() { dbus-run-session gsettings "$@"; }
fi
gs set org.gnome.desktop.interface color-scheme "$([ "$P_DARK" = 1 ] && echo prefer-dark || echo default)"
gs set org.gnome.desktop.interface text-scaling-factor "$([ "$P_LARGE_TEXT" = 1 ] && echo 1.25 || echo 1.0)"
[ -z "$P_XKB" ] || gs set org.gnome.desktop.input-sources sources "[('xkb', '$P_XKB')]"
if [ "$P_AUTOSTART" = 1 ]; then systemctl --user enable -q gnomac-session; else systemctl --user disable -q gnomac-session; fi
echo prefs applied
