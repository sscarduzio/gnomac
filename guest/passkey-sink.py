#!/usr/bin/python3
# Guest side of phone passkeys ("Use a phone or tablet" in Chrome's passkey window: a QR code). Chrome wants to hear the
# phone's Bluetooth advertisement, which proves that the phone is near; the rest goes over the internet. Linux here has no
# Bluetooth, so this stands in for BlueZ on the system bus, with just what Chrome's search for phones uses, and Gnomac
# passes on the passkey advertisements the Mac itself hears, as it hears them.
# - Only Chrome is told of the adapter: the desktops would show Bluetooth controls that do nothing.
# - The Mac listens only while Chrome searches: this tells it over the same connection, "1" searching / "0" not.
# - The adapter is on only while Gnomac is connected, which it is only while the Mac's Bluetooth is on and allowed.
# - Chrome (159) looks for BlueZ once, when it starts: this runs from the machine's start on, while the switch is on.
# Gnomac comes in through ssh: there `passkey-sink.py mac` joins ssh's stdin and stdout to SOCKET, which lies in the user's own
# folder, closed to everyone else: no port, no password. (The user's own programs could read a password just as well.)
import os, socket, sys, threading
from gi.repository import Gio, GLib

SOCKET = f'/run/user/{os.getuid()}/gnomac-passkey'
CHROME = '/opt/google/chrome/chrome'
ADAPTER = '/org/bluez/hci0'
UUIDS = {b'\xff\xf9': '0000fff9-0000-1000-8000-00805f9b34fb', b'\xfd\xe2': '0000fde2-0000-1000-8000-00805f9b34fb'}  # FIDO's, and Google's older one
FRAME = 22  # from the Mac: the UUID's 2 bytes, then the advertisement's 20
LIMIT = 600  # s a search may last: a passkey request lasts 10 minutes at most
MOST = 100  # different advertisements in one search
PROPS = 'org.freedesktop.DBus.Properties'
INFO = Gio.DBusNodeInfo.new_for_xml(f'''<node>
<interface name="org.freedesktop.DBus.ObjectManager"><method name="GetManagedObjects"><arg type="a{{oa{{sa{{sv}}}}}}" direction="out"/></method></interface>
<interface name="org.bluez.Adapter1"><method name="StartDiscovery"/><method name="StopDiscovery"/><method name="SetDiscoveryFilter"><arg type="a{{sv}}" direction="in"/></method></interface>
<interface name="{PROPS}"><method name="GetAll"><arg type="s" direction="in"/><arg type="a{{sv}}" direction="out"/></method>
<method name="Set"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="in"/></method></interface></node>''')
V = GLib.Variant
bus = Gio.bus_get_sync(Gio.BusType.SYSTEM)
conn = None      # Gnomac
chromes = set()  # their bus names
searching = {}   # bus name -> (its time limit, {advertisement: its device})


def say(*a):
    print('passkey-sink:', *a, flush=True)


def tell():
    try:
        if conn:
            conn.sendall(b'1' if searching else b'0')
    except OSError:
        pass


def is_chrome(sender):
    try:
        pid = bus.call_sync('org.freedesktop.DBus', '/', 'org.freedesktop.DBus', 'GetConnectionUnixProcessID', V('(s)', (sender,)), None, 0, 2000, None).unpack()[0]
        return os.readlink(f'/proc/{pid}/exe').removesuffix(' (deleted)') == CHROME  # deleted: updated while it runs
    except (GLib.Error, OSError):
        return False


def adapter(sender):
    return {'Address': V('s', '02:00:00:00:00:01'), 'Name': V('s', 'Mac Bluetooth, for passkeys'), 'Alias': V('s', 'Mac Bluetooth, for passkeys'),
            'Powered': V('b', conn is not None), 'Discovering': V('b', sender in searching), 'Discoverable': V('b', False), 'Pairable': V('b', False), 'UUIDs': V('as', [])}


def changed(sender, name):
    bus.emit_signal(sender, ADAPTER, PROPS, 'PropertiesChanged', V('(sa{sv}as)', ('org.bluez.Adapter1', {name: adapter(sender)[name]}, [])))


def stop(sender, timed_out=False):
    """Its search ends: Chrome said so, it is gone, or time is up."""
    s = searching.pop(sender, None)
    if s:
        timed_out or GLib.source_remove(s[0])
        for path in s[1].values():
            bus.emit_signal(sender, '/', 'org.freedesktop.DBus.ObjectManager', 'InterfacesRemoved', V('(oas)', (path, ['org.bluez.Device1'])))
        changed(sender, 'Discovering')
        say('time limit' if timed_out else 'search ended')
        tell()
    return False


def heard(frame):
    """An advertisement, for each Chrome that searches."""
    for sender, (_, devices) in searching.items():
        if frame in devices or len(devices) >= MOST:
            continue
        address = '02:00:00:00:01:%02X' % len(devices)
        devices[frame] = path = f'{ADAPTER}/dev_' + address.replace(':', '_')
        uuid = UUIDS[frame[:2]]
        device = {'Adapter': V('o', ADAPTER), 'Address': V('s', address), 'Alias': V('s', address), 'UUIDs': V('as', [uuid]),
                  'ServiceData': V('a{sv}', {uuid: V('ay', frame[2:])})}
        bus.emit_signal(sender, '/', 'org.freedesktop.DBus.ObjectManager', 'InterfacesAdded', V('(oa{sa{sv}})', (path, {'org.bluez.Device1': device})))
        say('passed an advertisement to Chrome')
    return False


def call(_bus, sender, _path, _interface, method, args, reply):
    if not is_chrome(sender):  # to everyone else there is no Bluetooth here
        if method == 'GetManagedObjects':
            return reply.return_value(V('(a{oa{sa{sv}}})', ({},)))
        return reply.return_dbus_error('org.bluez.Error.NotAvailable', 'No Bluetooth')
    chromes.add(sender)
    if method == 'GetManagedObjects':
        return reply.return_value(V('(a{oa{sa{sv}}})', ({ADAPTER: {'org.bluez.Adapter1': adapter(sender)}},)))
    if method == 'GetAll':
        return reply.return_value(V('(a{sv})', (adapter(sender),)))
    if method == 'Set':
        return reply.return_dbus_error('org.bluez.Error.Failed', "Turn on the Mac's Bluetooth, and see Permissions in Gnomac")
    if method == 'StartDiscovery':
        if not conn:
            return reply.return_dbus_error('org.bluez.Error.NotReady', 'Gnomac is not connected')
        if sender not in searching:
            searching[sender] = GLib.timeout_add_seconds(LIMIT, stop, sender, True), {}
            say('Chrome searches')
            tell()
            GLib.idle_add(lambda: sender in searching and changed(sender, 'Discovering'))
    if method == 'StopDiscovery':
        GLib.idle_add(stop, sender)
    reply.return_value(None)


def gone(_bus, _sender, _path, _interface, _signal, args):
    name, _, now = args.unpack()
    if not now and name in chromes:
        stop(name)
        chromes.discard(name)


def connected(c):
    global conn
    was, conn = conn, c
    if was:  # a new connection replaces one that hangs
        try:
            was.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass
    tell()
    if bool(was) != bool(c):
        for sender in chromes:
            changed(sender, 'Powered')
    return False


def serve(c):
    GLib.idle_add(connected, c)
    try:
        f = c.makefile('rb')
        while len(frame := f.read(FRAME)) == FRAME:
            if frame[:2] not in UUIDS:
                say('not a passkey advertisement: connection dropped')
                break
            GLib.idle_add(heard, frame)
    except OSError:
        pass  # Gnomac quit, or a new connection replaces this one
    GLib.idle_add(lambda: conn is c and connected(None))


def listen():
    if os.path.exists(SOCKET):
        os.unlink(SOCKET)
    os.umask(0o077)
    s = socket.socket(socket.AF_UNIX)
    s.bind(SOCKET)
    s.listen()
    while True:
        threading.Thread(target=serve, args=(s.accept()[0],), daemon=True).start()


def mac():
    s = socket.socket(socket.AF_UNIX)
    s.connect(SOCKET)

    def to_mac():
        while d := s.recv(64):
            os.write(1, d)
        os._exit(0)
    threading.Thread(target=to_mac, daemon=True).start()
    while d := os.read(0, 4096):
        s.sendall(d)


def main():
    for path, i in (('/', 0), (ADAPTER, 1), (ADAPTER, 2)):
        bus.register_object(path, INFO.interfaces[i], call, None, None)
    bus.signal_subscribe('org.freedesktop.DBus', 'org.freedesktop.DBus', 'NameOwnerChanged', '/org/freedesktop/DBus', None, 0, gone)
    # never in a real BlueZ's place: no replacing, and the unit doesn't start on a machine with Bluetooth
    Gio.bus_own_name_on_connection(bus, 'org.bluez', Gio.BusNameOwnerFlags.DO_NOT_QUEUE, None, lambda *_: (say("can't be org.bluez"), os._exit(1)))
    threading.Thread(target=listen, daemon=True).start()
    GLib.MainLoop().run()


mac() if sys.argv[1:] == ['mac'] else main()
