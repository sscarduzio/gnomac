# shellcheck shell=bash
# Omarchy variant of prefs.sh (after pref.sh). Colors and text size are Omarchy's themes' and its own settings': left alone.
# Vars: P_XKB ("" = leave the layout alone, else "layout" or "layout+variant") P_NOW P_SWITCHED
set -uo pipefail
export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}
# Where Omarchy's own keyboard settings keep the choice
layout() {
  local f=~/.config/omarchy/keyboard-layouts v=
  [ "${P_XKB#*+}" = "$P_XKB" ] || v=${P_XKB#*+}
  mkdir -p "${f%/*}" && printf 'XKBLAYOUT=%s\nXKBVARIANT=%s\n' "${P_XKB%%+*}" "$v" > "$f" || return
  timeout 5 hyprctl -i 0 reload >/dev/null 2>&1 || true  # no desktop runs: it reads the file when it starts
}
[ -z "$P_XKB" ] || pref keyboard_match "$P_XKB" layout
echo prefs applied
