# shellcheck shell=bash
# The checks that need the Mac's screen, inside the machine. e2e-verify.sh and e2e-verify-kde.sh source this and run them among the others;
# e2e-screen.sh runs them alone, with `alone` at the end.
bridge_key() { bash "$GNOMAC_REPO/scripts/bridge-key.sh" "$@"; }

# --- GNOME ($SB: the Shell's bus) ---
gn() { DBUS_SESSION_BUS_ADDRESS=$SB timeout 5 gdbus call --session "$@"; }
ov() { gn -d org.gnome.Shell -o /org/gnome/Shell -m org.freedesktop.DBus.Properties.Get org.gnome.Shell OverviewActive; }
setov() { gn -d org.gnome.Shell -o /org/gnome/Shell -m org.freedesktop.DBus.Properties.Set org.gnome.Shell OverviewActive "<$1>" >/dev/null; for _ in 1 2 3 4 5 6; do sleep 1; [[ $(ov) == *"$1"* ]] && break; done; }
overview() {
  # The overview only opens and closes while frames are drawn: not while the Mac's screen sleeps
  setov false; O0=$(ov); setov true; O1=$(ov); setov false
  if [ "$O0" != "$O1" ]; then
    O1=$(ov); bridge_key 56; sleep 1; O2=$(ov); r "keys: Option toggles the overview" "[ '$O1' != '$O2' ]" "OverviewActive $O1 -> $O2"
  else echo "SKIP keys: Option toggles the overview: GNOME draws no frames (is the Mac's screen asleep?) [1 checks]"; fi
}

# --- KDE Plasma ---
KW() { WAYLAND_DISPLAY=$(systemctl --user show-environment | sed -n 's/^WAYLAND_DISPLAY=//p') XDG_CURRENT_DESKTOP=KDE "$@"; }
shots() { KW timeout 15 spectacle -b -n -f -o "$1" 2>/dev/null; }
# the launcher covers the lower left: that part of the picture changes, the upper right doesn't
opens_launcher() { shots /tmp/og-a.png; bridge_key "$1"; sleep 2; shots /tmp/og-b.png; bridge_key 1; sleep 1
  python3 - <<'PY'
import gi; gi.require_version('GdkPixbuf', '2.0')
from gi.repository import GdkPixbuf
a, b = (GdkPixbuf.Pixbuf.new_from_file(f'/tmp/og-{x}.png') for x in 'ab')
def diff(x0, y0):
    w, h, n, r = a.get_width(), a.get_height(), a.get_n_channels(), a.get_rowstride(); p, q = a.get_pixels(), b.get_pixels()
    pts = [int(y0 * h + j * h * .02) * r + int(x0 * w + i * w * .02) * n for i in range(10) for j in range(10)]
    return sum(abs(p[k] - q[k]) > 12 for k in pts)
print(diff(.05, .5), diff(.75, .1)); raise SystemExit(not (diff(.05, .5) > 60 and diff(.75, .1) < 10))
PY
}
launcher() {
  if [ -n "${LOCKED:-}" ]; then echo "SKIP keys: Option and Cmd open the launcher: the Mac's screen is locked, Plasma draws nothing [2 checks]"; else
  sleep 1; r "keys: a tap of Option opens the launcher" "opens_launcher 56" "KEY_LEFTALT"
  r "keys: a tap of Cmd (Super) opens the launcher" "opens_launcher 125" "KEY_LEFTMETA"
  fi
}
chrome_on() {
  KW google-chrome-stable --user-data-dir=/tmp/og-chrome --no-first-run --no-default-browser-check --remote-debugging-port=9333 about:blank >/tmp/og-chrome.log 2>&1 &
  for _ in $(seq 20); do curl -s http://127.0.0.1:9333/json/version >/dev/null && break; sleep 1; done; sleep 3
}
smooth() {
  # animation rate inside Plasma against the Mac display's rate (a sleeping screen shows no frames: this then fails)
  echo '<body style="margin:0"><canvas id=c width=900 height=600></canvas><script>let n=0,t0=0,x=c.getContext("2d");function f(t){t0=t0||t;n++;x.fillStyle="hsl("+n+",80%,50%)";x.fillRect(0,0,900,600);t-t0<4000?requestAnimationFrame(f):document.title="FPS "+Math.round(1000*(n-1)/(t-t0))}setTimeout(()=>requestAnimationFrame(f),1000)</script>' > /tmp/og-raf.html
  curl -s -X PUT 'http://127.0.0.1:9333/json/new?file:///tmp/og-raf.html' >/dev/null
  for _ in $(seq 15); do sleep 1; FPS=$(curl -s http://127.0.0.1:9333/json/list | sed -n 's/.*"title": "FPS \([0-9]*\)".*/\1/p' | head -1); [ -n "$FPS" ] && break; done
  HZ=$(timeout 10 qdbus-qt6 org.kde.KWin /KWin org.kde.KWin.supportInformation | sed -n 's/^Refresh Rate: //p' | head -1); HZ=$(( ${HZ:-60000} / 1000 ))
  if [ -n "${LOCKED:-}" ]; then echo "SKIP smooth: apps animate at the display's full rate: the Mac's screen is locked, Plasma draws nothing [1 checks]"
  else r "smooth: apps animate at the display's full rate" "[ '${FPS:-0}' -ge $(( HZ * 9 / 10 )) ]" "${FPS:-0} fps on a $HZ Hz display, Linux's clocks $(python3 -c 'import time; print(round((time.clock_gettime(time.CLOCK_MONOTONIC_RAW) - time.monotonic()) * 1000))') ms apart"; fi
}
chrome_off() { pkill -u "$(id -u)" -f 'user-data-dir=/tmp/og-chrome'; sleep 1; rm -rf /tmp/og-chrome; }

alone() {
  unset PIPEWIRE_RUNTIME_DIR PULSE_SERVER; XDG_RUNTIME_DIR=/run/user/$(id -u); DBUS_SESSION_BUS_ADDRESS=unix:path=$XDG_RUNTIME_DIR/bus
  export GIO_USE_VFS=local XDG_RUNTIME_DIR DBUS_SESSION_BUS_ADDRESS
  r() { if eval "$2" >/dev/null 2>&1; then echo "PASS $1: $3"; else echo "FAIL $1: $3"; fi; }
  if [ "$(cat ~/.config/gnomac/desktop)" = gnome ]; then SB=$(tr '\0' '\n' < "/proc/$(pgrep -xu "$(id -u)" gnome-shell | head -1)/environ" | sed -n 's/^DBUS_SESSION_BUS_ADDRESS=//p'); overview
  else launcher; chrome_on; smooth; chrome_off; fi
}
