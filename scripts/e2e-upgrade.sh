#!/bin/bash
# Upgrading a machine set up by an older Gnomac, while it runs and while it is stopped.
#   scripts/e2e-upgrade.sh <old release's tag> <machine>     (GNOMAC_DESKTOP=kde for a KDE one: v0.2.0 or later)
# The old Gnomac is built from its tag. The machine (its name must contain "e2e") is deleted first; KEEP=1 uses it as it
# is (it must be the old Gnomac's).
# Both read a settings file with the machine's name (and KDE), as users have, not GNOMAC_MACHINE.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. scripts/e2e-lib.sh
TAG=$1; M=$2; GNOMAC_DESKTOP=${GNOMAC_DESKTOP:-gnome}; [[ $M == *e2e* ]] || { echo "'$M' would be deleted: use a name with e2e in it" >&2; exit 1; }
OTHER=$([ "$GNOMAC_DESKTOP" = kde ] && echo gnome || echo kde); SIZE=$([ "$GNOMAC_DESKTOP" = kde ] && echo 11 || echo 1.1)
export -n GNOMAC_DESKTOP; unset GNOMAC_MACHINE
H=$(mktemp -d); ln -s "$HOME/.orbstack" "$H/.orbstack"; mkdir -p "$H/Library/Application Support/gnomac" "$H/Library/Logs"
for d in "$H/Library/Application Support/gnomac" "$GNOMAC_SUPPORT_DIR"; do
  { echo "machine=$M"; [ "$GNOMAC_DESKTOP" = gnome ] || echo "desktop=$GNOMAC_DESKTOP"; } > "$d/settings"
  private "$d/settings"
done
OLD=$PWD/target/old/$TAG/gnomac
if [ ! -x "$OLD" ]; then
  mkdir -p "$OLD.src" && git archive "$TAG" | tar x -C "$OLD.src" && (cd "$OLD.src" && cargo build --release --target-dir "$OLD.build") && cp "$OLD.build/release/gnomac" "$OLD" || exit 1
fi
old() { env -u GNOMAC_SUPPORT_DIR HOME="$H" "$OLD" "$@"; }
steps() { "$BIN" status | sed -n 's/^setup: \([0-9]*\)\/\([0-9]*\) .*/\1 \2/p'; }
current() { local d n; read -r d n <<<"$(steps)"; [ -n "$d" ] && [ "$d" = "$n" ]; }
checks() { { echo "GNOMAC_REPO='$PWD' LOCKED=$(screen_locked && echo 1)"; cat scripts/e2e-verify.sh; } | $ORB run -m "$M" bash -s; echo "  -> exit $? (checks)"; }
{
about "upgrade: $GNOMAC_DESKTOP on '$M'"
echo "from Gnomac $TAG ($(git rev-parse --short "$TAG^{commit}")), binary $(shasum -a 256 "$OLD" | cut -c1-16); settings: $(xargs < "$GNOMAC_SUPPORT_DIR/settings")"
if [ -z "${KEEP:-}" ]; then
  if exists; then echo "== 0. delete '$M'"; t "$BIN" delete; fi
  echo "== 1. set up by the old Gnomac"; # up to 3 times: before 0.2.1 one refused download ended a setup
  for i in 1 2 3; do old setup --extras chrome,whatsapp && break; echo "  try $i failed"; sleep 10; done; [ -n "$(old status | grep '^setup: ')" ] || exit 1; ok "the machine named in the settings file" exists
fi
t old open; sleep 5; linux_text $SIZE; t old close; is "a text size set in Linux" "light $SIZE" "$(looks)"
$ORB snapshot delete "$M" as-old >/dev/null 2>&1; t $ORB snapshot create "$M" as-old
echo "== 2. upgrade while it runs, desktop open"; t "$BIN" open; ok "opens before any upgrade" opened
is "the first open leaves Linux's settings alone" "light $SIZE" "$(looks)"
ok "the upgrade is noticed" not current
t "$BIN" setup; ok "every step current" current; ok "the open desktop was left open" opened
is "so does the upgrade" "light $SIZE" "$(looks)"
t "$BIN" close; t "$BIN" open; ok "opens again" opened; sleep 8; sky_is light first   # before anything is switched
"$BIN" set dark on; is "a preference switched now is applied, alone" "dark $SIZE" "$(looks)"; "$BIN" set dark off; sleep 3
checks; sky_is light upgraded
echo "== 2b. the Mac's camera and microphone in Chrome, whose launchers the old Gnomac wrote"; t "$BIN" close; camera "$M"
echo "== 3. upgrade while it is stopped"; t "$BIN" restore as-old; ok "back to the old one, stopped" within 30 in_state stopped
$ORB start "$M"; within 60 opened; sleep 5
# 0.2.1's Plasma doesn't answer while the Mac is locked
OWN=1; if [ "$GNOMAC_DESKTOP" = kde ] && screen_locked; then OWN=; skip 2 "a wallpaper of the user's own stays: the Mac's screen is locked, the old Plasma doesn't answer"; fi
[ -z "$OWN" ] || { pick_wallpaper; ok "with a wallpaper of the user's own" picked; }; sleep 3; t "$BIN" stop; ok "stopped again" within 30 in_state stopped
t "$BIN" setup; ok "every step current" current; t "$BIN" open; ok "opens" opened; is "Linux's settings are as they were" "light $SIZE" "$(looks)"; [ -z "$OWN" ] || ok "and the wallpaper" picked
echo "== 4. other desktop"; O=$(GNOMAC_DESKTOP=$OTHER GNOMAC_MACHINE=$M "$BIN" setup 2>&1)
ok "an upgraded machine is refused for the other desktop" grep -q 'needs a machine of its own' <<<"$O"
t "$BIN" restore as-old; $ORB start "$M"
O=$(GNOMAC_DESKTOP=$OTHER GNOMAC_MACHINE=$M "$BIN" setup 2>&1)
ok "one never touched by this version is refused too" grep -q 'needs a machine of its own' <<<"$O"
echo "== 5. a preference switched while it is stopped, before this Gnomac first opens it"; t "$BIN" restore as-old; "$BIN" set dark on
t "$BIN" open; ok "opens" opened; is "it is applied, the text size left alone" "dark $SIZE" "$(looks)"
if [ "$GNOMAC_DESKTOP" = gnome ]; then
  echo "== 6. the upgrade put off, then an update that fails half way"; guest 'sudo -n mv /usr/bin/dnf /usr/bin/dnf.off'
  O=$("$BIN" update 2>&1); ok "the update fails and names its snapshot" grep -q 'was saved as snapshot' <<<"$O"
  guest 'sudo -n mv /usr/bin/dnf.off /usr/bin/dnf'; t "$BIN" close; guest 'rm -f $XDG_RUNTIME_DIR/gnomac-session.log'; t "$BIN" open; ok "opens all the same" opened
  ok "and on the GPU" guest '[ -s $XDG_RUNTIME_DIR/gnomac-session.log ] && ! grep -q "software GL" $XDG_RUNTIME_DIR/gnomac-session.log'
fi
} 2>&1 | clean | tee $OUT/"$M"-upgrade.txt
rm -rf "$H"
finish "$OUT/$M-upgrade.txt" "$([ "$GNOMAC_DESKTOP" = kde ] && echo $((76 + CAMERA_CHECKS)) || echo $((61 + CAMERA_CHECKS)))"
