#!/usr/bin/python3
# The machine's part of e2e-camera.sh: the machine's own desktop, opened in a compositor without a screen (sway) where OrbStack's
# window would be; in it Chrome, started from its launcher, on a page that opens the camera and the microphone. Gnomac's place is taken by
# feed(): three colours in turn and a 440 Hz tone, nothing of the Mac's.
import atexit, http.server, json, math, os, queue, re, shlex, subprocess, sys, threading, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from fakemac import BLUE, GREEN, RED, FakeMac, frame, picture  # noqa: E402

UID, HOME = os.getuid(), os.path.expanduser('~')
RUN = f'/run/user/{UID}'
KDE, OMARCHY = os.path.exists('/usr/bin/kwin_wayland'), os.path.exists('/usr/share/omarchy')
GNOME = not (KDE or OMARCHY)
SHELL = 'plasmashell' if KDE else 'quickshell' if OMARCHY else 'gnome-shell'
APPS = f'{HOME}/.local/share/applications'
CHROME, WHATSAPP = f'{APPS}/google-chrome.desktop', f'{APPS}/chrome-web.whatsapp.com__-Default.desktop'
if os.path.exists('/usr/share/omarchy'):  # its own launchers
    CHROME, WHATSAPP = '/usr/share/applications/google-chrome.desktop', f'{APPS}/WhatsApp.desktop'
SITE = 'http://localhost:8766'
WISH = '/tmp/e2e-camera.wish'  # not in a shared folder: the machine sees a file the Mac removed there for a while longer
sh = lambda c, **k: subprocess.run(c, shell=True, capture_output=True, text=True, **k).stdout.strip()

PAGE = '''<!doctype html><title>camera test</title><h1>camera test</h1><video id=v autoplay muted playsinline></video><canvas id=c width=16 height=9></canvas><script>
const say = m => fetch('/r', {method: 'POST', body: JSON.stringify(m)}), rest = ms => new Promise(r => setTimeout(r, ms))
const devices = async () => (await navigator.mediaDevices.enumerateDevices()).map(d => d.kind + ':' + d.label)
addEventListener('load', async () => {
  await rest(3000)  // the window is up and in front by now
  await say({step: 'open'})
  try {
    // Chrome's first look for cameras after it started ends now and then before PipeWire has shown it any, also with 0.2.1's service: then once more
    let early = false
    const s = await navigator.mediaDevices.getUserMedia({video: true}).catch(async e => {
      if (e.name != 'NotFoundError') throw e
      early = true; await rest(1000); return navigator.mediaDevices.getUserMedia({video: true})
    })
    if (location.search == '?both') {  // by name, never the default: that may be the Mac's real one
      const mic = (await navigator.mediaDevices.enumerateDevices()).find(d => d.kind == 'audioinput' && d.label == 'Mac Microphone')
      if (mic) s.addTrack((await navigator.mediaDevices.getUserMedia({audio: {deviceId: {exact: mic.deviceId}, echoCancellation: false, noiseSuppression: false, autoGainControl: false}})).getAudioTracks()[0])
    }
    v.srcObject = s
    const m = {step: 'result', early, devices: await devices(), video: s.getVideoTracks()[0].label, colours: [], track: [], hertz: 0, loud: 0}
    // the same frames as Chrome gets them, whatever the desktop draws: black in `colours` alone means the screen stands still, not the camera
    const own = s.getVideoTracks()[0].clone(), frames = new MediaStreamTrackProcessor({track: own}).readable.getReader(), y = new OffscreenCanvas(16, 9).getContext('2d', {willReadFrequently: true});
    (async () => { for (let f; (f = (await frames.read()).value); f.close()) { y.drawImage(f, 0, 0, 16, 9); m.track.push([...y.getImageData(8, 4, 1, 1).data].slice(0, 3)) } })()
    let fft, ctx
    if (s.getAudioTracks().length) {
      ctx = new AudioContext(); fft = ctx.createAnalyser(); fft.fftSize = 8192; ctx.createMediaStreamSource(s).connect(fft); m.audio = s.getAudioTracks()[0].label
    }
    const x = c.getContext('2d', {willReadFrequently: true})
    for (let i = 0; i < 28; i++) {
      await rest(100)
      x.drawImage(v, 0, 0, 16, 9); const p = x.getImageData(8, 4, 1, 1).data
      m.colours.push([p[0], p[1], p[2]])
      if (fft) { const f = new Float32Array(fft.frequencyBinCount); fft.getFloatFrequencyData(f); const k = f.indexOf(Math.max(...f)); if (f[k] > m.loud || !m.loud) { m.loud = f[k]; m.hertz = k * ctx.sampleRate / fft.fftSize } }
    }
    own.stop()
    await say(m)
    await fetch('/wait')
    s.getTracks().forEach(t => t.stop())
    await say({step: 'closed'})
  } catch (e) { await say({step: 'result', error: e.name, devices: await devices()}) }
})</script>'''

heard, go_on = queue.Queue(), threading.Event()


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == '/wait':
            go_on.wait(60)
        self.send_response(200); self.send_header('Content-Type', 'text/html'); self.end_headers()
        self.wfile.write(PAGE.encode() if self.path.startswith('/cam') else b'')

    def do_POST(self):
        heard.put(json.loads(self.rfile.read(int(self.headers['Content-Length']))))
        self.send_response(200); self.end_headers()

    def log_message(self, *a):
        pass


def hear(step, seconds):
    end = time.time() + seconds
    while time.time() < end:
        try:
            m = heard.get(timeout=max(.1, end - time.time()))
        except queue.Empty:
            break
        if m['step'] == step:
            return m
    return None


def unit(name, *cmd, env=()):
    subprocess.run(['systemctl', '--user', 'stop', name], capture_output=True)
    subprocess.run(['systemd-run', '--user', '--quiet', '--collect', '--unit', name, *(f'--setenv={e}' for e in env), *cmd], check=True)


DROPIN = f"{RUN}/systemd/user/{'omarchy-hyprland' if OMARCHY else 'gnomac-session'}.service.d"  # who opens the desktop's window


# Hyprland takes nothing below version 6 of xdg_wm_base, which OrbStack has and sway hasn't. Behind Gnomac's own helper (guest/omarchy/window.c)
OLDER = '''#define _GNU_SOURCE
#include <dlfcn.h>
#include <string.h>
#include <wayland-client.h>
struct wl_proxy *wl_proxy_marshal_array_flags(struct wl_proxy *p, uint32_t op, const struct wl_interface *i, uint32_t v, uint32_t f, union wl_argument *a) {
    if (!strcmp(wl_proxy_get_class(p), "wl_registry") && !strcmp(a[1].s, "xdg_wm_base")) v = a[2].u = 5;
    return ((__typeof__(&wl_proxy_marshal_array_flags))dlsym(RTLD_NEXT, "wl_proxy_marshal_array_flags"))(p, op, i, v, f, a);
}
'''


def screen():
    """The machine's desktop, as gnomac-session.service opens it, but on a screen nobody sees. Returns that screen's name."""
    if sh('systemctl --user is-active gnomac-session') == 'active':
        sys.exit('FAIL the desktop is open: close it first')
    with open(f'{RUN}/e2e-sway', 'w') as f:
        f.write('output HEADLESS-1 resolution 1440x900\ndefault_border none\nxwayland disable\n')
    before = set(os.listdir(RUN))
    session = sh(f'set -a; . {HOME}/.config/gnomac/session.env; env').splitlines()
    keep = [e for e in session if re.match(r'(VK_|MESA_|ANGLE_|GSK_|QSG_)', e)]
    unit('e2e-screen', 'env', '-u', 'WAYLAND_DISPLAY', '-u', 'DISPLAY', 'sway', '-c', f'{RUN}/e2e-sway', env=[*keep, 'WLR_BACKENDS=headless', 'WLR_LIBINPUT_NO_DEVICES=1'])
    for _ in range(40):
        time.sleep(.5)
        new = [n for n in set(os.listdir(RUN)) - before if re.fullmatch(r'wayland-\d+', n)]
        if new:
            break
    else:
        sys.exit('FAIL no compositor without a screen')
    if OMARCHY:  # it takes the layout for Gnomac's keys from the screen's keyboard, which the Mac always has: one that types nothing for an hour
        sh('command -v wtype || sudo -n pacman -S --noconfirm wtype')
        unit('e2e-keyboard', 'wtype', '-s', '3600000', env=[f'WAYLAND_DISPLAY={new[0]}'])
    os.makedirs(DROPIN, exist_ok=True)
    with open(f'{RUN}/e2e-session.env', 'w') as f:
        f.write(f'WAYLAND_DISPLAY={new[0]}\n')
        if OMARCHY:
            subprocess.run(['cc', '-shared', '-fPIC', '-xc', '-', '-o', f'{RUN}/e2e-older.so'], input=OLDER, text=True, check=True)
            f.write(f'LD_PRELOAD="libgnomac-window.so {RUN}/e2e-older.so"\n')
    with open(f'{DROPIN}/e2e.conf', 'w') as f:  # after the other files: the last one counts
        f.write(f'[Service]\nEnvironmentFile={RUN}/e2e-session.env\n')
    sh('systemctl --user daemon-reload; systemctl --user start gnomac-session')
    for _ in range(60):
        time.sleep(1)
        if sh(f"pgrep -xu {UID} {SHELL}"):
            break
    time.sleep(10)
    if GNOME:  # it opens in its overview, where no app is in front
        ov = lambda how, *a: subprocess.run(['gdbus', 'call', '--session', '--dest', 'org.gnome.Shell', '--object-path', '/org/gnome/Shell', '--method',
                                             'org.freedesktop.DBus.Properties.' + how, 'org.gnome.Shell', 'OverviewActive', *a], env=desk(), capture_output=True, text=True).stdout
        for _ in range(20):  # while it still starts, it comes back
            ov('Set', '<false>')
            time.sleep(1.5)
            if 'false' in ov('Get'):
                break
        else:
            sys.exit("FAIL GNOME's overview does not close")
    return new[0]


def screen_off():
    quit_chrome()
    for u in 'gnomac-session', 'e2e-keyboard', 'e2e-screen', 'mac-camera', 'mac-mic':  # one by one: one that isn't there would keep the others running
        sh(f'systemctl --user stop {u}')
    for f in f'{DROPIN}/e2e.conf', f'{RUN}/e2e-session.env', f'{RUN}/e2e-sway', f'{RUN}/e2e-older.so':
        if os.path.exists(f):
            os.remove(f)
    sh('systemctl --user daemon-reload')
    sh('sudo -n rm -f /etc/opt/chrome/policies/managed/e2e-camera.json')


def gnomac(what):
    """Mac Camera switched "on" or "off" with Gnomac's own command, on the Mac: e2e-lib.sh does it when it finds the wish."""
    with open(f'{WISH}.new', 'w') as f:
        f.write(what)
    os.rename(f'{WISH}.new', WISH)
    for _ in range(100):
        time.sleep(.3)
        if not os.path.exists(WISH):
            return
    sys.exit(f'FAIL nobody switched Mac Camera {what}')


def desk():
    e = dict(v.split('=', 1) for v in open(f"/proc/{sh(f'pgrep -xu {UID} {SHELL}').split()[0]}/environ").read().split('\0') if '=' in v)
    if GNOME:
        e['WAYLAND_DISPLAY'] = 'gnome-wl'
    # all of it and nothing of ours: an `orb` shell's variables lead to OrbStack's sound, and so to the Mac's real microphone
    e.pop('DISPLAY', None)
    return e


def quit_chrome():
    sh(f'pkill -TERM -xu {UID} chrome')
    for _ in range(20):
        if not sh(f'pgrep -xu {UID} chrome'):
            return
        time.sleep(.5)


def launch(entry, page='/cam?both'):
    """Chrome from this launcher, on the test's page. WhatsApp's opens web.whatsapp.com: the same command with the page's address. None: as from a terminal."""
    env = desk()
    go_on.clear()
    while not heard.empty():
        heard.get()
    if not entry:
        subprocess.Popen(['google-chrome-stable', SITE + page], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    elif entry == WHATSAPP:
        cmd = re.search(r'^Exec=(.*)$', open(entry).read(), re.M).group(1).replace('https://web.whatsapp.com/', SITE + page)
        subprocess.Popen(shlex.split(cmd), env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    else:
        subprocess.Popen(['gio', 'launch', entry, SITE + page], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)


def tone():
    return b''.join(int(12000 * math.sin(2 * math.pi * 440 * i / 48000)).to_bytes(2, 'little', signed=True) for i in range(4800))


class Feed:
    """Gnomac's place: made-up picture and sound, and what the machine says about being used."""
    def __init__(self):
        self.stop, self.told = False, []
        jobs = {'camera': ([frame(picture(c)) for c in (RED, GREEN, BLUE)], .033), 'mic': ([frame(tone())], .1)}

        def handle(what, c):
            if what == 'camera':
                threading.Thread(target=self.listen, args=(c,), daemon=True).start()
            data, every = jobs[what]
            n, t = 0, time.time()
            while not self.stop:
                c.sendall(data[n // 20 % len(data)])
                n += 1
                time.sleep(max(0, t + n * every - time.time()))
        self.mac = FakeMac(handle)

    def close(self):
        self.stop = True
        self.mac.close()

    def listen(self, s):
        try:
            while (d := s.recv(1)):
                self.told.append(d.decode())
        except OSError:
            pass

    def says(self, want, seconds=6):
        for _ in range(seconds * 10):
            if self.told and self.told[-1] == want:
                return True
            time.sleep(.1)
        return False


def key(*names):
    subprocess.run(['bash', os.path.join(os.path.dirname(os.path.abspath(__file__)), 'bridge-key.sh'), *names], check=True, capture_output=True)
    time.sleep(1)


def answer(new=None):
    """What the desktop remembers about Chrome and the camera ("yes", "no" or nothing); new='forget' clears it."""
    store = ['gdbus', 'call', '--session', '--dest', 'org.freedesktop.impl.portal.PermissionStore', '--object-path', '/org/freedesktop/impl/portal/PermissionStore',
             '--method', 'org.freedesktop.impl.portal.PermissionStore.']
    if new == 'forget':
        subprocess.run([*store[:-1], store[-1] + 'DeletePermission', 'devices', 'camera', 'google-chrome'], env=desk(), capture_output=True)
    m = re.search(r"'google-chrome': \['(\w+)'\]", subprocess.run([*store[:-1], store[-1] + 'Lookup', 'devices', 'camera'], env=desk(), capture_output=True, text=True).stdout)
    return m and m.group(1)


def start():
    """Everything up to the page: the desktop, Gnomac's stand-in, the site. Chrome's own question about the site is answered by a policy; the desktop's is the test's."""
    atexit.register(screen_off)
    # a profile that was started before: a new one shows Google's terms first, which are for a person to accept
    os.makedirs(f'{HOME}/.config/google-chrome', exist_ok=True)
    open(f'{HOME}/.config/google-chrome/First Run', 'a').close()
    if not os.path.exists(f'{HOME}/.config/google-chrome/Local State'):  # where the opening desktop switches the camera on
        open(f'{HOME}/.config/google-chrome/Local State', 'w').write('{}')
    sh('systemctl --user start mac-mic')  # before the desktop, as when Gnomac runs already: it must live through that
    host = screen()
    gnomac('on')
    sh("sudo -n mkdir -p /etc/opt/chrome/policies/managed; echo '{\"VideoCaptureAllowedUrls\": [\"%s\"], \"AudioCaptureAllowedUrls\": [\"%s\"], \"DefaultSearchProviderEnabled\": false}' | sudo -n tee /etc/opt/chrome/policies/managed/e2e-camera.json" % (SITE, SITE))
    time.sleep(4)
    srv = http.server.ThreadingHTTPServer(('127.0.0.1', 8766), Site)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    return host, Feed()


def check(what, good, got=''):
    print(f'PASS {what}' if good else f'FAIL {what}: {got}', flush=True)


def seen(m):
    """The made-up picture and sound, as the page got them."""
    m = m or {'error': 'the page said nothing'}
    if m.get('early'):
        print('WARNING Chrome found no camera at its first try, and found it a second later', flush=True)
    near = lambda c: next((n for n, w in (('red', (232, 0, 1)), ('green', (20, 255, 9)), ('blue', (2, 0, 239))) if all(abs(a - b) < 40 for a, b in zip(c, w))), None)
    names, track = ([near(c) for c in m.get(k, [])] for k in ('colours', 'track'))
    return {'video': m.get('video'), 'audio': m.get('audio'), 'error': m.get('error'), 'colours': sorted({n for n in names if n}), 'other': names.count(None), 'track': sorted({n for n in track if n}), 'hertz': round(m.get('hertz', 0))}


ALL = {'video': 'Mac Camera', 'audio': 'Mac Microphone', 'error': None, 'colours': ['blue', 'green', 'red'], 'track': ['blue', 'green', 'red']}
works = lambda g: all(g[k] == v for k, v in ALL.items()) and g['other'] < 6 and 430 < g['hertz'] < 450


def opened(entry):
    """Starts Chrome and waits until the page asks for the camera; then what it says without anyone answering the desktop."""
    quit_chrome()
    launch(entry)
    if not hear('open', 30):  # something else may be in front, and the next key would answer that
        sys.exit("FAIL the page did not open: no key is pressed")
    return hear('result', 7)


def allow():
    key(*(['28'] if KDE else ['15', '28']))


def main():
    host, feed = start()
    answer('forget')
    # 1. the first time: the desktop asks
    early = opened(CHROME)
    check('Chrome from its launcher: the desktop asks about the camera, the first time', not early, seen(early))
    if not early:
        allow()
    m = early or hear('result', 12)
    g = seen(m)
    check('allowed: Mac Camera and Mac Microphone are listed', m and {'videoinput:Mac Camera', 'audioinput:Mac Microphone'} <= set(m['devices']), m and m['devices'])
    check("allowed: the Mac's picture, as it changes, and its sound arrive", works(g), g)
    check('the Mac is told that the camera is in use', feed.says('1', 3), feed.told)
    go_on.set()
    hear('closed', 5)
    check('and that it is not, once the page closes it: the light goes off', '1' in feed.told and feed.says('0'), feed.told)
    # 2. from then on it does not, however Chrome starts
    for what, entry in ('Chrome started again', CHROME), ("WhatsApp's launcher", WHATSAPP), ('Chrome started without a launcher', None):
        g = seen(opened(entry))
        check(f'{what}: picture and sound, no question', works(g), g)
        go_on.set()
    # 3. no: nothing arrives, and Mac Camera off and on makes the desktop ask again
    def again(what):
        nonlocal feed
        feed.close()
        gnomac('off')
        gnomac('on')
        time.sleep(3)
        feed = Feed()
        time.sleep(2)
        early = opened(CHROME)
        if not early:
            allow()
        g = seen(early or hear('result', 12))
        check(f'{what}: Mac Camera off and on, and it asks again and works', not early and works(g), g)
    quit_chrome()
    answer('forget')
    if not opened(CHROME):
        key('1')
    g = seen(hear('result', 8))
    check('denied: the page gets no camera', g['error'] not in (None, 'the page said nothing') and answer() == 'no', [g, answer()])
    feed.close()
    feed = Feed()  # as when Gnomac starts, or the Mac wakes up
    time.sleep(1)
    kept = [answer()]
    feed.close()
    sh('systemctl --user restart mac-camera')
    time.sleep(3)
    feed = Feed()
    gnomac('on')  # it was on
    kept.append(answer())
    g = seen(opened(CHROME))
    check('the "no" holds when Gnomac connects again, its service restarts, or what is on is switched on: no question, no camera', kept == ['no', 'no'] and g['error'] == 'NotFoundError', [kept, g])
    again('denied')
    # 4. Chrome closed while the desktop still asks: that counts as no, though nobody said it
    quit_chrome()
    answer('forget')
    asked = not opened(CHROME)
    quit_chrome()
    time.sleep(1)
    print('  the desktop remembers, after Chrome closed on its question:', answer())
    key('1')
    again('closed while it asked') if asked else check('closed while it asked: Mac Camera off and on, and it asks again and works', False, 'it never asked')


if __name__ == '__main__':
    main()
