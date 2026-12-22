#!/usr/bin/python3
# Stand-in for Plasma's org.kde.Shutdown (plasma-shutdown), D-Bus-activated through
# ~/.local/share/dbus-1/services/org.kde.Shutdown.service, which takes precedence over Plasma's own.
# Plasma's logout dialog confirms, then calls this. In a Gnomac machine Plasma runs without a seat, so the real
# plasma-shutdown ends the session but never powers off. Here: Shut Down stops the OrbStack machine (poweroff in an
# OrbStack machine stops it), Restart reboots it (Plasma comes back with gnomac-session), Log Out is handed to the
# real plasma-shutdown (saves the session, closes apps, ends Plasma).
# ponytail: Shut Down / Restart don't wait for apps to save; systemd's clean stop sends them SIGTERM, as on GNOME.
import subprocess, sys, time
from gi.repository import Gio, GLib

NAME = 'org.kde.Shutdown'
XML = '''<node><interface name="org.kde.Shutdown"><method name="logout"/><method name="logoutAndShutdown"/>
<method name="logoutAndReboot"/><method name="saveSession"/></interface></node>'''
ACTION = {'logoutAndShutdown': ['sudo', '-n', 'systemctl', 'poweroff'], 'logoutAndReboot': ['sudo', '-n', 'systemctl', 'reboot']}
loop = GLib.MainLoop()

def real_logout(bus):
    # give the name back, then let Plasma's own plasma-shutdown do the logout
    Gio.bus_unown_name(owner)
    p = subprocess.Popen(['/usr/bin/plasma-shutdown'])
    for _ in range(50):
        try:
            bus.call_sync(NAME, '/Shutdown', NAME, 'logout', None, None, Gio.DBusCallFlags.NO_AUTO_START, -1, None)
            break
        except GLib.Error:
            time.sleep(0.1)
    print('kde-shutdown: logout', flush=True)
    p.wait()
    loop.quit()

def on_call(bus, sender, path, iface, method, params, inv):
    inv.return_value(None)
    print(f'kde-shutdown: {method}', flush=True)
    if method in ACTION:
        subprocess.Popen(ACTION[method])
        GLib.timeout_add_seconds(5, loop.quit)
    elif method == 'logout':
        GLib.idle_add(real_logout, bus)

def on_bus(bus, name):
    bus.register_object('/Shutdown', Gio.DBusNodeInfo.new_for_xml(XML).interfaces[0], on_call, None, None)

owner = Gio.bus_own_name(Gio.BusType.SESSION, NAME, Gio.BusNameOwnerFlags.NONE, on_bus, None, lambda *_: sys.exit(1))
GLib.timeout_add_seconds(120, loop.quit)  # activated on demand; nothing to keep running for
loop.run()
