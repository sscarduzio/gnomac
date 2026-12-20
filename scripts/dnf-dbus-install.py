# Install a package the way GNOME Software does: D-Bus to dnf5daemon-server as a non-root user (polkit decides).
import sys
from gi.repository import Gio, GLib
bus = Gio.bus_get_sync(Gio.BusType.SYSTEM)
def call(path, iface, method, fmt, args):
    return bus.call_sync('org.rpm.dnf.v0', path, iface, method, GLib.Variant(fmt, args), None, 0, 900000, None).unpack()
s = call('/org/rpm/dnf/v0', 'org.rpm.dnf.v0.SessionManager', 'open_session', '(a{sv})', ({},))[0]
try:
    call(s, 'org.rpm.dnf.v0.rpm.Rpm', 'install', '(asa{sv})', (sys.argv[1:], {}))
    r = call(s, 'org.rpm.dnf.v0.Goal', 'resolve', '(a{sv})', ({},))
    print('resolved', len(r[0]), 'actions, result', r[1])
    call(s, 'org.rpm.dnf.v0.Goal', 'do_transaction', '(a{sv})', ({},))
    print('transaction done')
finally:
    call('/org/rpm/dnf/v0', 'org.rpm.dnf.v0.SessionManager', 'close_session', '(o)', (s,))
