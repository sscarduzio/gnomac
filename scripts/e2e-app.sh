#!/bin/bash
# The real app and one machine that is set up and off: which of the two is in the Dock, and what the app says and does when
# Linux shuts down, restarts, or its window is killed. It opens windows, but takes nobody's keyboard.
#   GNOMAC_DATA=... GNOMAC_SUPPORT_DIR=... GNOMAC_SHARE=... scripts/e2e-app.sh <machine> <gnome|kde> <Gnomac.app>
set -uo pipefail
: "${GNOMAC_DATA:?not on your own machines}" "${GNOMAC_SUPPORT_DIR:?}" "${GNOMAC_SHARE:?}"
M=$1 APP=$3 D=$GNOMAC_DATA/machines/$1 BIN=$3/Contents/MacOS/Gnomac BAD=0
export GNOMAC_DESKTOP=$2 GNOMAC_MACHINE=$M GNOMAC_BACKGROUND=1 GNOMAC_PASTEBOARD=gnomac-e2e-app-$$
ok() { local what=$1; shift; if "$@"; then echo "ok   $what"; else echo "FAIL $what"; BAD=$((BAD + 1)); fi; }
within() { local end=$(($(date +%s) + $1)); shift; until "$@"; do [ "$(date +%s)" -lt $end ] || return 1; sleep 0.5; done; }
is() { grep -q "^machine: $M $1 " <<<"$("$BIN" status)"; }
kind() { sed -n 's/.* type="\([A-Za-z]*\)".*/\1/p' <<<"$(lsappinfo info "$1")"; } # Foreground: an icon in the Dock
icon() { [ "$(kind "$PID") $(kind "$(cat "$D/pid")")" = "$1" ]; }
inside() { ssh -q -i "$D/key" -p "$(cat "$D/port")" -o BatchMode=yes -o ConnectTimeout=3 -o UserKnownHostsFile="\"$D/known_hosts\"" t@127.0.0.1 "$@"; }
says() { grep -q "$1" <<<"$(tail -n "+$FROM" "$GNOMAC_SUPPORT_DIR/gnomac.log")"; }
mkdir -p "$GNOMAC_SUPPORT_DIR"; touch "$GNOMAC_SUPPORT_DIR/gnomac.log"; FROM=$(($(wc -l <"$GNOMAC_SUPPORT_DIR/gnomac.log") + 1))
is stopped || { echo "'$M' must be off" >&2; exit 1; }
"$BIN" set launch-on-open on; "$BIN" set update-check off; "$BIN" set immersive off
vars() { for v in GNOMAC_DATA GNOMAC_SUPPORT_DIR GNOMAC_SHARE GNOMAC_DESKTOP GNOMAC_MACHINE GNOMAC_BACKGROUND GNOMAC_PASTEBOARD; do printf -- '--env\n%s=%s\n' $v "${!v}"; done; }
A=(); while IFS= read -r l; do A+=("$l"); done < <(vars)
open -n -g "${A[@]}" "$APP"; sleep 1; PID=$(pgrep -nf "^$BIN$"); trap 'kill $PID 2>/dev/null; "$BIN" stop' EXIT
ok "the app runs" kill -0 "$PID"
ok "it launches Linux by itself" within 60 is running
ok "Linux and the app, whose window is open, are in the Dock" within 10 icon "Foreground Foreground"
ok "Linux answers" within 60 inside true
asks() { local n; n=$(grep -c "url: settings ($M)" "$GNOMAC_SUPPORT_DIR/gnomac.log"); "$@"; within 5 more "$n"; }
more() { [ "$(grep -c "url: settings ($M)" "$GNOMAC_SUPPORT_DIR/gnomac.log")" -gt "$1" ]; }
gear() { echo settings >"$D/ctl"; }
ok "Gnomac Settings in Linux opens this machine's pages" within 30 asks inside python3 /opt/gnomac/open.py settings
ok "and so does the button in the title bar" asks gear
within 60 says '== result: Ok'; B=$(inside cat /proc/sys/kernel/random/boot_id)
inside sudo systemctl reboot; back() { local n; n=$(inside cat /proc/sys/kernel/random/boot_id) && [ "$n" != "$B" ]; }
ok "Restart in Linux: it comes back" within 90 back
ok "both still in the Dock" within 5 icon "Foreground Foreground"
kill -9 "$(cat "$D/pid")"
ok "window killed: the app lives and is in the Dock" within 5 test "$(sleep 2; kind "$PID")" = Foreground
ok "it says so" says "ended unexpectedly"; ok "and knows that Linux is off" is stopped
"$BIN" open; ok "opened again, from a terminal" is running; ok "both in the Dock" within 10 icon "Foreground Foreground"
open -g "$APP"; sleep 2; ok "the app opened again: no second one" test "$(pgrep -f "^$BIN$" | wc -l | tr -d ' ')" = 1
"$BIN" stop; ok "shut down" is stopped; ok "the app stays in the Dock" within 5 test "$(sleep 2; kind "$PID")" = Foreground
kill "$PID"; within 5 eval '! kill -0 $PID 2>/dev/null'; "$BIN" open; n=$(grep -c "url: settings ($M)" "$GNOMAC_SUPPORT_DIR/gnomac.log"); within 30 test -p "$D/ctl"; gear
ok "the button starts the app when it isn't there" within 25 more "$n"; PID=$(pgrep -nf "^$BIN$"); "$BIN" stop
[ $BAD = 0 ] && echo "all good" || { echo "$BAD failed"; exit 1; }
