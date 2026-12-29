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
