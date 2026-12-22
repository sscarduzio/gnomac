# shellcheck shell=bash
# KDE Plasma checks, sourced by e2e-verify.sh on KDE machines (uses its r()). Behaviour where possible: real keys
# through the bridge into a real window, prefs applied while Plasma runs. Shut Down/Restart are in e2e.sh (they
# stop the machine).
XDG_RUNTIME_DIR=/run/user/$(id -u); DBUS_SESSION_BUS_ADDRESS=unix:path=$XDG_RUNTIME_DIR/bus
export XDG_RUNTIME_DIR DBUS_SESSION_BUS_ADDRESS
KW() { WAYLAND_DISPLAY=$(systemctl --user show-environment | sed -n 's/^WAYLAND_DISPLAY=//p') XDG_CURRENT_DESKTOP=KDE "$@"; }
SUP=$(timeout 10 qdbus-qt6 org.kde.KWin /KWin org.kde.KWin.supportInformation 2>&1)
GL=$(sed -n 's/^OpenGL renderer string: //p' <<<"$SUP")
r "kwin: composites on the GPU" "grep -q 'Venus' <<<\"\$GL\"" "$GL"
r "kwin: Retina scale 2" "grep -qx 'Scale: 2' <<<\"\$SUP\"" "$(grep -E '^(Geometry|Scale|Refresh Rate):' <<<"$SUP" | tr '\n' ' ')"
r "kwin: no on-screen keyboard (closing Plasma would wait 15 s for it)" "! pgrep -xu $(id -u) plasma-keyboard && [ \"\$(systemctl --user show plasma-kwin_wayland -p TimeoutStopUSec --value)\" = 3s ]" "InputMethod is empty, 3 s at most"
r "session: Plasma runs under gnomac-session" "systemctl --user is-active -q gnomac-session && systemctl --user is-active -q plasma-kwin_wayland && systemctl --user is-active -q plasma-plasmashell" "units active"
WD=$(systemctl --user show-environment | sed -n 's/^WAYLAND_DISPLAY=//p')
r "session: apps started by systemd or D-Bus open inside Plasma" "[ -n \"\$WD\" ] && WAYLAND_DISPLAY=\$WD timeout 10 wayland-info | grep -q org_kde_plasma_shell" "WAYLAND_DISPLAY=$WD"
r "no lock, dim, blank or sleep (fixed in /etc/xdg)" "[ \"\$(kreadconfig6 --file kscreenlockerrc --group Daemon --key Autolock)\" = false ] && [ \"\$(kreadconfig6 --file powerdevilrc --group AC --group Display --key TurnOffDisplayWhenIdle)\" = false ] && [ \"\$(kreadconfig6 --file powerdevilrc --group AC --group SuspendAndShutdown --key AutoSuspendAction)\" = 0 ]" "Autolock, TurnOffDisplayWhenIdle, AutoSuspendAction"
kwriteconfig6 --file kscreenlockerrc --group Daemon --key Autolock --type bool true 2>/dev/null
r "no lock: a user setting can't turn it back on" "[ \"\$(kreadconfig6 --file kscreenlockerrc --group Daemon --key Autolock)\" = false ]" "immutable"
busctl --user call org.kde.Shutdown /Shutdown org.freedesktop.DBus.Peer Ping >/dev/null 2>&1
SD=$(busctl --user status org.kde.Shutdown 2>/dev/null | sed -n 's/^CommandLine=//p')
busctl --user call org.freedesktop.ScreenSaver /ScreenSaver org.freedesktop.ScreenSaver Lock >/dev/null 2>&1; loginctl lock-sessions 2>/dev/null; sleep 2
r "no lock: even an app asking for it gets none" "! pgrep -u $(id -u) kscreenlocker" "no kscreenlocker_greet after Lock"
r "power: Shut Down / Restart go to Gnomac's stand-in" "grep -q /opt/gnomac/kde/shutdown.py <<<\"\$SD\"" "$SD"
r "secrets: KWallet off, passwordless keyring answers" "[ \"\$(kreadconfig6 --file kwalletrc --group Wallet --key Enabled)\" = false ] && timeout 10 busctl --user call org.freedesktop.secrets /org/freedesktop/secrets org.freedesktop.Secret.Service Unlock ao 1 /org/freedesktop/secrets/collection/login | grep -qF 'collection/login\" \"/\"'" "login keyring unlocks without a prompt"
PT=$(busctl --user status org.freedesktop.portal.Desktop 2>/dev/null | sed -n 's/^CommandLine=//p')
r "portal: Plasma's, not OrbStack's settings-only one" "[ \"\${PT%% --replace}\" = /usr/libexec/xdg-desktop-portal ] && timeout 10 busctl --user introspect org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop | grep -q portal.FileChooser" "$PT"
rpm -q sl >/dev/null && sudo -n dnf remove -y -q sl >/dev/null 2>&1
r "software: non-root RPM install through PackageKit (Discover's path)" "timeout 60 pkcon -y -p refresh; timeout 120 pkcon -y -p install sl; rpm -q sl" "$(id -un), no sudo"
MT=$(for m in image/jpeg image/png image/webp application/pdf video/mp4 application/zip text/plain inode/directory; do printf '%s=%s ' $m "$(XDG_CURRENT_DESKTOP=KDE xdg-mime query default $m)"; done)
r "files: every common type has its own app, not Chrome" "! grep -qE '= |chrome' <<<\"\$MT\"" "$MT"
gst-launch-1.0 -q videotestsrc num-buffers=1 ! jpegenc ! filesink location=/tmp/og.jpg; KW kioclient exec /tmp/og.jpg >/dev/null 2>&1 & sleep 5
r "files: a JPG opens in Gwenview" "pgrep -xu $(id -u) gwenview" "kioclient exec (what a double click does)"
pkill -xu "$(id -u)" gwenview
r "files: Mac Home in Dolphin's places" "grep -q 'Mac Home' ~/.local/share/user-places.xbel" "user-places.xbel"
r "settings: Gnomac Settings launcher" "[ -f ~/.local/share/applications/gnomac-settings.desktop ]" "gnomac-settings.desktop"

# --- preferences, live ---
prefs() { env P_FULLSCREEN=0 P_AUTOSTART=1 P_DARK="$1" P_LARGE_TEXT="$2" P_XKB="$3" bash <(cat "$GNOMAC_REPO"/guest/pref.sh "$GNOMAC_REPO"/guest/kde/prefs.sh); }
layout() { timeout 5 busctl --user call org.kde.keyboard /Layouts org.kde.KeyboardLayouts getLayoutsList 2>&1; }
prefs 1 1 de+mac >/dev/null 2>&1; sleep 2
SCHEME=$(timeout 10 busctl --user call org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop org.freedesktop.portal.Settings ReadOne ss org.freedesktop.appearance color-scheme 2>&1)
r "prefs: dark style, live (apps are told)" "[ \"\$SCHEME\" = 'v u 1' ]" "portal color-scheme $SCHEME"
r "prefs: large text" "kreadconfig6 --group General --key font | grep -q 'Sans,12.5,'" "$(kreadconfig6 --group General --key font)"
LAY=$(layout); r "prefs: keyboard layout de(mac), live" "grep -q '\"de\"' <<<\"\$LAY\"" "$LAY"

# --- keys through the bridge ---
keys() { bash "$GNOMAC_REPO/scripts/bridge-key.sh" "$@"; }
type_test() { # keys... -> what a focused terminal received
  rm -f /tmp/og-typed; KW konsole --separate --hide-menubar -e bash -c 'read -r l; echo "$l" > /tmp/og-typed' >/dev/null 2>&1 &
  sleep 4; keys "$@" 28; sleep 1; cat /tmp/og-typed 2>/dev/null; kill %% 2>/dev/null; wait 2>/dev/null
}
T=$(type_test 21 35 42+30); r "keys: typed through the bridge, German layout" "[ \"\$T\" = zhA ]" "KEY_Y KEY_H Shift+KEY_A -> '$T'"
prefs 0 0 us+mac >/dev/null 2>&1; sleep 2
T=$(type_test 21 35 42+30); r "keys: same keys after switching to US, live" "[ \"\$T\" = yhA ]" "-> '$T'"
SCHEME=$(timeout 10 busctl --user call org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop org.freedesktop.portal.Settings ReadOne ss org.freedesktop.appearance color-scheme 2>&1)
r "prefs: back to light and normal text" "[ \"\$SCHEME\" != 'v u 1' ] && kreadconfig6 --group General --key font | grep -q 'Sans,10,'" "$SCHEME"
shots() { KW timeout 15 spectacle -b -n -f -o "$1" 2>/dev/null; }
# the launcher covers the lower left: that part of the picture changes, the upper right doesn't
opens_launcher() { shots /tmp/og-a.png; keys "$1"; sleep 2; shots /tmp/og-b.png; keys 1; sleep 1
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
if [ -n "${LOCKED:-}" ]; then echo "SKIP keys: Option and Cmd open the launcher: the Mac's screen is locked, Plasma draws nothing [2 checks]"; else
sleep 1; r "keys: a tap of Option opens the launcher" "opens_launcher 56" "KEY_LEFTALT"
r "keys: a tap of Cmd (Super) opens the launcher" "opens_launcher 125" "KEY_LEFTMETA"
fi
pkill -xu "$(id -u)" dolphin; sleep 1; keys 125+18; sleep 4
r "keys: Super+E opens Dolphin" "pgrep -xu $(id -u) dolphin" "dolphin pid $(pgrep -xu "$(id -u)" dolphin | head -1)"
pkill -xu "$(id -u)" dolphin
r "clipboard: wl-copy / wl-paste inside Plasma" "KW wl-copy gnomac-clip && [ \"\$(KW timeout 5 wl-paste -n)\" = gnomac-clip ]" "round trip"

# --- camera and mic bridges: a fake Mac sends video and a tone with the token, an app records them ---
ON=$(systemctl --user is-active mac-camera mac-mic | tr '\n' ' ')
systemctl --user start mac-camera mac-mic; sleep 3
BR=$(timeout 60 python3 - <<'PY'
import array, math, os, socket, subprocess, threading, time
tok = open(os.path.expanduser('~/.config/gnomac/bridge.token')).read().strip().encode()
def conn(port, t=tok):
    s = socket.create_connection(('127.0.0.1', port), 5); s.settimeout(8); s.sendall(t + b'\n')
    try: return s if s.recv(3) == b'ok\n' else None
    except OSError: return None
print('badtoken', conn(5600, b'0' * 32) is None and conn(5601, b'0' * 32) is None)
jpg = subprocess.run('gst-launch-1.0 -q videotestsrc pattern=white num-buffers=1 ! video/x-raw,width=1280,height=720 ! jpegenc ! fdsink', shell=True, capture_output=True).stdout
tone = b''.join(int(12000 * math.sin(2 * math.pi * 440 * i / 48000)).to_bytes(2, 'little', signed=True) for i in range(4800))
cam, mic = conn(5600), conn(5601)
stop = False
def feed(s, d, dt):
    while not stop:
        try: s.sendall(d)
        except OSError: return
        time.sleep(dt)
for a in ((cam, jpg, .033), (mic, tone, .098)):
    if a[0]: threading.Thread(target=feed, args=a, daemon=True).start()
time.sleep(1)
node = subprocess.run("pw-dump | python3 -c \"import json,sys; print(next((o['info']['props']['object.serial'] for o in json.load(sys.stdin) if o.get('info',{}).get('props',{}).get('node.name')=='mac-camera'),''))\"", shell=True, capture_output=True, text=True).stdout.strip()
raw = subprocess.run(f'timeout 15 gst-launch-1.0 -q pipewiresrc target-object={node} num-buffers=40 ! videoconvert ! videoscale ! video/x-raw,format=GRAY8,width=64,height=36 ! fdsink', shell=True, capture_output=True).stdout[-2304:]
print('camera', round(sum(raw) / max(len(raw), 1)))
pcm = subprocess.run('timeout 3 parec -d mac-mic --format=s16le --rate=48000 --channels=1 --raw', shell=True, capture_output=True).stdout
a = array.array('h', pcm[:len(pcm) // 2 * 2][-96000:])
print('mic', round(math.sqrt(sum(x * x for x in a) / max(len(a), 1))))
stop = True
PY
)
r "bridges: a wrong token is refused" "grep -qx 'badtoken True' <<<\"\$BR\"" "camera and mic ports"
r "bridges: camera frames reach a PipeWire app" "[ \"\$(sed -n 's/^camera //p' <<<\"\$BR\")\" -gt 200 ]" "white frames, mean luma $(sed -n 's/^camera //p' <<<"$BR")"
r "bridges: mic sound reaches an app" "[ \"\$(sed -n 's/^mic //p' <<<\"\$BR\")\" -gt 4000 ]" "440 Hz tone, rms $(sed -n 's/^mic //p' <<<"$BR")"
case $ON in active*) ;; *) systemctl --user stop mac-camera;; esac
case $ON in *" active "*) ;; *) systemctl --user stop mac-mic;; esac

# --- a Flatpak app gets the GPU ---
APP=org.gnome.TextEditor  # any small app; its runtime carries the GL extension point
for _ in 1 2 3; do flatpak info --user $APP >/dev/null 2>&1 && break; timeout 400 flatpak install --user -y --noninteractive flathub $APP >/dev/null 2>&1 || sleep 10; done
FP=$(timeout 30 flatpak run --user --command=sh $APP -c 'ls /usr/lib/aarch64-linux-gnu/GL/host/lib/libvulkan_virtio.so 2>&1; ls -d /dev/dri/renderD128 2>&1' | tr '\n' ' ')
KW flatpak run --user $APP >/dev/null 2>&1 &
sleep 7; FPID=$(pgrep -u "$(id -u)" -f '(^|/)gnome-text-editor' | while read -r p; do grep -q libvulkan_virtio "/proc/$p/maps" 2>/dev/null && echo "$p"; done | head -1)
r "flatpak: an app renders with the Venus driver" "[ -n '$FPID' ]" "$FP pid ${FPID:-none}"
flatpak kill $APP 2>/dev/null
if rpm -q google-chrome-stable >/dev/null; then
  KW google-chrome-stable --user-data-dir=/tmp/og-chrome --no-first-run --no-default-browser-check --remote-debugging-port=9333 about:blank >/tmp/og-chrome.log 2>&1 &
  for _ in $(seq 20); do curl -s http://127.0.0.1:9333/json/version >/dev/null && break; sleep 1; done; sleep 3
  CG=$(pgrep -u "$(id -u)" -f 'type=gpu-process.*' | while read -r p; do grep -q libvulkan_virtio "/proc/$p/maps" 2>/dev/null && echo "$p"; done | head -1)
  r "chrome: opens, GPU process on Venus, no keyring dialog" "curl -s http://127.0.0.1:9333/json/version | grep -q Chrome && [ -n '$CG' ] && ! pgrep -xu $(id -u) 'gcr-prompter|kwalletd6|ksecretd'" "$(curl -s http://127.0.0.1:9333/json/version | sed -n 's/.*"Browser": "\(.*\)".*/\1/p') gpu pid ${CG:-none}"
  # animation rate inside Plasma against the Mac display's rate (a sleeping screen shows no frames: this then fails)
  echo '<body style="margin:0"><canvas id=c width=900 height=600></canvas><script>let n=0,t0=0,x=c.getContext("2d");function f(t){t0=t0||t;n++;x.fillStyle="hsl("+n+",80%,50%)";x.fillRect(0,0,900,600);t-t0<4000?requestAnimationFrame(f):document.title="FPS "+Math.round(1000*(n-1)/(t-t0))}setTimeout(()=>requestAnimationFrame(f),1000)</script>' > /tmp/og-raf.html
  curl -s -X PUT 'http://127.0.0.1:9333/json/new?file:///tmp/og-raf.html' >/dev/null
  for _ in $(seq 15); do sleep 1; FPS=$(curl -s http://127.0.0.1:9333/json/list | sed -n 's/.*"title": "FPS \([0-9]*\)".*/\1/p' | head -1); [ -n "$FPS" ] && break; done
  HZ=$(timeout 10 qdbus-qt6 org.kde.KWin /KWin org.kde.KWin.supportInformation | sed -n 's/^Refresh Rate: //p' | head -1); HZ=$(( ${HZ:-60000} / 1000 ))
  if [ -n "${LOCKED:-}" ]; then echo "SKIP smooth: apps animate at the display's full rate: the Mac's screen is locked, Plasma draws nothing [1 checks]"
  else r "smooth: apps animate at the display's full rate" "[ '${FPS:-0}' -ge $(( HZ * 9 / 10 )) ]" "${FPS:-0} fps on a $HZ Hz display"; fi
  pkill -u "$(id -u)" -f 'user-data-dir=/tmp/og-chrome'; sleep 1; rm -rf /tmp/og-chrome
else echo "SKIP chrome: not installed (extra) [0 checks]"; fi
