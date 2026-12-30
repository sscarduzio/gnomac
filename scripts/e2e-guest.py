#!/usr/bin/python3
# Runs in the machine, for e2e-import.sh: starts apps in the open desktop as their launchers do, lists the desktop's windows,
# and reads back what the imports brought. Usage: e2e-guest.py launch <x.desktop> <window's app id> | chrome | google <file> | t3 | webgl | windows
import json, os, shutil, sqlite3, subprocess, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from cdp import Browser, js
from gi.repository import Gio, GLib


def shell():
    """The desktop's environment: (is it GNOME, its variables)."""
    for name in 'gnome-shell', 'plasmashell', 'Hyprland':
        p = subprocess.run(['pgrep', '-xu', str(os.getuid()), name], capture_output=True, text=True).stdout.split()
        if p:
            e = dict(v.split('=', 1) for v in open(f'/proc/{p[0]}/environ').read().split('\0') if '=' in v)
            if name != 'plasmashell':
                e['WAYLAND_DISPLAY'] = os.environ.get('WAYLAND_DISPLAY', 'wayland-0')
            return name == 'gnome-shell', {k: e[k] for k in ('WAYLAND_DISPLAY', 'DBUS_SESSION_BUS_ADDRESS', 'XDG_RUNTIME_DIR', 'XDG_CURRENT_DESKTOP', 'XDG_SESSION_TYPE') if k in e}
    raise SystemExit('no desktop is open')


gnome, desk = shell()
env = {k: v for k, v in os.environ.items() if k != 'DISPLAY'} | desk


def windows():
    """[app id and title] of each window in the desktop, as the desktop itself lists them."""
    if shutil.which('hyprctl'):
        return [f"{w['class']} {w['title']}" for w in json.loads(subprocess.run(['hyprctl', '-i', '0', 'clients', '-j'], capture_output=True, text=True).stdout)]
    bus = Gio.DBusConnection.new_for_address_sync(desk['DBUS_SESSION_BUS_ADDRESS'], Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT |
                                                  Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION, None, None)
    call = lambda *a: bus.call_sync(*a, None, 0, 10000, None).unpack()
    if gnome:  # answers only the portals, by their bus name: be one of them
        for _ in range(20):
            if call('org.freedesktop.DBus', '/', 'org.freedesktop.DBus', 'RequestName', GLib.Variant('(su)', ('org.freedesktop.impl.portal.desktop.gtk', 4)))[0] in (1, 4):
                break
            subprocess.run(['pkill', '-f', 'libexec/xdg-desktop-portal-gtk'])
            time.sleep(.2)
        time.sleep(.5)  # GNOME takes note of who has the name
        w = call('org.gnome.Shell', '/org/gnome/Shell/Introspect', 'org.gnome.Shell.Introspect', 'GetWindows', None)[0]
        return [f"{x.get('app-id', '')} {x.get('wm-class', '')} {x.get('title', '')}" for x in w.values()]
    # a script in KWin calls back with the list
    got, node = [], Gio.DBusNodeInfo.new_for_xml('<node><interface name="e.e"><method name="Got"><arg type="s" direction="in"/></method></interface></node>')
    bus.register_object('/', node.interfaces[0], lambda *a: (got.append(a[5][0]), a[6].return_value(None)), None, None)
    name = f'e2e-{os.getpid()}-{time.time_ns()}'
    with open(f'/tmp/{name}.js', 'w') as f:
        f.write("callDBus('%s', '/', 'e.e', 'Got', workspace.windowList().filter(w => w.normalWindow || w.dialog)"
                ".map(w => w.desktopFileName + ' ' + w.resourceClass + ' ' + w.caption).join('\\n'))" % bus.get_unique_name())
    n = call('org.kde.KWin', '/Scripting', 'org.kde.kwin.Scripting', 'loadScript', GLib.Variant('(ss)', (f'/tmp/{name}.js', name)))[0]
    call('org.kde.KWin', f'/Scripting/Script{n}', 'org.kde.kwin.Script', 'run', None)
    end = time.time() + 5
    while not got and time.time() < end:
        GLib.MainContext.default().iteration(False)
        time.sleep(.02)
    call('org.kde.KWin', '/Scripting', 'org.kde.kwin.Scripting', 'unloadScript', GLib.Variant('(s)', (name,)))
    os.remove(f'/tmp/{name}.js')
    return got[0].splitlines() if got else ['KWin gave no list']


def launch(entry, app):
    """Its window is there within 60 s, and still 10 s later."""
    path = next(p for d in ('~/.local/share', '~/.local/share/flatpak/exports/share', '/usr/local/share', '/usr/share') if os.path.exists(p := os.path.expanduser(f'{d}/applications/{entry}')))
    log = open('/tmp/e2e-launch.log', 'w+')
    subprocess.Popen(['gio', 'launch', path], env=env, stdout=log, stderr=log, start_new_session=True)
    seen = lambda: [w for w in windows() if app.lower() in w.lower()]
    for _ in range(60):
        if seen():
            break
        time.sleep(1)
    time.sleep(10)
    w = seen()
    print(w or f'no window of {app}: {windows()}; it said: {open(log.name).read()[-1500:]}')
    return bool(w)


def chrome():
    """What Linux Chrome itself shows of the imported profile. (Of a copy: Chrome allows no debugging of its default folder.)"""
    d = '/tmp/e2e-chrome'
    shutil.rmtree(d, ignore_errors=True)
    shutil.copytree(os.path.expanduser('~/.config/google-chrome'), d, ignore=shutil.ignore_patterns('Singleton*', '*.before-import'))
    b = Browser(9379, ['google-chrome-stable', f'--user-data-dir={d}', '--no-first-run', '--no-default-browser-check',
                       '--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1', 'about:blank'], env)
    try:
        p = b.page('about:blank')
        cookies = {c['name']: c['value'] for c in p.call('Storage.getCookies')['cookies']}
        p.call('Page.navigate', url='chrome://bookmarks/')
        marks = js(p, "chrome.bookmarks.search('Gnomac e2e').then(b => b.map(x => x.url).sort())")
        p.call('Page.navigate', url='chrome://password-manager/passwords')
        time.sleep(2)
        logins = js(p, """chrome.passwordsPrivate.getCredentialGroups().then(async g => Object.fromEntries((await Promise.all(g.flatMap(x => x.entries).map(
            async e => [e.affiliatedDomains, await chrome.passwordsPrivate.requestPlaintextPassword(e.id, 'VIEW')]))).flatMap(([d, p]) => d.map(x => [x.name, p]))))""")
        p.call('Page.navigate', url='chrome://history/')
        time.sleep(3)
        text = js(p, "(function f(n){return [...n.childNodes].map(c => (c.shadowRoot ? f(c.shadowRoot) : '') + (c.nodeType == 3 ? c.data : f(c))).join(' ')})(document.body)")
        print(json.dumps({'cookies': cookies, 'bookmarks': marks, 'logins': logins, 'history': 'Gnomac e2e visited' in text}, sort_keys=True, ensure_ascii=False))
    finally:
        b.close()
        shutil.rmtree(d, ignore_errors=True)


def webgl():
    """A page with smooth edges that clears a part of its picture, for 6 s: Chrome's GPU process must live (Mesa's zink ended it)."""
    d = '/tmp/e2e-webgl'
    shutil.rmtree(d, ignore_errors=True)
    b = Browser(9381, ['google-chrome-stable', f'--user-data-dir={d}', '--no-first-run', '--no-default-browser-check', '--password-store=basic', 'about:blank'], env)
    try:
        p = b.page('about:blank')
        r = js(p, """new Promise(done => { const c = document.body.appendChild(document.createElement('canvas')), g = c.getContext('webgl', { preserveDrawingBuffer: true }); let n = 0, lost = 0
            c.width = 1200; c.height = 800; c.addEventListener('webglcontextlost', () => lost++)
            const draw = () => { g.enable(g.SCISSOR_TEST); g.scissor(n++ % 90 * 13, 0, 13, 800); g.clearColor(.1, .1, .1, 1); g.clear(g.COLOR_BUFFER_BIT); requestAnimationFrame(draw) }; draw()
            const e = g.getExtension('WEBGL_debug_renderer_info')
            setTimeout(() => done({ smooth: g.getContextAttributes()?.antialias, by: g.getParameter(e.UNMASKED_RENDERER_WEBGL), lost, drawn: n > 60 }), 6000) })""", 1)
        print(json.dumps(r))
        return bool(r.get('smooth') and r['drawn'] and not r['lost'] and 'zink' in (r['by'] or ''))
    finally:
        b.close()
        shutil.rmtree(d, ignore_errors=True)


def google(cookie):
    """Linux Chrome's own sign-in to Google, made up: a cookie as Chrome would have written it."""
    c = sqlite3.connect(os.path.expanduser('~/.config/google-chrome/Default/Cookies'))
    cols = [r[1] for r in c.execute('PRAGMA table_info(cookies)')]
    row = dict(zip(cols, c.execute("SELECT * FROM cookies WHERE name = 'session'").fetchone()))
    row.update(host_key='.google.com', name='SID', encrypted_value=open(cookie, 'rb').read())
    c.execute(f"INSERT INTO cookies ({', '.join(cols)}) VALUES ({', '.join('?' * len(cols))})", [row[x] for x in cols])
    c.commit()


def t3():
    """T3 Code's own storage and settings, after a new start."""
    b = Browser(9380, [os.path.expanduser('~/Applications/t3code/T3-Code-arm64.AppImage'), '--ozone-platform=wayland'],
                env | {'T3CODE_DISABLE_AUTO_UPDATE': '1'}, 90)
    try:
        s = js(b.page('t3code://app'), "Object.fromEntries(['t3code:theme', 't3code:prompt-stash:v2', 't3code:cloud-auth'].map(k => [k, localStorage.getItem(k)]))")
    finally:
        b.close()
    c = json.load(open(os.path.expanduser('~/.t3/userdata/client-settings.json')))
    print(json.dumps({'storage': s, 'labs': c.get('labsWarningAccepted'), 'mic': c.get('voiceMicrophone')}, sort_keys=True, ensure_ascii=False))


what, *args = sys.argv[1:]
r = {'launch': launch, 'chrome': chrome, 'google': google, 't3': t3, 'webgl': webgl, 'windows': lambda: print('\n'.join(windows()))}[what](*args)
sys.exit(r is False)
