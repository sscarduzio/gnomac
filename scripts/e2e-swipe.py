#!/usr/bin/python3
# The machine's part of e2e-swipe.sh. A compositor without a screen (sway) stands where OrbStack is; in it, as in the Mac's window, KWin or
# GNOME's viewer; in that, Chrome. e2e-swipe (e2e-swipe.c) plays the trackpad.
import atexit, http.server, os, shutil, signal, subprocess, sys, tempfile, threading, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from cdp import Browser, js

SWIPE, STOCK = sys.argv[1], os.environ.get('STOCK')
KDE = os.path.exists('/usr/bin/kwin_wayland')
T = tempfile.mkdtemp(prefix='e2e-swipe-')
# The session's environment: without it nothing draws on the GPU
session = dict(l.split('=', 1) for l in subprocess.run(['env', '-i', 'bash', '-c', 'set -a; . "$0"; env -0', os.path.expanduser('~/.config/gnomac/session.env')],
                                                       capture_output=True, text=True, check=True).stdout.split('\0') if l)
for k in 'PWD', 'SHLVL', '_', 'PATH':
    session.pop(k, None)
run = {**os.environ, **session, 'XDG_RUNTIME_DIR': f'/run/user/{os.getuid()}', 'WLR_BACKENDS': 'headless', 'WLR_LIBINPUT_NO_DEVICES': '1'}
for k in 'WAYLAND_DISPLAY', 'DISPLAY', 'SWAYSOCK':
    run.pop(k, None)
started = []


def start(*args, env):
    started.append(subprocess.Popen(args, env=env, stdout=open(f'{T}/{len(started)}.log', 'w'), stderr=subprocess.STDOUT, start_new_session=True))


def end():
    for p in reversed(started):
        try:
            os.killpg(p.pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
    time.sleep(1)
    if not os.environ.get('KEEP'):
        shutil.rmtree(T, ignore_errors=True)
    else:
        print('kept', T)


atexit.register(end)


def socket(name, seconds=30):
    for _ in range(seconds * 2):
        if os.path.exists(f"{run['XDG_RUNTIME_DIR']}/{name}"):
            return name
        time.sleep(.5)
    sys.exit(f'FAIL no {name}: see {T}')


before = set(os.listdir(run['XDG_RUNTIME_DIR']))
with open(f'{T}/sway', 'w') as f:
    f.write('output HEADLESS-1 resolution 1440x900\ndefault_border none\nxwayland disable\n')
start('sway', '-c', f'{T}/sway', env=run)
for _ in range(40):
    time.sleep(.5)
    new = [n for n in set(os.listdir(run['XDG_RUNTIME_DIR'])) - before if n.startswith('wayland-') and not n.endswith('.lock')]
    if new:
        break
else:
    sys.exit(f'FAIL the compositor without a screen did not start: see {T}')
host = {**run, 'WAYLAND_DISPLAY': new[0]}
inner = f'e2e-swipe-{os.getpid()}'
if KDE:
    start('dbus-run-session', '--', 'kwin_wayland', '--width', '1440', '--height', '900', '--no-lockscreen', '--socket', inner,
          env={**host, 'LD_PRELOAD': '' if STOCK else 'libgnomac-title.so', 'XDG_CURRENT_DESKTOP': 'KDE', 'ORB_NO_RGB10': '1'})
else:
    # the patched viewer over mutter's, as gnome-session.sh does it
    viewer = [] if STOCK else ['sudo', '-n', '--preserve-env', 'unshare', '-m', '--propagation', 'slave', 'bash', '-c',
                               'mount --bind /opt/gnomac/mdk/mutter-devkit /usr/libexec/mutter-devkit && exec setpriv --reuid="$0" --regid="$1" --init-groups env HOME="$2" PATH="$3" "${@:4}"',
                               str(os.getuid()), str(os.getgid()), os.environ['HOME'], os.environ['PATH']]
    start(*viewer, 'dbus-run-session', '--', 'bash', '-c', f'pipewire & sleep 1; wireplumber & sleep 1; exec gnome-shell --devkit --wayland --no-x11 --wayland-display={inner}', env=host)
socket(inner)
time.sleep(3 if KDE else 8)

os.makedirs(f'{T}/www')
for n in 'one', 'two', 'three':
    with open(f'{T}/www/{n}.html', 'w') as f:
        f.write(f'<title>{n}</title><body style="margin:0;height:90000px"><h1>{n}</h1><script>wheels=[];addEventListener("wheel",e=>wheels.push([e.deltaX,e.deltaY,e.timeStamp]))</script>')
with open(f'{T}/www/table.html', 'w') as f:
    f.write('<title>table</title><body style="margin:0"><div id=t style="width:100vw;height:100vh;overflow-x:scroll"><div style="width:9000px;height:90vh;background:linear-gradient(90deg,red,blue)"></div></div>')
site = http.server.ThreadingHTTPServer(('127.0.0.1', 0), type('Q', (http.server.SimpleHTTPRequestHandler,), {
    '__init__': lambda s, *a: http.server.SimpleHTTPRequestHandler.__init__(s, *a, directory=f'{T}/www'), 'log_message': lambda *a: None}))
threading.Thread(target=site.serve_forever, daemon=True).start()
base = f'http://127.0.0.1:{site.server_port}'
b = Browser(9381, ['google-chrome-stable', f'--user-data-dir={T}/chrome', '--no-first-run', '--no-default-browser-check', '--password-store=basic',
                   '--ozone-platform=wayland', '--start-maximized', f'{base}/one.html'], {**run, 'WAYLAND_DISPLAY': inner})
atexit.register(b.close)
time.sleep(3)
p = b.page(base)


def go(name):
    p.call('Page.navigate', url=f'{base}/{name}.html')  # by the person: Chrome's way back skips pages a script opened
    time.sleep(1.5)


def swipe(dx, dy, *kind):
    subprocess.run([SWIPE, str(dx), str(dy), *kind], env=host, check=True)
    time.sleep(2)


def check(what, want, got):
    print(f'PASS {what}' if want(got) else f'FAIL {what}: {got}', flush=True)


here = lambda: js(p, 'document.title')
# As OrbStack passes it on: a negative distance is content moving right, the way to the page before
swipe(0, 0)  # the pointer arrives: Chrome learns of it while the page is still settling
if not KDE:  # the pointer came from the corner, which opens the overview: there a swipe changes the workspace
    pid = subprocess.run(['pgrep', '-f', f'^gnome-shell .*{inner}'], capture_output=True, text=True).stdout.split()[0]
    with open(f'/proc/{pid}/environ') as f:
        bus = next(e for e in f.read().split('\0') if e.startswith('DBUS_SESSION_BUS_ADDRESS='))
    overview = lambda f, *v: subprocess.run(['env', bus, 'gdbus', 'call', '--session', '-d', 'org.gnome.Shell', '-o', '/org/gnome/Shell', '-m',
                                             f'org.freedesktop.DBus.Properties.{f}', 'org.gnome.Shell', 'OverviewActive', *v], capture_output=True, text=True).stdout
    for _ in range(15):
        overview('Set', '<false>')
        time.sleep(1)
        if 'false' in overview('Get'):
            break
    else:
        sys.exit("FAIL GNOME's overview does not close")
    swipe(0, 0)
go('two')
go('three')
swipe(-700, 0); check('two fingers, content to the right: the page before', lambda g: g == 'two', here())
swipe(700, 0); check('two fingers, content to the left: the page after', lambda g: g == 'three', here())
swipe(-20, 0); check('a short one stays', lambda g: g == 'three', here())
swipe(-2, 0, 'wheel'); check("a mouse's wheel turned sideways stays", lambda g: g == 'three', here())
js(p, 'wheels.length = 0')
swipe(0, 300)
check('up and down scrolls the page', lambda g: g > 290, js(p, 'scrollY'))
check('and it runs on after the fingers, down for 0.24 s, lift', lambda g: g > 400, js(p, 'wheels.length && Math.round(wheels.at(-1)[2] - wheels[0][2])'))
js(p, 'scrollTo(0, 0)')
time.sleep(.5)
swipe(0, 3, 'wheel'); check('so does the wheel, step by step', lambda g: g >= 150, js(p, 'scrollY'))
go('table')
swipe(700, 0); left = js(p, 't.scrollLeft'); check('a wide table scrolls sideways', lambda g: g[0] == 'table' and g[1] > 500, [here(), left])
swipe(-500, 0); check('and back, without leaving the page', lambda g: g[0] == 'table' and g[1] < left, [here(), js(p, 't.scrollLeft')])
