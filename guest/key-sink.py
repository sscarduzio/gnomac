#!/usr/bin/python3
# Guest side of Gnomac's Cmd capture: evdev key codes over TCP -> GNOME through mutter's RemoteDesktop D-Bus API
# (a second keyboard; GNOME combines its modifiers with OrbStack's keyboard). Clients must send the token from
# ~/.config/gnomac/keys.token first: any machine on OrbStack's network can reach this port.
# Protocol: "<token>\n", then "<evdev code> <1|0>\n" per key. Never logs key codes.
# Usage: key-sink.py [port]
import os, re, secrets, signal, socket, subprocess, sys
from gi.repository import Gio, GLib
port = int(sys.argv[1]) if len(sys.argv) > 1 else 5602
signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
tok_path = os.path.expanduser('~/.config/gnomac/keys.token')
os.makedirs(os.path.dirname(tok_path), exist_ok=True)
token = secrets.token_hex(16)
fd = os.open(tok_path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
os.write(fd, token.encode()); os.close(fd)
RD, S = 'org.gnome.Mutter.RemoteDesktop', 'org.gnome.Mutter.RemoteDesktop.Session'

def shell_bus():  # gnome-shell --devkit runs on its own session bus
    pid = subprocess.run(['pgrep', '-xu', str(os.getuid()), 'gnome-shell'], capture_output=True, text=True).stdout.split()
    env = open(f'/proc/{pid[0]}/environ', 'rb').read().decode(errors='replace')
    return re.search(r'DBUS_SESSION_BUS_ADDRESS=([^\0]+)', env).group(1)

def serve(conn):
    f = conn.makefile('r')
    if not secrets.compare_digest(f.readline().strip(), token):
        print('key-sink: wrong token, connection dropped', flush=True); return
    bus = Gio.DBusConnection.new_for_address_sync(shell_bus(), Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION, None, None)
    call = lambda path, iface, m, args=None, rt=None: bus.call_sync(RD, path, iface, m, args, rt, 0, -1, None)
    sess = call('/org/gnome/Mutter/RemoteDesktop', RD, 'CreateSession', None, GLib.VariantType('(o)'))[0]
    call(sess, S, 'Start')
    down = set()
    print('key-sink: client connected', flush=True)
    try:
        for line in f:
            code, state = (int(x) for x in line.split())
            (down.add if state else down.discard)(code)
            call(sess, S, 'NotifyKeyboardKeycode', GLib.Variant('(ub)', (code, bool(state))))
    finally:  # a dropped connection must not leave a key held in GNOME
        for code in down:
            call(sess, S, 'NotifyKeyboardKeycode', GLib.Variant('(ub)', (code, False)))
        call(sess, S, 'Stop')
        print('key-sink: client gone', flush=True)

srv = socket.create_server(('0.0.0.0', port), reuse_port=True)
while True:
    c, _ = srv.accept()
    c.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    try:
        serve(c)
    except Exception as e:  # GNOME restarting, a malformed line: drop this client, keep serving
        print(f'key-sink: {type(e).__name__}', flush=True)
    c.close()
