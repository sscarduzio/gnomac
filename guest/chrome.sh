# shellcheck shell=bash
# Is Chrome open? For what needs it closed (the import) or started anew (passkeys: it looks for Bluetooth only when it starts). Piped in by the app.
# Omarchy keeps its default browser running without a window, for a faster start: nobody can quit that one, so it is stopped and started here, by its
# own unit, which asks the browser to quit. A browser with a window is the user's.
export XDG_RUNTIME_DIR=/run/user/$UID
HIDDEN=omarchy-browser-prewarm
chromes() { pgrep -xu $UID chrome; }
chrome_window() { # yes too when nobody can tell
  local w; w=$(set -o pipefail; timeout 5 hyprctl -i 0 clients -j | jq -r '.[].pid') || return 0
  grep -qxFf <(echo "${w:-none}") <<<"$(chromes)"
}
chrome_hidden() { systemctl --user is-active -q $HIDDEN && chromes >/dev/null && ! chrome_window; }
chrome_open() { chromes >/dev/null && ! chrome_hidden; }
chrome_pause() { # says so if it did. Linux may have started just now: then the hidden one is still to come, and is kept off
  if systemctl --user is-active -q $HIDDEN; then chrome_hidden || return 0; else systemctl --user cat $HIDDEN >/dev/null 2>&1 && ! chromes >/dev/null || return 0; fi
  systemctl --user mask -q --runtime --now $HIDDEN
  for _ in $(seq 50); do chromes >/dev/null || break; sleep 0.1; done; echo PAUSED
}
chrome_back() { systemctl --user unmask -q --runtime $HIDDEN; systemctl --user start $HIDDEN; }
chrome_anew() { # the hidden one, once Linux has its Bluetooth; under windows as soon as they are closed
  systemctl --user is-active -q $HIDDEN || return 0
  for _ in $(seq 40); do grep -qw org.bluez <<<"$(busctl --no-legend list --acquired)" && break; sleep 0.25; done
  if chrome_hidden; then chrome_pause >/dev/null; chrome_back; return; fi
  ! chromes >/dev/null || systemd-run --user -q --collect --expand-environment=no --unit=gnomac-chrome-anew bash -c "HIDDEN=$HIDDEN; $(declare -f chromes chrome_window chrome_hidden chrome_pause chrome_back)
    while chromes >/dev/null && chrome_window; do sleep 2; done; chrome_pause; chrome_back" || true
}
