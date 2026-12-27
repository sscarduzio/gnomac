# The parts of e2e-passkey.sh. In the machine:
#   chrome <folder>  a GNOME (on a KDE machine: a KWin, on an Omarchy one: a sway) without a screen, with Chrome on a page that asks for a passkey
#   phone <picture>  chooses "Use a phone or tablet" there, and takes a picture of the QR code
#   others           what someone other than Chrome sees of org.bluez
#   mac              Gnomac's part of the connection
# On the Mac: advert <QR text>, the advertisement a phone sends after scanning it.
import hmac, os, socket, struct, subprocess, sys, time

KDE = not os.path.exists('/usr/bin/gnome-shell')
OMARCHY = os.path.exists('/usr/share/omarchy')
PAGE = '''<title>passkey test</title><h1>passkey test</h1><script>
const r = n => crypto.getRandomValues(new Uint8Array(n))
navigator.credentials.create({publicKey: {challenge: r(32), rp: {name: 'e2e'}, user: {id: r(16), name: 'e2e', displayName: 'e2e'},
  pubKeyCredParams: [{type: 'public-key', alg: -7}, {type: 'public-key', alg: -257}], hints: ['hybrid'],
  authenticatorSelection: {authenticatorAttachment: 'cross-platform'}, timeout: 600000}})
</script>'''


def advert(qr):
    """As Chromium's device/fido/cable/v2_handshake.cc checks it. The connection server it names (0x1234) doesn't exist: nothing goes to Google."""
    digits, data = qr.split('FIDO:/', 1)[1], b''
    size = {17: 7, 15: 6, 13: 5, 10: 4, 8: 3, 5: 2, 3: 1}
    while digits:
        chunk, digits = digits[:17], digits[17:]
        data += int(chunk).to_bytes(size[len(chunk)], 'little')
    i = data.index(b'\x01\x50') + 2  # the CBOR map's key 1: 16 bytes, the QR code's secret
    prk, okm, t = hmac.digest(bytes(32), data[i:i + 16], 'sha256'), b'', b''
    for n in 1, 2:
        t = hmac.digest(prk, t + struct.pack('<I', 1) + bytes([n]), 'sha256')
        okm += t
    plain = b'\0' + os.urandom(10) + b'\1\2\3' + struct.pack('<H', 0x1234)
    c = subprocess.run(['openssl', 'enc', '-aes-256-ecb', '-nopad', '-K', okm[:32].hex()], input=plain, capture_output=True, check=True).stdout
    return 'fff9' + (c + hmac.digest(okm[32:], c, 'sha256')[:4]).hex()


def chrome(folder):
    with open('/tmp/e2e-passkey.html', 'w') as f:
        f.write(PAGE)
    subprocess.run(['systemctl', '--user', 'stop', 'e2e-passkey'], capture_output=True)
    subprocess.run('rm -rf /tmp/e2e-passkey-profile /tmp/e2e-bus /tmp/e2e-passkey.log', shell=True)
    run = '''echo "$DBUS_SESSION_BUS_ADDRESS" > /tmp/e2e-bus
(cd /tmp; exec python3 -m http.server 8765 --bind 127.0.0.1) &
DESKTOP &
sleep 5
WAYLAND_DISPLAY=e2e-passkey google-chrome-stable --ozone-platform=wayland --user-data-dir=/tmp/e2e-passkey-profile --no-first-run --no-default-browser-check \\
  --password-store=basic --enable-logging=stderr --vmodule='*device_event_log*=1' http://localhost:8765/e2e-passkey.html > /tmp/e2e-passkey.log 2>&1'''
    if OMARCHY:
        with open('/tmp/e2e-passkey-sway', 'w') as f:
            f.write('output HEADLESS-1 resolution 1280x900\nxwayland disable\nexec ln -sf $WAYLAND_DISPLAY $XDG_RUNTIME_DIR/e2e-passkey\n')
        run = run.replace('DESKTOP', 'env -u WAYLAND_DISPLAY -u DISPLAY WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 sway -c /tmp/e2e-passkey-sway')
    if KDE:  # its buttons are pressed through accessibility
        run = run.replace('DESKTOP', 'KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 XDG_CURRENT_DESKTOP=KDE kwin_wayland --virtual --width 1280 --height 900 --no-lockscreen --socket e2e-passkey')
        run = run.replace('sleep 5\n', 'sleep 5; $(ls /usr/lib*/at-spi2-registryd) &\nsleep 1; export ACCESSIBILITY_ENABLED=1; busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true\n')
        run = run.replace('--no-first-run', '--force-renderer-accessibility --no-first-run')
    else:
        run = run.replace('DESKTOP', 'gnome-shell --headless --unsafe-mode --virtual-monitor 1280x900 --wayland-display e2e-passkey')
    subprocess.run(['systemd-run', '--user', '--quiet', '--collect', '--unit', 'e2e-passkey', 'dbus-run-session', '--', 'bash', '-c', run], check=True)
    for _ in range(40):
        time.sleep(1)
        if os.path.exists('/tmp/e2e-passkey.log') and 'UI step' in open('/tmp/e2e-passkey.log').read():
            break
    time.sleep(2)


def press(word):
    import gi
    gi.require_version('Atspi', '2.0')
    from gi.repository import Atspi
    seen = []

    def find(o):
        if not o:
            return None
        if o.get_n_actions() and o.get_name():
            seen.append(o.get_role_name() + ': ' + o.get_name())
            if word in o.get_name().lower():
                return o
        return next((f for i in range(o.get_child_count()) if (f := find(o.get_child_at_index(i)))), None)
    b = find(Atspi.get_desktop(0))
    if not b:
        raise SystemExit(f'no "{word}" to press in {seen}')
    b.do_action(0)


def phone(picture):
    env = dict(os.environ, DBUS_SESSION_BUS_ADDRESS=open('/tmp/e2e-bus').read().strip())
    if KDE:
        os.environ.update(env)
        press('phone')
        time.sleep(3)
        env.update(WAYLAND_DISPLAY='e2e-passkey', QT_QPA_PLATFORM='wayland')
        subprocess.run(['grim', picture] if OMARCHY else ['spectacle', '-b', '-n', '-f', '-o', picture], env=env, capture_output=True, timeout=30)
        return
    shell = lambda *a: subprocess.run(['gdbus', 'call', '--session', *a], env=env, capture_output=True, text=True).stdout
    js = lambda code: shell('--dest', 'org.gnome.Shell', '--object-path', '/org/gnome/Shell', '--method', 'org.gnome.Shell.Eval', code)
    js("global.vd = global.stage.context.get_backend().get_default_seat().create_virtual_device(imports.gi.Clutter.InputDeviceType.POINTER_DEVICE); 1")
    move = lambda x, y: js(f"global.vd.notify_absolute_motion(imports.gi.GLib.get_monotonic_time(), {x}, {y}); 1")
    move(640, 600)  # a new pointer starts in the corner that opens the overview
    for _ in range(10):
        time.sleep(1)
        js('Main.overview.hide(); 1')
        time.sleep(1)
        if "'false'" in js('Main.overview.visible'):
            break
    move(640, 375)
    time.sleep(1)
    for state in 'PRESSED', 'RELEASED':
        js(f"global.vd.notify_button(imports.gi.GLib.get_monotonic_time(), 1, imports.gi.Clutter.ButtonState.{state}); 1")
    time.sleep(3)
    shell('--dest', 'org.gnome.Shell.Screenshot', '--object-path', '/org/gnome/Shell/Screenshot', '--method', 'org.gnome.Shell.Screenshot.Screenshot', 'false', 'false', picture)


def others():
    from gi.repository import Gio
    bus = Gio.bus_get_sync(Gio.BusType.SYSTEM)
    print(bus.call_sync('org.bluez', '/', 'org.freedesktop.DBus.ObjectManager', 'GetManagedObjects', None, None, 0, 5000, None).unpack()[0])


def mac():
    s = socket.create_connection(('127.0.0.1', 5604))
    s.sendall(open(os.path.expanduser('~/.config/gnomac/bridge.token'), 'rb').read().strip() + b'\n')
    assert s.recv(3) == b'ok\n'
    s.settimeout(.2)
    sent, end = '', time.time() + 300
    with open('/tmp/e2e-demand', 'wb', buffering=0) as demand:
        while time.time() < end:
            try:
                d = s.recv(64)
                if not d:
                    return
                demand.write(d)
            except TimeoutError:
                pass
            a = open('/tmp/e2e-adverts').read().strip() if os.path.exists('/tmp/e2e-adverts') else ''
            if a and a != sent:
                sent = a
                s.sendall(bytes.fromhex(a))


what, args = sys.argv[1], sys.argv[2:]
r = {'advert': advert, 'chrome': chrome, 'phone': phone, 'others': others, 'mac': mac}[what](*args)
if r:
    print(r)
