# shellcheck shell=bash
# Omarchy variant of prefs.sh (after pref.sh). Colors and text size are Omarchy's themes' and its own settings': left alone.
# Vars: P_FULLSCREEN P_XKB ("" = leave the layout alone, else "layout" or "layout+variant") P_AUTOSTART P_NOW P_SWITCHED
set -uo pipefail
window_env "$([ "$P_FULLSCREEN" = 1 ] && echo GNOMAC_FULLSCREEN=1 || echo GNOMAC_WINDOW=1)"
export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}
# Where Omarchy's own keyboard settings keep the choice
layout() {
  local f=~/.config/omarchy/keyboard-layouts v=
  [ "${P_XKB#*+}" = "$P_XKB" ] || v=${P_XKB#*+}
  mkdir -p "${f%/*}" && printf 'XKBLAYOUT=%s\nXKBVARIANT=%s\n' "${P_XKB%%+*}" "$v" > "$f" || return
  local s; for s in "$XDG_RUNTIME_DIR"/hypr/*/.socket.sock; do
    [ ! -S "$s" ] || { s=${s%/.socket.sock}; HYPRLAND_INSTANCE_SIGNATURE=${s##*/} timeout 5 hyprctl reload >/dev/null 2>&1; }
  done
  systemctl --user try-restart mac-keys 2>/dev/null  # its keyboard has the layout from when Gnomac connected
  return 0
}
[ -z "$P_XKB" ] || pref keyboard_match "$P_XKB" layout
autostart "$P_AUTOSTART"
echo prefs applied
