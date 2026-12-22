#!/usr/bin/python3
# The Mac's camera in Linux Chrome.
#   chrome-camera.py             as the desktop opens: Chrome looks for the camera (PipeWire) however it is started. Its launchers pass
#       --enable-features=WebRtcPipeWireCamera, but a link opened by another app, a terminal or an installed web app may not use them, so the
#       same switch goes where chrome://flags keeps it. Only while Chrome isn't running: it would write its own copy back.
#   chrome-camera.py ask-again   as Mac Camera is switched on in Gnomac (src/app.rs, set_bridge; not at a reconnect or a start): the desktop asks once whether
#       Chrome may use the camera and keeps a "no", also when its question was only closed, or Chrome was: from then on there is no camera and no question.
#       Whoever switches Mac Camera on wants it: the "no" is forgotten and the desktop asks again. It never becomes a "yes".
import json, os, subprocess, sys


def switch_on():
    state, flag = os.path.expanduser('~/.config/google-chrome/Local State'), 'enable-webrtc-pipewire-camera'
    try:
        with open(state) as f:
            d = json.load(f)
        flags = d.setdefault('browser', {}).setdefault('enabled_labs_experiments', [])
        # chosen by hand in chrome://flags, on (@1) or off (@2): left alone
        if not any(x.split('@')[0] == flag for x in flags) and subprocess.run(['pgrep', '-xu', str(os.getuid()), 'chrome'], capture_output=True).returncode:
            flags.append(flag + '@1')
            with open(os.open(state + '.gnomac', os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), 'w') as f:
                json.dump(d, f, separators=(',', ':'), ensure_ascii=False)
            os.replace(state + '.gnomac', state)
    except (OSError, ValueError, AttributeError, TypeError) as e:
        if not isinstance(e, FileNotFoundError):  # no Chrome, or never opened
            print('chrome-camera:', type(e).__name__, flush=True)


def ask_again():
    from gi.repository import GLib
    import sinkauth
    store = 'org.freedesktop.impl.portal.PermissionStore'
    bus = sinkauth.desktop_bus()
    call = lambda m, a: bus.call_sync(store, '/' + store.replace('.', '/'), store, m, GLib.Variant(*a), None, 0, 3000, None)
    if call('Lookup', ('(ss)', ('devices', 'camera'))).unpack()[0].get('google-chrome') == ['no']:
        call('DeletePermission', ('(sss)', ('devices', 'camera', 'google-chrome')))


if sys.argv[1:] == ['ask-again']:
    try:
        ask_again()
    except Exception as e:  # nothing remembered yet, or the desktop is closed
        print('chrome-camera: no answer to forget:', type(e).__name__)
else:
    switch_on()
