#!/usr/bin/python3
# Stand-in for gnome-session's org.gnome.SessionManager on GNOME Shell's private bus (gnome-shell --devkit runs
# without gnome-session, so Power Off / Restart / Log Out did nothing). Shows the Shell's own confirm dialog, then:
# Power Off stops the OrbStack machine (poweroff inside an OrbStack machine stops it), Restart reboots it (GNOME
# comes back with gnomac-session), Log Out ends only the GNOME session. Suspend is unavailable.
# ponytail: no inhibitors (apps get SIGTERM from systemd's clean stop); add them if an app loses work.
import subprocess
from gi.repository import Gio, GLib

XML = '''<node><interface name="org.gnome.SessionManager">
<method name="Logout"><arg type="u" direction="in"/></method><method name="Shutdown"/><method name="Reboot"/>
<method name="Suspend"/><method name="CanShutdown"><arg type="u" direction="out"/></method>
<method name="CanReboot"><arg type="u" direction="out"/></method><method name="CanSuspend"><arg type="u" direction="out"/></method>
<method name="IsInhibited"><arg type="u" direction="in"/><arg type="b" direction="out"/></method>
<property name="SessionIsActive" type="b" access="read"/></interface></node>'''
AVAILABLE, UNAVAILABLE = 3, 0
DIALOG = {'Logout': 0, 'Shutdown': 1, 'Reboot': 2}
ACTION = {
    'ConfirmedShutdown': ['sudo', '-n', 'systemctl', 'poweroff'],
    'ConfirmedReboot': ['sudo', '-n', 'systemctl', 'reboot'],
    'ConfirmedLogout': ['systemctl', '--user', '--no-block', 'stop', 'gnomac-session'],
}

def on_signal(bus, sender, path, iface, signal, params):
    if signal in ACTION:
        print(f'session-manager: {signal}', flush=True)
        subprocess.Popen(ACTION[signal])

def on_call(bus, sender, path, iface, method, params, inv):
    if method in DIALOG:
        if method == 'Logout' and params[0] != 0:  # 1 = no confirmation, 2 = force
            on_signal(bus, None, None, None, 'ConfirmedLogout', None)
        else:
            bus.call('org.gnome.Shell', '/org/gnome/SessionManager/EndSessionDialog', 'org.gnome.SessionManager.EndSessionDialog',
                     'Open', GLib.Variant('(uuuao)', (DIALOG[method], 0, 60, [])), None, 0, -1, None, None)
        inv.return_value(None)
    elif method in ('CanShutdown', 'CanReboot'):
        inv.return_value(GLib.Variant('(u)', (AVAILABLE,)))
    elif method == 'CanSuspend':
        inv.return_value(GLib.Variant('(u)', (UNAVAILABLE,)))
    elif method == 'IsInhibited':
        inv.return_value(GLib.Variant('(b)', (False,)))
    else:
        inv.return_dbus_error('org.gnome.SessionManager.NotSupported', f'{method} is not supported in Gnomac')

bus = Gio.bus_get_sync(Gio.BusType.SESSION)
bus.register_object('/org/gnome/SessionManager', Gio.DBusNodeInfo.new_for_xml(XML).interfaces[0], on_call,
                    lambda *_: GLib.Variant('b', True), None)
bus.signal_subscribe(None, 'org.gnome.SessionManager.EndSessionDialog', None, '/org/gnome/SessionManager/EndSessionDialog',
                     None, 0, on_signal)
Gio.bus_own_name_on_connection(bus, 'org.gnome.SessionManager', 0, None, None)
GLib.MainLoop().run()
