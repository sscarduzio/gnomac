#!/usr/bin/python3
# Guest side of Gnomac's Cmd capture: evdev key codes over TCP -> GNOME through mutter's RemoteDesktop D-Bus API
# (a second keyboard; GNOME combines its modifiers with OrbStack's keyboard), or on KDE Plasma machines
# through kde/kde-keys, a KWin fake-input client, on Omarchy ones through omarchy/keys. Authenticated by sinkauth.py.
# Protocol after the handshake: "<evdev code> <1|0>\n" per key. Never logs key codes.
# Usage: key-sink.py <port>
import os, select, signal, socket, subprocess, sys, threading
from gi.repository import GLib
import sinkauth
port = int(sys.argv[1])
signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
RD, S = 'org.gnome.Mutter.RemoteDesktop', 'org.gnome.Mutter.RemoteDesktop.Session'

def gnome():
    """(send(code, down), stop) through a mutter RemoteDesktop session."""
    bus = sinkauth.desktop_bus()
    call = lambda path, iface, m, args=None, rt=None: bus.call_sync(RD, path, iface, m, args, rt, 0, -1, None)
    sess = call('/org/gnome/Mutter/RemoteDesktop', RD, 'CreateSession', None, GLib.VariantType('(o)'))[0]
    call(sess, S, 'Start')
    return (lambda code, down: call(sess, S, 'NotifyKeyboardKeycode', GLib.Variant('(ub)', (code, down))),
            lambda: call(sess, S, 'Stop'))

def helper(program):
    """(send(code, down), stop) through a program of ours, a client of the desktop."""
    p = subprocess.Popen([program], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, env=sinkauth.wayland_env())
    if p.stdout.readline().strip() != 'ready':
        p.kill()
        raise RuntimeError(f'{program} did not start (is the desktop running?)')
    def send(code, down):
        p.stdin.write(f'{code} {int(down)}\n')
        p.stdin.flush()
    def stop():
        p.stdin.close()
        p.wait(5)
    return send, stop

# desktop -> its compositor's process, and the way in
DESKTOPS = {
    'gnome': ('gnome-shell', gnome),
    'kde': ('kwin_wayland', lambda: helper('/opt/gnomac/kde/kde-keys')),
    'omarchy': ('Hyprland', lambda: helper('/opt/gnomac/omarchy/keys')),
}

def hang_up_with(pid, conn, done):
    """The desktop ended: close the connection, so Gnomac gives Cmd back to macOS and connects to the next one."""
    fd = os.pidfd_open(pid)
    while not done.is_set():
        if select.select([fd], [], [], 1)[0]:
            conn.shutdown(socket.SHUT_RDWR)
            break
    os.close(fd)

def serve(conn):
    f, (compositor, connect) = conn.makefile('r'), DESKTOPS[sinkauth.desktop()]
    pid = sinkauth.pid_of(compositor)
    if not pid:
        raise RuntimeError('the desktop is not running')
    send, stop = connect()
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
