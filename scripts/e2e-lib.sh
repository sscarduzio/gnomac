# shellcheck shell=bash
# Shared by the e2e scripts, sourced from the repository's root. Settings live in a folder of their own: a test run
# never reads or changes the user's. Results: "PASS|FAIL|SKIP <what>" lines; `finish` counts them.
BIN=${BIN:-dist/Gnomac.app/Contents/MacOS/Gnomac}; ORB=${ORB:-/Applications/OrbStack.app/Contents/MacOS/bin/orbctl}
OUT=target/e2e; mkdir -p $OUT/shots
[ -n "${GNOMAC_SUPPORT_DIR:-}" ] || { GNOMAC_SUPPORT_DIR=$(mktemp -d); export GNOMAC_SUPPORT_DIR; }

about() { # what is being tested: a log without this proves nothing about a release
  echo "== $(date '+%F %T') $1"
  echo "commit $(git rev-parse --short HEAD)$([ -z "$(git status --porcelain)" ] || echo ' + uncommitted changes'), Gnomac $("$BIN" version), binary $(shasum -a 256 "$BIN" | cut -c1-16), OrbStack $($ORB version | head -1), macOS $(sw_vers -productVersion)"
}
ok() { local what=$1; shift; if "$@"; then echo "PASS $what"; else echo "FAIL $what"; fi; }
is() { if [ "$2" = "$3" ]; then echo "PASS $1"; else echo "FAIL $1 (want ${2:0:80}, got ${3:0:80})"; fi; }
t() { local s; s=$(date +%s); "$@"; local rc=$?; echo "  -> exit $rc in $(( $(date +%s) - s )) s"; return $rc; }
within() { local n=$1; shift; for _ in $(seq "$n"); do "$@" && return; sleep 1; done; return 1; }  # seconds, command
not() { ! "$@"; }
state() { $ORB list | awk -v m="${1:-$M}" '$1==m{print $2}'; }
in_state() { [ "$(state "${2:-$M}")" = "$1" ]; }
exists() { [ -n "$(state "${1:-$M}")" ]; }
win() { "$BIN" status | sed -n 's/^window: //p'; }  # true, false or unknown: never "no window" when nothing answered
opened() { [ "$(win)" = true ]; }
closed() { [ "$(win)" = false ]; }
boot_id() { $ORB run -m "$M" cat /proc/sys/kernel/random/boot_id /proc/1/stat 2>/dev/null | awk 'NR==1{b=$1} NR==2{print b, $22}'; }
rebooted_since() { local b; b=$(boot_id); [ -n "$b" ] && [ "$b" != "$1" ]; }
# a command in the machine with the user session's buses (and, on KDE, its Wayland socket)
guest() { $ORB run -m "$M" bash -c "export XDG_RUNTIME_DIR=/run/user/\$(id -u) DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/\$(id -u)/bus; export \$(systemctl --user show-environment | grep ^WAYLAND_DISPLAY=); $1"; }
plasma() { guest "busctl --user call org.kde.Shutdown /Shutdown org.kde.Shutdown $1"; }
screen_locked() { grep -q '"CGSSessionScreenIsLocked"=Yes' <<<"$(ioreg -n Root -d1)"; }  # not a pipe: grep -q ends ioreg early, which pipefail calls a failure
finish() { # log, the PASS lines a run has with everything SKIPped that can be: checks that silently did not run fail it
  local bad pass; bad=$(grep -cE '^ *FAIL|-> exit [1-9]' "$1"); pass=$(grep -cE '^ *PASS' "$1")
  if [ "$pass" -lt "$2" ]; then echo "FAIL only $pass checks passed, a run has at least $2" | tee -a "$1"; bad=$((bad + 1)); fi
  echo "== summary: $pass passed, $bad failed, $(grep -cE '^ *SKIP' "$1") skipped (log: $1)" | tee -a "$1"
  grep -E '^ *(FAIL|SKIP)|-> exit [1-9]' "$1"
  [ "$bad" = 0 ]
}
clean() { sed -u "s|$HOME|/Users/me|g; s/ as $USER / as the user /"; }  # no personal paths in a committed log
