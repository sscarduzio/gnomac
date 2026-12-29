# shellcheck shell=bash
# Applies the Mac app's preferences inside the machine (after pref.sh); live when GNOME runs.
# Vars from the app: P_DARK P_KEYS P_LARGE_TEXT P_NOW P_SWITCHED
set -uo pipefail
export DBUS_SESSION_BUS_ADDRESS=unix:path=$XDG_RUNTIME_DIR/bus GIO_USE_VFS=local
gs() { gsettings "$@"; }
pref dark "$P_DARK" gs set org.gnome.desktop.interface color-scheme "$([ "$P_DARK" = 1 ] && echo prefer-dark || echo default)"
pref large_text "$P_LARGE_TEXT" gs set org.gnome.desktop.interface text-scaling-factor "$([ "$P_LARGE_TEXT" = 1 ] && echo 1.25 || echo 1.0)"
layout() {
  # GNOME takes only layouts that are listed, and reads the list when it starts
  sudo -n mkdir -p /etc/xkb/rules && sudo -n tee /etc/xkb/rules/evdev.xml >/dev/null <<EOF || return
<?xml version="1.0"?>
<xkbConfigRegistry version="1.1"><layoutList>
$(printf '<layout><configItem><name>%s</name><shortDescription>mac</shortDescription><description>Mac</description></configItem></layout>\n' mac_a mac_b)
</layoutList></xkbConfigRegistry>
EOF
  mac_keys /etc/xkb/rules/evdev.xml || return
  gs set org.gnome.desktop.input-sources sources "[('xkb', '$KEYS')]"
  # after a moment: of two that come at once, GNOME would go on with the one it knows
  latin || { sleep 1; gs set org.gnome.desktop.input-sources sources "[('xkb', '$KEYS'), ('xkb', 'us')]"; }
}
keyboard
echo prefs applied
