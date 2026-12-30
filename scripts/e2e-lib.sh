# shellcheck shell=bash
# Shared by the e2e scripts, sourced from the repository's root. Settings live in a folder of their own: a test run
# never reads or changes the user's. Results: "PASS|FAIL|SKIP <what>" lines (a SKIP ends in "[n checks]"); `finish` counts.
BIN=${BIN:-dist/Gnomac.app/Contents/MacOS/Gnomac}; case $BIN in /*) ;; *) BIN=$PWD/$BIN;; esac
DATA=${GNOMAC_DATA:-$HOME/Library/Application Support/Gnomac}/machines
OUT=target/e2e; mkdir -p $OUT/shots
[ -n "${GNOMAC_SUPPORT_DIR:-}" ] || { GNOMAC_SUPPORT_DIR=$(mktemp -d); export GNOMAC_SUPPORT_DIR; }

# The user's clipboard, camera and microphone never reach a test machine: a pasteboard of its own, a made-up picture and tone, for
# every Linux that is started here; and off in the settings of every run.
export GNOMAC_PASTEBOARD=${GNOMAC_PASTEBOARD:-gnomac-e2e-$$} GNOMAC_CAMERA=fake KRUN_SND_MIC=tone GNOMAC_BACKGROUND=1
private() { # settings file
  { grep -vE '^(camera|mic)=' "$1" 2>/dev/null; printf 'camera=0\nmic=0\n'; } > "$1.new" && mv "$1.new" "$1"
}
private "$GNOMAC_SUPPORT_DIR/settings"
about() { # what is being tested: a log without this proves nothing about a release
  echo "== $(date '+%F %T') $1"
  echo "commit $(git rev-parse --short HEAD)$([ -z "$(git status --porcelain)" ] || echo ' + uncommitted changes'), Gnomac $("$BIN" version), binary $(shasum -a 256 "$BIN" | cut -c1-16), macOS $(sw_vers -productVersion)"
}
# shellcheck disable=SC2034 # used by the scripts that source this
CAMERA_CHECKS=16
camera() { # machine
  local m=$1 log="$DATA/$1/win.log" p f; f=$(mktemp)
  watch() { guest 'cat > /tmp/e2e-camera.py; timeout 60 python3 /tmp/e2e-camera.py '"$1" < scripts/e2e-camera.py; }
  last() { tail -1 "$f"; }
  sees() { [ "$(last)" = "$1" ]; }
  mac() { [ "$(grep -a '^camera: o' "$log" | tail -1)" = "camera: $1" ]; }
  shut() { guest 'grep -qx closed /proc/asound/card*/pcm*c/sub0/status'; }
  "$BIN" set camera off; "$BIN" set mic off; "$BIN" stop; "$BIN" start || { echo "FAIL Linux starts"; return 1; }
  p=$(ps -Eww -o command= -p "$(cat "$DATA/$m/pid")")
  [[ $p == *GNOMAC_CAMERA=fake* && $p == *KRUN_SND_MIC=tone* ]] || { echo "FAIL this Linux has the Mac's real devices: not tested"; return 1; }
  within 60 desktop_up; sleep 3
  ok "off: there is no camera in Linux" guest '! ls /dev/video*'
  guest 'sudo -n systemctl restart mac-camera'; sleep 2; ok "off: Linux can't plug it in by itself" guest '! ls /dev/video*'
  watch 14 > "$f"; is "off: Chrome finds no camera and hears silence" "camera=none picture=none sound=0" "$(sort -u "$f")"
  ok "off: the Mac's camera was not asked for" not grep -qa '^camera: on' "$log"
  "$BIN" set camera on; "$BIN" set mic on; sleep 2
  ok "on, while Linux runs: there is a camera" guest 'ls /dev/video0'; ok "but it is not filming" not grep -qa '^camera: on' "$log"; ok "nor is anybody listening" shut
  watch 34 > "$f" & within 20 grep -q red "$f"; sleep 2
  [[ $(last) =~ sound=(4[34][0-9])$ ]]; is "on: Chrome sees and hears it" "camera=Mac Camera picture=red sound=${BASH_REMATCH[1]:-440}" "$(last)"; ok "and the Mac's camera is on" mac on
  "$BIN" set mic off; ok "microphone off while Chrome records: silence" within 3 sees "camera=Mac Camera picture=red sound=0"
  "$BIN" set camera off; ok "camera off while Chrome films: it is gone" within 3 sees "camera=none picture=none sound=0"
  ok "and the Mac's camera is off" mac off; ok "and unplugged from Linux" guest '! ls /dev/video*'
  "$BIN" set mic on; ok "microphone on again: Chrome hears it, the camera stays away" within 3 eval '[[ $(last) == "camera=none picture=none sound=4"[34]? ]]'; wait
  "$BIN" set camera on; "$BIN" stop; "$BIN" start; ok "what is on is on after a restart" within 20 guest 'ls /dev/video0'
  "$BIN" set camera off; "$BIN" set mic off; ok "and off again" within 3 guest '! ls /dev/video*'; rm "$f"
}
# Linux doesn't get out of the shared folder: a hard link made of a symlink, or a symlink that is renamed, must not reach a file of
# the Mac beside it, while links inside the folder work
contained() {
  local s=${GNOMAC_SHARE:-$HOME/Gnomac} o l r=0; o=$(mktemp -d) && rm -rf "$s/.e2e-links" && echo e2e-secret > "$o/f"
  l=$(guest "mkdir '$s/.e2e-links' && cd '$s/.e2e-links' && ln -s '$o/f' a; ln a b; cat b; echo gone >> b; ln -s '$o/f' c; mv c d; cat d; echo gone >> d; echo in > r; ln -s r s; ln r h; cat s h" 2>/dev/null)
  [ "$l" = $'in\nin' ] && [ "$(cat "$o/f")" = e2e-secret ] && [ "$(stat -f %l "$o/f")" = 1 ] || { r=1; echo "  Linux read '$(xargs <<<"$l")'; the Mac's file: '$(xargs < "$o/f")', $(stat -f %l "$o/f") names"; }
  rm -rf "$o" "$s/.e2e-links"; return $r
}
# A file the Mac makes just after Linux looked for it in vain: Linux remembers for up to a second that it isn't there
seen_soon() {
  local f=${GNOMAC_SHARE:-$HOME/Gnomac}/.e2e-late a l; rm -f "$f"
  guest "f=\$(sed -n 's/^file:\/\/\(.*\) Gnomac on the Mac\$/\1/p' ~/.config/gtk-3.0/bookmarks)/.e2e-late; for i in \$(seq 200); do if [ -e \"\$f\" ]; then cat \"\$f\"; exit; fi; [ \$i != 3 ] || echo looked; sleep 0.05; done" </dev/null |
    { read -r l; [ "$l" = looked ] || exit 1; a=$(ms); echo made > "$f.new"; mv "$f.new" "$f"; read -r l; [ "$l" = made ] && a=$(($(ms) - a)) && echo "  after $a ms" && [ $a -le 1500 ]; }
  a=$?; rm -f "$f"; return $a
}
ms() { perl -MTime::HiRes=time -e 'printf "%d", time * 1000'; }
skip() { echo "SKIP $2 [$1 checks]"; }
ok() { local what=$1; shift; if "$@"; then echo "PASS $what"; else echo "FAIL $what"; fi; }
is() { if [ "$2" = "$3" ]; then echo "PASS $1"; else echo "FAIL $1 (want ${2:0:300}, got ${3:0:300})"; fi; }
t() { local s; s=$(date +%s); "$@"; local rc=$?; echo "  -> exit $rc in $(( $(date +%s) - s )) s"; return $rc; }
within() { local n=$1; shift; for _ in $(seq "$n"); do "$@" && return; sleep 1; done; return 1; }  # seconds, command
not() { ! "$@"; }
state() { GNOMAC_MACHINE=${1:-$M} "$BIN" status | awk '$1=="machine:" && ($3=="running" || $3=="stopped"){print $3}'; }
in_state() { [ "$(state "${2:-$M}")" = "$1" ]; }
exists() { [ -n "$(state "${1:-$M}")" ]; }
opened() { in_state running; }  # Linux and its window come and go together
closed() { in_state stopped; }
ssh_() { ssh -q -F /dev/null -i "$DATA/$M/key" -p "$(cat "$DATA/$M/port")" -o BatchMode=yes -o IdentityAgent=none -o ConnectTimeout=4 -o StrictHostKeyChecking=yes -o UserKnownHostsFile="\"$DATA/$M/known_hosts\"" t@127.0.0.1 "$@"; }
copy_scripts() { tar --no-xattrs -cf - scripts guest | ssh_ 'rm -rf /tmp/gnomac-repo; mkdir /tmp/gnomac-repo; tar xf - -C /tmp/gnomac-repo'; }  # Linux has no path to this folder
desktop_up() { case $GNOMAC_DESKTOP in kde) guest 'systemctl --user is-active -q plasma-plasmashell';; omarchy) guest 'pgrep -xu $(id -u) quickshell >/dev/null && hyprctl -i 0 version >/dev/null';; *) guest 'pgrep -xu $(id -u) gnome-shell >/dev/null';; esac; }
boot_id() { ssh_ cat /proc/sys/kernel/random/boot_id </dev/null; }
rebooted_since() { local b; b=$(boot_id); [ -n "$b" ] && [ "$b" != "$1" ]; }
# a command in the machine with the user session's buses, its Wayland socket and, on GNOME, our wl-copy and wl-paste
guest() { ssh_ "export XDG_RUNTIME_DIR=/run/user/\$(id -u) DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/\$(id -u)/bus; export GNOMAC_E2E=1 \$(systemctl --user show-environment | grep ^WAYLAND_DISPLAY=) PATH=/opt/gnomac/gnome:\$PATH; $1"; }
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
winshot() { # file. The engine takes it: also while the Mac is locked, and no permission needed
  [ -x "$SHOT" ] || { cat > "$SHOT.swift" <<'S'
import AppKit
if let d = try? Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1])), let i = NSBitmapImageRep(data: d), let c = i.colorAt(x: i.pixelsWide / 25, y: i.pixelsHigh / 4)?.usingColorSpace(.sRGB) {
    let (r, g, b) = (c.redComponent, c.greenComponent, c.blueComponent)
    print(r > 0.8 && g < 0.3 && b < 0.3 ? "red" : b > r && b > 0.8 && g > 0.5 ? "light" : b > r && b > 0.15 && b < 0.7 && g < 0.4 ? "dark" : "other \(r) \(g) \(b)")
}
S
    swiftc -O -o "$SHOT" "$SHOT.swift"; }
  local d="$DATA/$M"; rm -f "$d/shot.png"; tell shot; within 10 test -s "$d/shot.png" && sleep 1 && cp "$d/shot.png" "$1"
}
tell() { [ -p "$DATA/$M/ctl" ] && echo "$*" > "$DATA/$M/ctl"; }  # to the machine's window
hypr() { guest "hyprctl -i 0 $1"; }
# The Mac's pointer has Linux's own picture, another one over a terminal's text than over the bar at the top
pointer() { tell move "$1" "$2"; sleep 0.5; tell move "$1" "$(($2 + 1))"; sleep 1; tell pointer; sleep 0.5; grep -a "^pointer: " "$DATA/$M/win.log" | tail -1; }
pointers() {
  local a b; guest 'systemd-run --user -q --collect --unit e2e-pointer $(command -v foot konsole ptyxis | head -1)'; sleep 6
  a=$(pointer 720 450); b=$(pointer 720 5); guest 'systemctl --user stop e2e-pointer'
  ok "the Mac's pointer is Linux's: over text (${a#*: }) and over the bar (${b#*: })" eval '[[ $a == *Linux* && $b == *Linux* && $a != "$b" ]]'
}
# Cmd-K twice, a plain K and Ctrl-Cmd-T on the Mac, as Linux's keyboard gives them: "125+ 37+ ..." (evdev's code, + down, - up)
keys() {
  local f cmd=1048576 l; f=$(mktemp)
  ssh_ sudo python3 -Iu - > "$f" <<'P' &
import os, select, struct, subprocess, time
n = subprocess.check_output("grep -lE '^E:ID_INPUT_KEYBOARD=1' /run/udev/data/c13:* | head -1 | sed 's/.*://'", shell=True)
f = os.open("/dev/input/event%d" % (int(n) - 64), os.O_RDONLY); print("ready"); end = time.time() + 7
while time.time() < end:
    if select.select([f], [], [], 0.2)[0]:
        b = os.read(f, 2400)
        for i in range(0, len(b), 24):
            t, c, v = struct.unpack("16xHHi", b[i:i + 24])
            if t == 1: print("%d%s" % (c, "-+"[v] if v < 2 else "r"))
P
  within 5 grep -q ready "$f"; for l in "chord 40 $cmd" "chord 40 $cmd" "key 40" "chord 17 $((cmd + 262144))"; do tell "$l"; sleep 0.5; done
  wait $!; sed 1d "$f" | xargs; rm "$f"
}
at_page() { [ "$(guest 'cat /tmp/e2e-scroll.at')" = "$1" ]; }
swipe() { tell scroll 0 "$1" 1; for _ in $(seq 39); do sleep 0.01; tell scroll 0 "$1" 2; done; tell scroll 0 0 4; }  # 800 points sideways
scrolled() { # firefox, google-chrome-stable or gtk: 600 points of trackpad, in small and big steps, move it as far (Firefox makes 495 pixels of them); in a browser two fingers sideways go back and forward
  local y j swiped; ssh_ 'cat > /tmp/e2e-scroll.py; rm -f /tmp/e2e-scroll.txt /tmp/e2e-scroll.at' < scripts/e2e-scroll.py; guest "GDK_BACKEND=wayland MOZ_ENABLE_WAYLAND=1 python3 /tmp/e2e-scroll.py $1" >/dev/null 2>&1 & j=$!
  within 20 guest '[ -s /tmp/e2e-scroll.txt ]'; sleep 2; tell move 600 400; sleep 0.3
  for _ in $(seq 20); do tell scroll -10; sleep 0.03; done; for _ in 1 2 3 4; do tell scroll -100; sleep 0.05; done; sleep 1.5
  y=$(guest 'cat /tmp/e2e-scroll.txt')
  if [ "$1" != gtk ]; then
    swiped="no second page"; tell click 600 400
    if within 5 at_page /2; then sleep 1; swipe 20; swiped="not back"; if within 5 at_page /; then sleep 1; swipe -20; swiped="not forward"; if within 5 at_page /2; then swiped=; fi; fi; fi
    if [ -z "$swiped" ]; then echo "PASS two fingers sideways go back and forward in $1"; else echo "FAIL two fingers sideways in $1: $swiped"; fi
  fi
  guest 'pkill -f "[e]2e-scroll-"; pkill -f "[e]2e-scroll.py gtk"'; wait $j
  if [ "${y:-0}" -ge 400 ] && [ "$y" -le 750 ]; then echo "PASS 600 points of trackpad in $1: $y pixels"; else echo "FAIL 600 points of trackpad in $1: ${y:-no} pixels"; fi
}
overview_off() { # GNOME starts with it open
  guest "export \$(tr '\\0' '\\n' < /proc/\$(pgrep -xu \$(id -u) gnome-shell | head -1)/environ | grep ^DBUS_SESSION_BUS_ADDRESS=)
    gdbus call --session -d org.gnome.Shell -o /org/gnome/Shell -m org.freedesktop.DBus.Properties.Set org.gnome.Shell OverviewActive '<false>'" >/dev/null; sleep 2
}
sky_is() { # light|dark|red, name of the picture to keep
  local f="$OUT/shots/$M-$2.png"
  [ "$GNOMAC_DESKTOP" = kde ] || overview_off
  if ! winshot "$f"; then echo "FAIL the $2 wallpaper on screen: no picture"
  else is "the $2 wallpaper is on screen ($f)" "$1" "$("$SHOT" "$f")"; fi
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
