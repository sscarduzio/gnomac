# shellcheck shell=bash
# Omarchy variant of prefs.sh (after pref.sh). Colors and text size are Omarchy's themes' and its own settings': left alone.
# Vars: P_KEYS P_NOW P_SWITCHED
set -uo pipefail
export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}
# Where Omarchy's own keyboard settings keep the choice
layout() {
  local f=~/.config/omarchy/keyboard-layouts
  mac_keys || return
  latin || KEYS=us,$KEYS # Hyprland's own keys go by the first; gnomac.lua starts with the second
  mkdir -p "${f%/*}" && printf 'XKBLAYOUT=%s\nXKBVARIANT=\n' "$KEYS" > "$f" || return
  # no desktop runs: it reads the file when it starts
  timeout 5 hyprctl -i 0 reload >/dev/null 2>&1 || true
}
keyboard
echo prefs applied
