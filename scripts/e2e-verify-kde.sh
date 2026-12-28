# shellcheck shell=bash
# KDE Plasma checks, sourced by e2e-verify.sh on KDE machines (uses its r()). Behaviour where possible: real keys
# through the bridge into a real window, prefs applied while Plasma runs. Shut Down/Restart are in e2e.sh (they
# stop the machine).
XDG_RUNTIME_DIR=/run/user/$(id -u); DBUS_SESSION_BUS_ADDRESS=unix:path=$XDG_RUNTIME_DIR/bus
export XDG_RUNTIME_DIR DBUS_SESSION_BUS_ADDRESS
SUP=$(timeout 10 qdbus-qt6 org.kde.KWin /KWin org.kde.KWin.supportInformation 2>&1)
GL=$(sed -n 's/^OpenGL renderer string: //p' <<<"$SUP")
r "kwin: composites on the GPU" "grep -q 'Venus' <<<\"\$GL\"" "$GL"
r "kwin: Retina scale 2" "grep -qx 'Scale: 2' <<<\"\$SUP\"" "$(grep -E '^(Geometry|Scale|Refresh Rate):' <<<"$SUP" | tr '\n' ' ')"
r "kwin: no on-screen keyboard (closing Plasma would wait 15 s for it)" "! pgrep -xu $(id -u) plasma-keyboard && [ \"\$(systemctl --user show plasma-kwin_wayland -p TimeoutStopUSec --value)\" = 3s ]" "InputMethod is empty, 3 s at most"
r "session: Plasma runs under gnomac-session" "systemctl --user is-active -q gnomac-session && systemctl --user is-active -q plasma-kwin_wayland && systemctl --user is-active -q plasma-plasmashell" "units active"
WD=$(systemctl --user show-environment | sed -n 's/^WAYLAND_DISPLAY=//p')
r "session: apps started by systemd or D-Bus open inside Plasma" "[ -n \"\$WD\" ] && WAYLAND_DISPLAY=\$WD timeout 10 wayland-info | grep -q org_kde_plasma_shell" "WAYLAND_DISPLAY=$WD"
r "kwin: can pass video straight on (apps are offered no colour profiles: through.c)" "I=\$(WAYLAND_DISPLAY=\$WD timeout 10 wayland-info) && grep -q wl_compositor <<<\"\$I\" && ! grep -q wp_color_manager_v1 <<<\"\$I\"" "not offered"
r "kwin: can paint for an app that is slow when handed over (through.c)" "( S=_ZNK4KWin8ItemView16scanoutCandidateEv; for l in libkwin.so.6 libgnomac-title.so; do for s in \$S _ZNK4KWin13RenderJournal6resultEv; do nm -D --defined-only /usr/lib64/\$l | grep -q \$s || exit 1; done; done ) && nm -D --defined-only /usr/lib64/libkwin.so.6 | grep -q _ZNK4KWin11SurfaceItem6bufferEv" "both have it"
r "kwin: starts pictures in time (through.c)" "nm -D --defined-only /usr/lib64/libkwin.so.6 | grep -q setPresentationSafetyMarginENSt6chrono8durationIl && nm -D --defined-only /usr/lib64/libgnomac-title.so | grep -q setPresentationSafetyMarginENSt6chrono8durationIl" "a fixed margin"
r "kwin: draws only what changed (still.c knows this version)" "readlink -f /usr/lib64/libkwin.so.6 | grep -q 'libkwin.so.6.8.' && nm -D /usr/lib64/libgnomac-title.so | grep -q resetRepaints" "$(readlink -f /usr/lib64/libkwin.so.6)"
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
type_test() { # keys... -> what a focused terminal received
  rm -f /tmp/og-typed; KW konsole --separate --hide-menubar -e bash -c 'read -r l; echo "$l" > /tmp/og-typed' >/dev/null 2>&1 &
  sleep 4; bridge_key "$@" 28; sleep 1; cat /tmp/og-typed 2>/dev/null; kill %% 2>/dev/null; wait 2>/dev/null
}
T=$(type_test 21 35 42+30); r "keys: typed through the bridge, German layout" "[ \"\$T\" = zhA ]" "KEY_Y KEY_H Shift+KEY_A -> '$T'"
prefs 0 0 us+mac >/dev/null 2>&1; sleep 2
T=$(type_test 21 35 42+30); r "keys: same keys after switching to US, live" "[ \"\$T\" = yhA ]" "-> '$T'"
SCHEME=$(timeout 10 busctl --user call org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop org.freedesktop.portal.Settings ReadOne ss org.freedesktop.appearance color-scheme 2>&1)
r "prefs: back to light and normal text" "[ \"\$SCHEME\" != 'v u 1' ] && kreadconfig6 --group General --key font | grep -q 'Sans,10,'" "$SCHEME"
launcher
pkill -xu "$(id -u)" dolphin; sleep 1; bridge_key 125+18; sleep 4
r "keys: Super+E opens Dolphin" "pgrep -xu $(id -u) dolphin" "dolphin pid $(pgrep -xu "$(id -u)" dolphin | head -1)"
pkill -xu "$(id -u)" dolphin
r "clipboard: wl-copy / wl-paste inside Plasma" "KW wl-copy gnomac-clip && [ \"\$(KW timeout 5 wl-paste -n)\" = gnomac-clip ]" "round trip"

# --- camera and mic bridges: a fake Mac sends video and a tone with the token, an app records them ---
ON=$(systemctl --user is-active mac-camera mac-mic | tr '\n' ' ')
systemctl --user start mac-camera mac-mic; sleep 3
BR=$(GNOMAC_REPO=$GNOMAC_REPO timeout 60 python3 - <<'PY'
import array, math, os, subprocess, sys, time
sys.path.insert(0, os.environ['GNOMAC_REPO'] + '/scripts')
from fakemac import WHITE, FakeMac, frame, picture
stop, used = False, []
bad = FakeMac(lambda what, c: used.append(what), wrong=True)
time.sleep(4)
bad.close()
print('badtoken', bad.refused > 1 and not used)
tone = b''.join(int(12000 * math.sin(2 * math.pi * 440 * i / 48000)).to_bytes(2, 'little', signed=True) for i in range(4800))
def feed(what, c):
    d, dt = (frame(picture(WHITE)), .033) if what == 'camera' else (frame(tone), .098)
    while not stop:
        c.sendall(d)
        time.sleep(dt)
FakeMac(feed)
time.sleep(2)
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
r "bridges: a Mac with a wrong token is refused" "grep -qx 'badtoken True' <<<\"\$BR\"" "camera and mic helpers"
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
  chrome_on
  CG=$(pgrep -u "$(id -u)" -f 'type=gpu-process.*' | while read -r p; do grep -q libvulkan_virtio "/proc/$p/maps" 2>/dev/null && echo "$p"; done | head -1)
  r "chrome: opens, GPU process on Venus, no keyring dialog" "curl -s http://127.0.0.1:9333/json/version | grep -q Chrome && [ -n '$CG' ] && ! pgrep -xu $(id -u) 'gcr-prompter|kwalletd6|ksecretd'" "$(curl -s http://127.0.0.1:9333/json/version | sed -n 's/.*"Browser": "\(.*\)".*/\1/p') gpu pid ${CG:-none}"
  smooth
  chrome_off
else echo "SKIP chrome: not installed (extra) [0 checks]"; fi
