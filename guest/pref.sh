# shellcheck shell=bash
# Before prefs.sh and kde/prefs.sh: what Gnomac last applied in this machine, per preference. Only a value that differs
# from the record is applied, so what the user changes inside Linux stays. No record at all = a machine set up by
# Gnomac 0.2.0 or older: its Linux settings are taken as they are (setup starts a new machine with an empty record),
# but for P_SWITCHED: the preferences the user has switched in Gnomac since, maybe while the machine was stopped.
# P_NOW: the preference the user has just switched: applied in any case.
mkdir -p ~/.config/gnomac ~/.local/state/gnomac
APPLIED=~/.local/state/gnomac/prefs
ADOPT=; [ -e "$APPLIED" ] || ADOPT=1
pref() { # <name> <value> <command that applies it>
  if [ "${P_NOW:-}" != "$1" ] && grep -qxF "$1=$2" "$APPLIED" 2>/dev/null; then return; fi
  if [ -z "$ADOPT" ] || [ "${P_NOW:-}" = "$1" ] || [[ " ${P_SWITCHED:-} " == *" $1 "* ]]; then "${@:3}" || { echo "$1: not applied"; return; }; fi
  { grep -v "^$1=" "$APPLIED" 2>/dev/null; echo "$1=$2"; } > "$APPLIED.new" && mv "$APPLIED.new" "$APPLIED"
}
# The Mac's keyboard layout, P_KEYS (xkb symbols from the app; "" = leave the layout alone), as KEYS: the name for the desktop's setting.
# Two files take turns: a desktop reads one again only when the name changes. In /etc: KWin may not look into the home folder.
mac_keys() { # [another file that the desktop reads only when it starts]
  local d=/etc/xkb/symbols; KEYS=mac_a; ! [ $d/mac_a -nt $d/mac_b ] || KEYS=mac_b
  sudo -n mkdir -p $d && at_start "${1:-$d}" && sudo -n tee $d/$KEYS <<<"$P_KEYS" >/dev/null || return
  # a file that xkb refuses would leave no keyboard at all
  python3 - $KEYS <<'EOF' || { sudo -n rm $d/$KEYS; return 1; }
import ctypes, sys
x = ctypes.CDLL("libxkbcommon.so.0"); x.xkb_context_new.restype = x.xkb_keymap_new_from_names.restype = ctypes.c_void_p
names = (ctypes.c_char_p * 5)(b"evdev", None, sys.argv[1].encode())  # rules, model, layout, variant, options
sys.exit(not x.xkb_keymap_new_from_names(ctypes.c_void_p(x.xkb_context_new(0)), names, 0))
EOF
}
# Was this there before the desktop started? One that runs would not find it, and type U.S.: its layout stays until Gnomac next opens
# a desktop that has seen it
at_start() {
  local s; systemctl is-active -q desk || return 0
  s=$(systemctl show --timestamp=unix -P ActiveEnterTimestamp desk); [ "$(stat -c %W "$1")" -lt "${s#@}" ]
}
# Greek, Russian: shortcuts need Latin letters, which programs also find in a second layout
latin() { grep -q '<AC01> { \[ U00[67]' <<<"$P_KEYS"; }
keyboard() { [ -z "$P_KEYS" ] || pref keyboard_match "$(cksum <<<"$P_KEYS")" layout; } # not recorded without one: the same layout coming back is no change
