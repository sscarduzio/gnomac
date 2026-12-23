#!/bin/bash
# Only the checks that a locked Mac skips, on machines that e2e.sh and e2e-upgrade.sh left behind, then e2e-app.sh. Nobody at the Mac: it takes
# the front window and the clipboard (put back afterwards); Gnomac must not run. Stops above 18 GB of graphics memory or under 50 % free memory.
#   scripts/e2e-screen.sh     (machines: gnome-zero-e2e kde-zero-e2e gnome-up-e2e kde-up-e2e gnomac-e2e gnomac-kde-e2e)
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. scripts/e2e-lib.sh
ALL="gnome-zero-e2e kde-zero-e2e gnome-up-e2e kde-up-e2e gnomac-e2e gnomac-kde-e2e"; LOG=$OUT/screen-run.txt
if screen_locked; then echo "the Mac is locked" >&2; exit 1; fi
if pgrep -xq Gnomac; then echo "quit Gnomac first" >&2; exit 1; fi
for M in $ALL; do exists || { echo "no machine '$M'" >&2; exit 1; }; done
for M in gnome-up-e2e kde-up-e2e; do grep -q as-old <<<"$($ORB snapshot list "$M")" || { echo "'$M' has no snapshot as-old" >&2; exit 1; }; done
caffeinate -d -w $$ &   # the display stays on; nothing is changed for good
guard() {
  local g m f
  while sleep 3; do
    g=$(pgrep -f 'MacOS/OrbStack Graphics Helper' | head -1); m=$([ -z "$g" ] || footprint -f bytes -p "$g" 2>/dev/null | awk '/phys_footprint:/{print int($2/1048576); exit}')
    f=$(memory_pressure -Q | sed -n 's/.*percentage: \([0-9]*\)%.*/\1/p')
    [ "${m:-0}" -gt 18000 ] || [ "${f:-100}" -lt 50 ] || continue
    echo "FAIL stopped: $m MB of graphics memory, $f % of memory free" | tee -a "$LOG"
    for M in $ALL; do $ORB run -m "$M" systemctl --user stop gnomac-session; done; kill 0  # everything this script started
  done
}
use() { M=$1; export GNOMAC_MACHINE=$1 GNOMAC_DESKTOP=$2; }
inside() { { echo "GNOMAC_REPO='$PWD' LOCKED=$(screen_locked && echo 1)"; cat scripts/e2e-verify-screen.sh; echo alone; } | $ORB run -m "$M" bash -s; }
own_default() { # e2e.sh ends with a picture of the user's own
  if [ "$GNOMAC_DESKTOP" = kde ]; then guest 'plasma-apply-wallpaperimage /usr/share/wallpapers/Gnomac/' >/dev/null
  else for k in picture-uri picture-uri-dark; do gset reset org.gnome.desktop.background $k; done; fi
}
zero() {
  echo "== $M, set up from zero"; "$BIN" open; ok "$M: opens" opened; sleep 8; "$BIN" set dark off; own_default; sleep 3; sky_is light light; inside
  [ "$GNOMAC_DESKTOP" = kde ] || bash scripts/e2e-clip-gnome.sh "$M"
  "$BIN" set dark on; sleep 3; sky_is dark dark; "$BIN" set dark off; pick_wallpaper >/dev/null
  "$BIN" close; within 30 closed; "$BIN" open; sleep 8; sky_is red own; "$BIN" close
}
old_one() { "$BIN" restore as-old; $ORB start "$M"; within 60 opened; sleep 5; }
upgraded() {
  echo "== $M, upgraded"; old_one; "$BIN" setup | tail -1; "$BIN" close; "$BIN" open; ok "$M: opens" opened; sleep 8; sky_is light first
  "$BIN" set dark on; "$BIN" set dark off; sleep 3; inside; sky_is light upgraded; "$BIN" close
  [ "$GNOMAC_DESKTOP" = kde ] || return
  echo "== $M, upgraded while stopped, with a wallpaper of the user's own"; old_one; pick_wallpaper >/dev/null; ok "with a wallpaper of the user's own" picked; sleep 3
  "$BIN" stop; within 30 in_state stopped; "$BIN" setup | tail -1; "$BIN" open; ok "$M: opens again" opened; ok "and the wallpaper" picked; "$BIN" close
}
: > "$LOG"; guard & W=$!; trap 'kill $W 2>/dev/null' EXIT
{
about "what a locked Mac skips"
use kde-zero-e2e kde; (GNOMAC_SUPPORT_DIR=$(mktemp -d) "$BIN" install chrome 2>&1 | tail -1) & C=$!  # its test took it away; meanwhile GNOME
use gnome-zero-e2e gnome; zero; wait $C
use kde-zero-e2e kde; zero
use gnome-up-e2e gnome; upgraded
use kde-up-e2e kde; upgraded
} 2>&1 | clean | tee -a "$LOG"
finish "$LOG" 27; A=$?
unset GNOMAC_MACHINE GNOMAC_DESKTOP; GNOMAC_SUPPORT_DIR=$(mktemp -d) bash scripts/e2e-app.sh gnomac-e2e gnomac-kde-e2e; B=$?
for M in gnomac-e2e gnomac-kde-e2e; do $ORB run -m "$M" systemctl --user stop gnomac-session; done
echo "== took $((SECONDS / 60)) min; skipped checks: exit $A, the app: exit $B"; [ $A = 0 ] && [ $B = 0 ]
