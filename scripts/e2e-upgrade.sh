#!/bin/bash
# Upgrading a machine set up by an older Gnomac, while it runs and while it is stopped.
#   scripts/e2e-upgrade.sh <old gnomac binary> [machine]     (GNOMAC_DESKTOP=kde for a KDE one: 0.2.0 or later)
# Old binary: git worktree add /tmp/old v0.1.6 && (cd /tmp/old && cargo build --release). The machine is deleted first;
# KEEP=1 uses it as it is (it must be the old Gnomac's).
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. scripts/e2e-lib.sh
OLD=$1; M=${2:-gnomac-e2e-old}; export GNOMAC_MACHINE=$M GNOMAC_DESKTOP=${GNOMAC_DESKTOP:-gnome}
steps() { "$BIN" status | sed -n 's/^setup: \([0-9]*\)\/\([0-9]*\) .*/\1 \2/p'; }
current() { local d n; read -r d n <<<"$(steps)"; [ -n "$d" ] && [ "$d" = "$n" ]; }
checks() { { echo "GNOMAC_REPO='$PWD'"; cat scripts/e2e-verify.sh; } | $ORB run -m "$M" bash -s; echo "  -> exit $? (checks)"; }
{
about "upgrade: $GNOMAC_DESKTOP on '$M', set up by $OLD"
if [ -z "${KEEP:-}" ]; then
  if exists; then echo "== 0. delete '$M'"; t "$BIN" delete; fi
  echo "== 1. set up by the old Gnomac"; (H=$(mktemp -d); ln -s "$HOME/.orbstack" "$H/.orbstack"; HOME=$H; export HOME; t "$OLD" setup) || exit 1
fi
$ORB snapshot delete "$M" as-old >/dev/null 2>&1; t $ORB snapshot create "$M" as-old
echo "== 2. upgrade while it runs, desktop open"; t "$BIN" open; ok "opens before any upgrade" opened
ok "the upgrade is noticed" not current
t "$BIN" setup; ok "every step current" current; ok "the open desktop was left open" opened
t "$BIN" close; t "$BIN" open; ok "opens again" opened; sleep 8; checks
echo "== 3. upgrade while it is stopped"; t "$BIN" restore as-old; ok "back to the old one, stopped" within 30 in_state stopped
t "$BIN" setup; ok "every step current" current; t "$BIN" open; ok "opens" opened
echo "== 4. other desktop"; O=$(GNOMAC_DESKTOP=$([ "$GNOMAC_DESKTOP" = kde ] && echo gnome || echo kde) "$BIN" setup 2>&1)
ok "an upgraded machine is refused for the other desktop" grep -q 'needs a machine of its own' <<<"$O"
t "$BIN" restore as-old; $ORB start "$M"
O=$(GNOMAC_DESKTOP=$([ "$GNOMAC_DESKTOP" = kde ] && echo gnome || echo kde) "$BIN" setup 2>&1)
ok "one never touched by this version is refused too" grep -q 'needs a machine of its own' <<<"$O"
} 2>&1 | clean | tee $OUT/"$M"-upgrade.txt
finish "$OUT/$M-upgrade.txt" 42
