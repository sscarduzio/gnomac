#!/bin/bash
# The real app and one machine that is set up and off: one icon in the Dock in every state, and what the app says and does when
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
printf 'launch_on_open=1\nupdate_check=0\nimmersive=0\n' >"$GNOMAC_SUPPORT_DIR/settings"
vars() { for v in GNOMAC_DATA GNOMAC_SUPPORT_DIR GNOMAC_SHARE GNOMAC_DESKTOP GNOMAC_MACHINE GNOMAC_BACKGROUND GNOMAC_PASTEBOARD; do printf -- '--env\n%s=%s\n' $v "${!v}"; done; }
A=(); while IFS= read -r l; do A+=("$l"); done < <(vars)
open -n -g "${A[@]}" "$APP"; sleep 1; PID=$(pgrep -nf "^$BIN"); trap 'kill $PID 2>/dev/null; "$BIN" stop' EXIT
ok "the app runs" kill -0 "$PID"
ok "it launches Linux by itself" within 60 is running
ok "one icon: the desktop's" within 10 icon "UIElement Foreground"
ok "Linux answers" within 60 inside true
within 60 says '== result: Ok'; B=$(inside cat /proc/sys/kernel/random/boot_id)
inside sudo systemctl reboot; back() { local n; n=$(inside cat /proc/sys/kernel/random/boot_id) && [ "$n" != "$B" ]; }
ok "Restart in Linux: it comes back" within 90 back
ok "still one icon" within 5 icon "UIElement Foreground"
kill -9 "$(cat "$D/pid")"
ok "window killed: the app lives and has the icon" within 5 test "$(sleep 2; kind "$PID")" = Foreground
ok "it says so" says "ended unexpectedly"; ok "and knows that Linux is off" is stopped
"$BIN" open; ok "opened again, from a terminal" is running; ok "one icon: the desktop's" within 10 icon "UIElement Foreground"
open -g "$APP"; sleep 2; ok "the app opened again: no second one" test "$(pgrep -f "^$BIN" | wc -l | tr -d ' ')" = 1
"$BIN" stop; ok "shut down" is stopped; ok "one icon: the app's" within 5 test "$(sleep 2; kind "$PID")" = Foreground
[ $BAD = 0 ] && echo "all good" || { echo "$BAD failed"; exit 1; }
