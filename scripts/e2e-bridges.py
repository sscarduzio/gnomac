#!/usr/bin/python3
# The machine's part of e2e-bridges.sh: the camera's and the microphone's services through what happens to them in a day: apps come and go,
# the Mac reconnects, the sound system restarts or hangs, the desktop opens after Gnomac connected. Gnomac's place is taken by Mac(): a made-up
# picture and tone, sent only while a service says it is in use, as Gnomac does. Nothing of the Mac's.
import array, atexit, importlib.util, math, os, re, subprocess, threading, time
HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location('camera', f'{HERE}/e2e-camera.py')
cam = importlib.util.module_from_spec(spec); spec.loader.exec_module(cam)
from fakemac import WHITE, FakeMac, frame, picture  # noqa: E402 (its folder is known since e2e-camera.py)
sh, UID = cam.sh, cam.UID
for v in [v for v in os.environ if v.startswith(('PIPEWIRE_', 'PULSE_'))]:
    del os.environ[v]  # an `orb` shell's lead to OrbStack's sound, and so to the Mac's real microphone
os.environ.update(XDG_RUNTIME_DIR=cam.RUN, DBUS_SESSION_BUS_ADDRESS=f'unix:path={cam.RUN}/bus')
RATE = 48000


def sine(hertz, seconds):
    return array.array('h', (int(12000 * math.sin(2 * math.pi * hertz * i / RATE)) for i in range(int(RATE * seconds)))).tobytes()


class Mac:
    """Gnomac's end of one bridge."""
    def __init__(self, what):
        self.what, self.told, self.sock, self.hertz, self.wait, self.mute, self.late = what, [], None, 440, 0, False, 0
        self.white = frame(picture(WHITE))

    def on(self):
        return bool(self.told) and self.told[-1][1] == '1'

    def run(self, s):
        self.sock = s
        threading.Thread(target=self.send, args=(s,), daemon=True).start()
        try:
            while (d := s.recv(1)):
                self.told.append((time.time(), d.decode()))
        except OSError:
            pass
        self.sock = None; self.told.append((time.time(), '-'))  # the device goes off with the connection

    def send(self, s):
        try:
            while self.sock is s:
                if not self.on():
                    time.sleep(.005); continue
                time.sleep(self.late)  # a real microphone takes a while to start
                t = time.time(); n, tone = 0, sine(self.hertz, 1)
                while self.sock is s and self.on():
                    if self.what == 'camera':
                        s.sendall(self.white); every = 1 / 30
                    else:
                        s.sendall(frame(bytes(1920) if self.mute else tone[n % 50 * 1920:n % 50 * 1920 + 1920])); every = .02
                    n += 1
                    if self.wait:  # the network, or the Mac, pauses; then everything comes at once
                        time.sleep(self.wait); self.wait = 0
                    time.sleep(max(0, t + n * every - time.time()))
        except OSError:
            pass

    def ms(self, t, want, end):
        """How long after t it was told `want` ('1', '0', '-'; 'off': either of the last two), in ms; None: not within `end` s from now."""
        end += time.time()
        while True:
            for at, d in self.told[:]:
                if at >= t and (d == want or want == 'off' and d in '0-'):
                    return round((at - t) * 1000)
            if time.time() > end:
                return None
            time.sleep(.005)

    def drop(self):
        if self.sock:
            self.sock.shutdown(2)


APP = {'camera': 'gst-launch-1.0 -q pipewiresrc target-object=mac-camera ! videoconvert ! fakesink sync=false',
       'mic': 'stdbuf -o0 pw-record --target mac-mic --rate 48000 --channels 1 --format s16 --latency 20ms --raw -'}  # unbuffered: else sound comes in lumps of 43 ms
NAME = {'camera': ('camera', 'mac-camera'), 'mic': ('microphone', 'mac-mic')}


def app(what, out=subprocess.DEVNULL):
    return subprocess.Popen(['bash', '-c', 'exec ' + APP[what]], stdout=out, stderr=subprocess.DEVNULL)


def end(p):
    p.kill(); p.wait()


def pw(sig):
    """The user's PipeWire, which apps use while the desktop is closed (and on Plasma always)."""
    sh(f'systemctl --user kill -s {sig} pipewire.service')


def node(name):
    try:
        return name + ':' in subprocess.run(['pw-link', '-o'], capture_output=True, text=True, timeout=3).stdout
    except subprocess.TimeoutExpired:
        return False


def both(end):
    """Seconds until both devices are there (None: not within `end`)."""
    t = time.time()
    while time.time() < t + end:
        if node('mac-camera') and node('mac-mic'):
            return round(time.time() - t, 1)
        time.sleep(.2)


def main_pid(name):
    return int(sh(f'systemctl --user show {name} -p MainPID --value') or 0)


def threads(name):
    p = main_pid(name)
    return len(os.listdir(f'/proc/{p}/task')) if p else 0


def cpu(name):
    p = sh(f'systemctl --user show {name} -p ControlGroup --value')
    return int(re.search(r'usage_usec (\d+)', open(f'/sys/fs/cgroup{p}/cpu.stat').read()).group(1))


def limit(ms, most):
    return ms is not None and ms <= most


def bridge(mac):
    port, (what, name) = mac.what, NAME[mac.what]
    # apps come and go
    t = time.time(); a = app(port); on = mac.ms(t, '1', 5)
    cam.check(f'{what}: an app opens it, and the Mac is told', limit(on, 1500), on)
    b = app(port); time.sleep(1.5); end(a); time.sleep(2.5)
    cam.check(f'{what}: one of two apps closes: it stays on', mac.on(), mac.told[-3:])
    t = time.time(); end(b); off = mac.ms(t, '0', 5)
    cam.check(f'{what}: the last one closes: off', limit(off, 1000), off)
    # the Mac reconnects
    a = app(port); time.sleep(2); t = time.time(); mac.drop(); again = mac.ms(t + .5, '1', 8)
    cam.check(f'{what}: the Mac reconnects while an app uses it: on again', limit(again, 3000), again)
    end(a); time.sleep(1.5); before = threads(name)
    for _ in range(4):
        mac.drop(); time.sleep(2.5)
    cam.check(f'{what}: reconnecting leaves no threads behind', threads(name) <= before, [before, threads(name)])
    u = cpu(name); time.sleep(20); idle = (cpu(name) - u) / 20 / 1e4
    cam.check(f'{what}: idle, it costs under 0.3% of a core', idle < .3, f'{idle:.2f}%')
    print(f'  {what}: on after {on} ms, off after {off} ms, {again} ms after a reconnect; idle {idle:.2f}% of a core')


def outages(mac):
    """With the desktop closed: the sound system hangs, then dies."""
    port, (what, _) = mac.what, NAME[mac.what]
    a = app(port); time.sleep(3); on = mac.on(); t = time.time(); pw('STOP'); hung = mac.ms(t, 'off', 14); pw('CONT'); end(a)
    cam.check(f'{what}: the sound system hangs: it does not stay on', on and limit(hung, 9000), [on, hung])
    both(14); time.sleep(3)
    a = app(port); time.sleep(3); on = mac.on(); t = time.time(); pw('KILL'); died = mac.ms(t, 'off', 14); end(a)
    cam.check(f'{what}: the sound system dies while it is used: off', on and limit(died, 3500), [on, died])
    print(f'  {what}: off {hung} ms after the sound system hung, {died} ms after it died')
    both(14); time.sleep(3)


def rms(d):
    return math.sqrt(sum(x * x for x in d) / len(d)) if len(d) else 0


def tone(d):
    """The pitch, by counting where it crosses zero."""
    return round(sum(a < 0 <= b for a, b in zip(d, d[1:])) * RATE / len(d)) if len(d) else 0


def record(mac, seconds, wait=0):
    """What an app hears; `wait`: the Mac stalls for so long in the middle."""
    p, got, t = app('mic', subprocess.PIPE), bytearray(), time.time()
    os.set_blocking(p.stdout.fileno(), False)
    while time.time() < t + seconds:
        got += p.stdout.read() or b''
        if wait and time.time() > t + seconds / 2:
            mac.wait, wait = wait, 0
        time.sleep(.005)
    end(p)
    return array.array('h', bytes(got[:len(got) & ~1]))


def delays(mac):
    """How late an app hears the Mac, in ms: before and 2 s after the Mac stalled for 0.4 s."""
    p = app('mic', subprocess.PIPE); os.set_blocking(p.stdout.fileno(), False); time.sleep(2)

    def once():
        p.stdout.read(); mac.mute, t, last, ms = True, time.time(), array.array('h'), None
        while ms is None and time.time() < t + 3:
            d = p.stdout.read() or b''
            last = (last + array.array('h', d[:len(d) & ~1]))[-960:]
            if len(last) == 960 and rms(last) < 500:
                ms = round((time.time() - t) * 1000)
            time.sleep(.002)
        mac.mute = False; time.sleep(1)
        return ms
    first = once(); mac.wait = .4; time.sleep(2.5); second = once(); end(p)
    return first, second


def sound(mac):
    # three tries: PipeWire alone, fed from a file, also has a gap of some 40 ms now and then
    heard = []
    while len(heard) < 3 and not (heard and 430 < heard[-1][0] < 450 and heard[-1][1] > 4000):
        a = record(mac, 3)[RATE:2 * RATE]; heard.append([tone(a), round(rms(a))])
    if len(heard) > 1:
        print('WARNING microphone: the sound was clean only in recording', len(heard), heard)
    cam.check('microphone: the sound arrives', 430 < heard[-1][0] < 450 and heard[-1][1] > 4000, heard)
    first, second = delays(mac)
    cam.check('microphone: its delay recovers after the Mac stalled', limit(first, 80) and limit(second, 80), [first, second])
    heard = []  # three tries again: what a stall breaks stays broken
    while len(heard) < 3 and not (heard and 430 < heard[-1][0] < 450 and heard[-1][1] > 4000):
        b = record(mac, 5, wait=.4)[3 * RATE + RATE // 2:4 * RATE + RATE // 2]; heard.append([tone(b), round(rms(b))])
    if len(heard) > 1:
        print('WARNING microphone: the sound after a stall was clean only in recording', len(heard), heard)
    cam.check('microphone: and the sound is clean again', 430 < heard[-1][0] < 450 and heard[-1][1] > 4000, heard)
    old = 0
    for i in range(4):  # each recording has a pitch of its own
        mac.late = .3 * (i % 2); mac.hertz = 440; time.sleep(1); record(mac, 1.5); mac.hertz = 1760; time.sleep(1); c = record(mac, 1.5)
        at = next((i for i, x in enumerate(c) if abs(x) > 1000), None)
        old += at is None or tone(c[at:at + 960]) < 1500
    mac.hertz, mac.late = 440, 0
    cam.check('microphone: a recording never starts with the end of the one before', old == 0, f'{old} of 4 did')
    print(f'  microphone: heard after {first} ms, {second} ms after a stall; {old} of 4 recordings started with the one before')


def since_shell(opening):
    """Seconds from the desktop's start until both devices are there (None: not within 11)."""
    shell = 'plasmashell' if cam.KDE else 'gnome-shell'
    while not sh(f'pgrep -xu {UID} {shell}'):
        time.sleep(.1)
    opening.append(both(11))


def main():
    atexit.register(cam.screen_off)
    # Gnomac runs and has connected; then the desktop opens
    sh('systemctl --user reset-failed mac-camera mac-mic; systemctl --user restart mac-camera mac-mic')
    macs = [Mac('camera'), Mac('mic')]
    FakeMac(lambda what, c: macs[what == 'mic'].run(c))
    t = both(14); cam.check('both devices are there with the desktop closed', t is not None)
    for how in 'opens', 'opens again':
        got = []; w = threading.Thread(target=since_shell, args=(got,), daemon=True); w.start()
        if how == 'opens':
            cam.screen()
        else:
            sh('systemctl --user start gnomac-session')
        w.join(60); cam.check(f'the desktop {how} after Gnomac connected: both devices are there within 11 s', got and got[0] is not None, got)
        print(f'  after {got and got[0]} s')
        if how == 'opens':
            for m in macs:
                bridge(m)
            sound(macs[1])
        apps = [app(m.what) for m in macs]; time.sleep(3); on = [m.on() for m in macs]
        if how == 'opens again':
            cam.check('and both work', all(on), on)
        t = time.time(); sh('systemctl --user stop gnomac-session'); [end(a) for a in apps]
        off = [m.ms(t, 'off', 8) for m in macs]
        cam.check('the desktop closes: both are off' + (' again' if 'again' in how else ''), None not in off, off)
        t = both(11); cam.check('and both devices are there for apps on the Mac' + (', again' if 'again' in how else ''), t is not None)
    for m in macs:
        outages(m)


if __name__ == '__main__':
    main()
