#!/bin/bash
# /usr/local/bin/gnomac-quit: the engine runs it when the Mac window is closed. Every window is asked to close, so programs ask about unsaved work, and
# Linux shuts down once none is left. (Omarchy's own shutdown goes on after 2 seconds, and the text is gone.)
XDG_RUNTIME_DIR=/run/user/$(id -u); export XDG_RUNTIME_DIR DBUS_SESSION_BUS_ADDRESS=unix:path=$XDG_RUNTIME_DIR/bus
h() { timeout 5 hyprctl -i 0 "$@"; }
if [ "${1:-}" != ask ]; then # answer the engine at once; a second click asks again
  h version >/dev/null || exit 1
  systemctl --user stop gnomac-quit 2>/dev/null
  exec systemd-run --user -q --collect --unit=gnomac-quit /opt/gnomac/omarchy/quit.sh ask
fi
systemctl --user stop omarchy-browser-prewarm 2>/dev/null # a browser without a window, for a faster start
# address, process, floating (as dialogs are)
windows() { local w; w=$(h clients -j) && jq -r '.[] | "\(.address) \(.pid) \(.floating)"' <<<"$w"; }
ask() { local a; while read -r a; do [ -z "$a" ] || h -q dispatch "hl.dsp.window.close({ window = \"address:$a\" })"; done; }
first=$(windows) || exit 1; last=$first
awk '{print $1}' <<<"$first" | ask
for ((i = 0; i < 300; i++)); do # a minute without a change: answered "Cancel", everything stays as it is
  now=$(windows) || exit 1
  [ -n "$now" ] || exec sudo -n systemctl poweroff
  if [ "$now" != "$last" ]; then
    i=0
    # A program with a dialog open (Open File) closes the dialog only: then it is asked again. Not when it has a new window: that is its question;
    # nor when it was its question that closed: that was "Cancel"
    for p in $(awk 'FILENAME == ARGV[1] {there[$1]; next} FILENAME == ARGV[2] {was[$1]; next} NF && !($1 in there) && $1 in was && $3 == "true" {print $2}' \
      <(echo "$now") <(echo "$first") <(echo "$last") | sort -u); do
      awk -v p="$p" 'NR == FNR {was[$1]; next} $2 == p {a = a $1 "\n"; if (!($1 in was)) new = 1} END {if (!new) printf "%s", a}' <(echo "$first") <(echo "$now") | ask
    done
    last=$now
  fi
  sleep 0.2
done
