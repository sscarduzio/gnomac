# shellcheck shell=bash
# Shared by the e2e scripts, sourced from the repository's root. Settings live in a folder of their own: a test run
# never reads or changes the user's. Results: "PASS|FAIL|SKIP <what>" lines (a SKIP ends in "[n checks]"); `finish` counts.
BIN=${BIN:-dist/Gnomac.app/Contents/MacOS/Gnomac}; ORB=${ORB:-/Applications/OrbStack.app/Contents/MacOS/bin/orbctl}
OUT=target/e2e; mkdir -p $OUT/shots
[ -n "${GNOMAC_SUPPORT_DIR:-}" ] || { GNOMAC_SUPPORT_DIR=$(mktemp -d); export GNOMAC_SUPPORT_DIR; }

# The user's clipboard, camera and microphone never reach a test machine: off in the settings of every run. (e2e-app.sh turns
# them on to test them: with a pasteboard of its own, the camera and microphone connected but never in use.)
private() { # settings file
  { grep -vE '^(clipboard|camera|mic)=' "$1" 2>/dev/null; printf 'clipboard=0\ncamera=0\nmic=0\n'; } > "$1.new" && mv "$1.new" "$1"
}
private "$GNOMAC_SUPPORT_DIR/settings"
testapp() { # the app itself, for a test by hand: never start it any other way
  private "$GNOMAC_SUPPORT_DIR/settings"
  [ "$(grep -cE '^(clipboard|camera|mic)=0$' "$GNOMAC_SUPPORT_DIR/settings")" = 3 ] || { echo "sharing is not off: not started" >&2; return 1; }
  open -n --env GNOMAC_SUPPORT_DIR="$GNOMAC_SUPPORT_DIR" --env GNOMAC_PASTEBOARD="gnomac-e2e-$$" "${BIN%/Contents/*}"
}
about() { # what is being tested: a log without this proves nothing about a release
  echo "== $(date '+%F %T') $1"
  echo "commit $(git rev-parse --short HEAD)$([ -z "$(git status --porcelain)" ] || echo ' + uncommitted changes'), Gnomac $("$BIN" version), binary $(shasum -a 256 "$BIN" | cut -c1-16), OrbStack $($ORB version | head -1), macOS $(sw_vers -productVersion)"
}
# shellcheck disable=SC2034 # used by the scripts that source this
CAMERA_CHECKS=12
camera() { # The switch is Gnomac's own (no app runs with these settings, so the Mac's camera stays off): the machine wishes, in a file. Machine with Chrome and WhatsApp, its desktop closed: camera and microphone in real Chrome (e2e-camera.py). Never skipped: what is missing fails the run
  local w; $ORB run -m "$1" rm -f /tmp/e2e-camera.wish; GNOMAC_MACHINE=$1 "$BIN" set camera off
  while sleep .4; do
    wish=$($ORB run -m "$1" cat /tmp/e2e-camera.wish 2>/dev/null </dev/null)
    [ -z "$wish" ] || { GNOMAC_MACHINE=$1 "$BIN" set camera "$wish" && $ORB run -m "$1" rm /tmp/e2e-camera.wish </dev/null; }
  done & w=$!
  $ORB run -m "$1" bash -c 'command -v sway >/dev/null || sudo -n dnf install -yq sway >/dev/null 2>&1 || sudo -n pacman -S --noconfirm sway >/dev/null 2>&1; google-chrome-stable --version; timeout 280 python3 "$0/scripts/e2e-camera.py"' "$PWD"
  kill $w; wait $w 2>/dev/null; GNOMAC_MACHINE=$1 "$BIN" set camera off
}
# shellcheck disable=SC2034
BRIDGE_CHECKS=28
bridges() { # machine, its desktop closed: the services behind the camera and the microphone (e2e-bridges.py)
  $ORB run -m "$1" bash -c 'command -v sway >/dev/null || sudo -n dnf install -yq sway >/dev/null 2>&1 || sudo -n pacman -S --noconfirm sway >/dev/null 2>&1; timeout 500 python3 "$0/scripts/e2e-bridges.py"' "$PWD"
}
skip() { echo "SKIP $2 [$1 checks]"; }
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
guest() { $ORB run -m "$M" bash -c "export XDG_RUNTIME_DIR=/run/user/\$(id -u) DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/\$(id -u)/bus; export GNOMAC_E2E=1 \$(systemctl --user show-environment | grep ^WAYLAND_DISPLAY=); $1"; }
plasma() { guest "busctl --user call org.kde.Shutdown /Shutdown org.kde.Shutdown $1"; }
# The desktop's style and text size, as Linux has them: "dark 1.1" (GNOME: a factor, KDE: points)
# Through the running GNOME's own bus, as its Settings app does: a second dconf service's change is lost when GNOME's writes next
gset() { guest "export GIO_USE_VFS=local; P=\$(pgrep -xu \$(id -u) gnome-shell | head -1); if [ -n \"\$P\" ]; then export \$(tr '\\0' '\\n' < /proc/\$P/environ | grep ^DBUS_SESSION_BUS_ADDRESS=); gsettings $*; else dbus-run-session gsettings $*; fi"; }
looks() {
  if [ "$GNOMAC_DESKTOP" = kde ]; then guest 'case $(kreadconfig6 --group General --key ColorScheme) in BreezeDark) echo dark;; *) echo light;; esac; kreadconfig6 --group General --key font | cut -d, -f2'
  else gset get org.gnome.desktop.interface color-scheme | sed "s/.*dark.*/dark/; s/'default'/light/"; gset get org.gnome.desktop.interface text-scaling-factor | awk "{print \$1 + 0}"; fi | xargs
}
linux_text() { # what a user does in the desktop's own settings
  if [ "$GNOMAC_DESKTOP" = kde ]; then guest "kwriteconfig6 --group General --key font 'Noto Sans,$1,-1,5,400,0,0,0,0,0,0,0,0,0,0,1'"
  else gset set org.gnome.desktop.interface text-scaling-factor "$1"; fi
}
# The wallpaper the desktop is set to, and what a user does to pick another: a red picture of their own
wallpaper() {
  if [ "$GNOMAC_DESKTOP" = kde ]; then guest "sed -n 's/^Image=//p' ~/.config/plasma-org.kde.plasma.desktop-appletsrc | sort -u"
  else gset get org.gnome.desktop.background picture-uri | tr -d "'"; fi
}
pick_wallpaper() {
  guest "echo '<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1600\" height=\"1000\"><rect width=\"1600\" height=\"1000\" fill=\"#f00\"/></svg>' > ~/mine.svg"
  if [ "$GNOMAC_DESKTOP" = kde ]; then guest 'plasma-apply-wallpaperimage ~/mine.svg'
  else for k in picture-uri picture-uri-dark; do gset set org.gnome.desktop.background $k "file://\$HOME/mine.svg"; done; fi
}
picked() { [[ $(wallpaper) == file://*/mine.svg || $(wallpaper) == */mine.svg ]]; }
# What the Mac shows of the desktop: a picture of its window, and the color of the sky in it (light, dark or red)
SHOT=${TMPDIR:-/tmp}/gnomac-shot-$$
winshot() { # file
  [ -x "$SHOT" ] || { cat > "$SHOT.swift" <<'S'
import AppKit
let a = CommandLine.arguments
if a[1] == "id" {
    for w in CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]] where ((w["kCGWindowName"] as? String) ?? "").contains(a[2]) { print(w["kCGWindowNumber"]!); break }
} else if let d = try? Data(contentsOf: URL(fileURLWithPath: a[2])), let i = NSBitmapImageRep(data: d), let c = i.colorAt(x: i.pixelsWide / 25, y: i.pixelsHigh / 4)?.usingColorSpace(.sRGB) {
    let (r, g, b) = (c.redComponent, c.greenComponent, c.blueComponent)
    print(r > 0.8 && g < 0.3 && b < 0.3 ? "red" : b > r && b > 0.8 && g > 0.5 ? "light" : b > r && b > 0.15 && b < 0.7 && g < 0.4 ? "dark" : "other \(r) \(g) \(b)")
}
S
    swiftc -O -o "$SHOT" "$SHOT.swift"; }
  local id; id=$("$SHOT" id "$([ "$GNOMAC_DESKTOP" = kde ] && echo "KDE Plasma — $M" || echo "GNOME — $M")")
  [ -n "$id" ] && screencapture -x -o -l"$id" "$1"
}
overview_off() { # GNOME starts with it open
  guest "export \$(tr '\\0' '\\n' < /proc/\$(pgrep -xu \$(id -u) gnome-shell | head -1)/environ | grep ^DBUS_SESSION_BUS_ADDRESS=)
    gdbus call --session -d org.gnome.Shell -o /org/gnome/Shell -m org.freedesktop.DBus.Properties.Set org.gnome.Shell OverviewActive '<false>'" >/dev/null; sleep 2
}
sky_is() { # light|dark|red, name of the picture to keep
  local f="$OUT/shots/$M-$2.png"
  [ "$GNOMAC_DESKTOP" = kde ] || overview_off
  if screen_locked; then skip 1 "the $2 wallpaper on screen: the Mac's screen is locked"
  elif ! winshot "$f"; then skip 1 "the $2 wallpaper on screen: no window, or no permission"
  else is "the $2 wallpaper is on screen ($f)" "$1" "$("$SHOT" sky "$f")"; fi
}
screen_locked() { grep -q '"CGSSessionScreenIsLocked"=Yes' <<<"$(ioreg -n Root -d1)"; }  # not a pipe: grep -q ends ioreg early, which pipefail calls a failure
finish() { # log, how many checks a run has: one that neither passed nor was SKIPped fails it
  local bad pass skipped; skipped=$(sed -nE 's/^ *SKIP .*\[([0-9]+) checks\]$/\1/p' "$1" | awk '{n+=$1} END{print n+0}'); bad=$(grep -cE '^ *FAIL|-> exit [1-9]' "$1"); pass=$(grep -cE '^ *PASS' "$1")
  if [ $((pass + skipped)) -lt "$2" ]; then echo "FAIL $pass checks passed and $skipped were skipped, a run has $2" | tee -a "$1"; bad=$((bad + 1)); fi
  echo "== summary: $pass passed, $bad failed, $(grep -cE '^ *SKIP' "$1") skipped (log: $1)" | tee -a "$1"
  grep -E '^ *(FAIL|SKIP|WARNING)|-> exit [1-9]' "$1"
  [ "$bad" = 0 ]
}
clean() { sed -u "s|$HOME|/Users/me|g; s/$USER/me/g"; }  # no personal data in a committed log
