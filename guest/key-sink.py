#!/usr/bin/python3
# Guest side of Gnomac's Cmd capture: evdev key codes over TCP -> GNOME through mutter's RemoteDesktop D-Bus API
# (a second keyboard; GNOME combines its modifiers with OrbStack's keyboard), or on KDE Plasma machines
# through kde/kde-keys, a KWin fake-input client. Authenticated by sinkauth.py.
# Protocol after the handshake: "<evdev code> <1|0>\n" per key. Never logs key codes.
# Usage: key-sink.py <port>
import os, re, select, signal, socket, subprocess, sys, threading
from gi.repository import Gio, GLib
import sinkauth
port = int(sys.argv[1])
signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
RD, S = 'org.gnome.Mutter.RemoteDesktop', 'org.gnome.Mutter.RemoteDesktop.Session'

def shell_bus():  # gnome-shell --devkit runs on its own session bus
    env = open(f'/proc/{sinkauth.pid_of("gnome-shell")}/environ', 'rb').read().decode(errors='replace')
    return re.search(r'DBUS_SESSION_BUS_ADDRESS=([^\0]+)', env).group(1)

def gnome():
    """(send(code, down), stop) through a mutter RemoteDesktop session."""
    bus = Gio.DBusConnection.new_for_address_sync(shell_bus(), Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION, None, None)
    call = lambda path, iface, m, args=None, rt=None: bus.call_sync(RD, path, iface, m, args, rt, 0, -1, None)
    sess = call('/org/gnome/Mutter/RemoteDesktop', RD, 'CreateSession', None, GLib.VariantType('(o)'))[0]
    call(sess, S, 'Start')
    return (lambda code, down: call(sess, S, 'NotifyKeyboardKeycode', GLib.Variant('(ub)', (code, down))),
            lambda: call(sess, S, 'Stop'))

def kde():
    """(send(code, down), stop) through kde-keys on KWin's socket."""
    p = subprocess.Popen(['/opt/gnomac/kde/kde-keys'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, env=sinkauth.plasma_env())
    if p.stdout.readline().strip() != 'ready':
        p.kill()
        raise RuntimeError('kde-keys did not start (is Plasma running?)')
    def send(code, down):
        p.stdin.write(f'{code} {int(down)}\n')
        p.stdin.flush()
    def stop():
        p.stdin.close()
        p.wait(5)
    return send, stop

def hang_up_with(pid, conn, done):
    """The desktop ended: close the connection, so Gnomac gives Cmd back to macOS and connects to the next one."""
    fd = os.pidfd_open(pid)
    while not done.is_set():
        if select.select([fd], [], [], 1)[0]:
            conn.shutdown(socket.SHUT_RDWR)
            break
    os.close(fd)

def serve(conn):
    f, plasma = conn.makefile('r'), sinkauth.desktop() == 'kde'
    pid = sinkauth.pid_of('kwin_wayland' if plasma else 'gnome-shell')
    if not pid:
        raise RuntimeError('the desktop is not running')
    send, stop = kde() if plasma else gnome()
    sinkauth.ack(conn)  # only now: Gnomac takes Cmd away from macOS once the desktop can receive the keys
    down, done = set(), threading.Event()
    threading.Thread(target=hang_up_with, args=(pid, conn, done), daemon=True).start()
    print('key-sink: client connected', flush=True)
    try:
        for line in f:
            code, state = (int(x) for x in line.split())
            (down.add if state else down.discard)(code)
            send(code, bool(state))
    finally:  # a dropped connection must not leave a key held down
        done.set()
        print('key-sink: client gone', flush=True)
        for code in down:
            send(code, False)
        stop()

sinkauth.serve(port, 'key-sink', serve)
