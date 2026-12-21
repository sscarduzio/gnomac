#!/usr/bin/python3
# Stand-in for gnome-session's org.gnome.SessionManager on GNOME Shell's private bus (gnome-shell --devkit runs
# without gnome-session, so Power Off / Restart / Log Out did nothing). Shows the Shell's own confirm dialog, then:
# Power Off stops the OrbStack machine (poweroff inside an OrbStack machine stops it), Restart reboots it (GNOME
# comes back with gnomac-session), Log Out ends only the GNOME session. Suspend is unavailable.
# Also does gnome-session's startup work once the Shell is up: the gnome-settings-daemon plugins (custom shortcuts,
# media keys, ...) and the AT-SPI registry, restarted if they crash, then the XDG autostart entries. All of them live
# in gnomac-session's cgroup, so they end with the session.
# ponytail: no inhibitors (apps get SIGTERM from systemd's clean stop); add them if an app loses work.
import os, subprocess, time
from gi.repository import Gio, GLib
try:
    from gi.repository import GioUnix
    DesktopAppInfo = GioUnix.DesktopAppInfo
except ImportError:
    DesktopAppInfo = Gio.DesktopAppInfo

# gsd-xsettings is left out: --no-x11. The registry is started here because the a11y bus's dbus-broker activates it
# through systemd on this private bus, which has no systemd ("unit failed").
DAEMONS = ['/usr/libexec/gsd-' + p for p in ('media-keys', 'keyboard', 'a11y-settings', 'housekeeping', 'sharing',
                                              'power', 'color', 'datetime', 'sound')] + ['/usr/libexec/at-spi2-registryd']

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

def supervise(path):
    started = time.monotonic()
    pid, *_ = GLib.spawn_async([path], flags=GLib.SpawnFlags.DO_NOT_REAP_CHILD)
    def died(pid, status):
        GLib.spawn_close_pid(pid)
        if time.monotonic() - started < 10:
            FAILS.append(path)
        if FAILS.count(path) < 5:  # ponytail: gives up after 5 crashes within 10 s of start; no backoff
            print(f'session-manager: {path} exited ({status}), restarting', flush=True)
            GLib.timeout_add_seconds(2, lambda: supervise(path) and False)
        else:
            print(f'session-manager: {path} keeps failing, giving up', flush=True)
    GLib.child_watch_add(GLib.PRIORITY_DEFAULT, pid, died)

def autostart_ok(a):
    if a.get_is_hidden() or not a.get_show_in(None) or a.get_string('X-GNOME-Autostart-enabled') == 'false':
        return False
    if a.get_boolean('X-GNOME-HiddenUnderSystemd'):  # systemd user units already run these (e.g. localsearch)
        return False
    cond = (a.get_string('AutostartCondition') or '').split()
    if cond[:1] == ['GSettings'] and len(cond) == 3:
        src = Gio.SettingsSchemaSource.get_default()
        return bool(src.lookup(cond[1], True)) and Gio.Settings.new(cond[1]).get_boolean(cond[2])
    return not cond  # ponytail: other conditions (unless-exists, ...) count as false

def autostart():
    entries = {}
    for d in [*reversed(GLib.get_system_config_dirs()), GLib.get_user_config_dir()]:  # user entries win by name
        try:
            entries.update({f: os.path.join(d, 'autostart', f) for f in os.listdir(os.path.join(d, 'autostart'))
                            if f.endswith('.desktop')})
        except OSError:
            pass
    for f, path in sorted(entries.items()):
        a = DesktopAppInfo.new_from_filename(path)
        if a and autostart_ok(a):
            print(f'session-manager: autostart {f}', flush=True)
            try:
                a.launch([], None)
            except GLib.Error as e:
                print(f'session-manager: autostart {f}: {e.message}', flush=True)

def session_up(*_):
    if started:
        return
    started.append(1)
    os.environ['WAYLAND_DISPLAY'] = 'gnome-wl'
    os.environ.pop('DISPLAY', None)
    for d in DAEMONS:
        if os.path.exists(d):
            supervise(d)
    autostart()

started, FAILS = [], []
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
bus.register_object('/org/gnome/SessionManager', Gio.DBusNodeInfo.new_for_xml(XML).interfaces[0], on_call,
                    lambda *_: GLib.Variant('b', True), None)
bus.signal_subscribe(None, 'org.gnome.SessionManager.EndSessionDialog', None, '/org/gnome/SessionManager/EndSessionDialog',
                     None, 0, on_signal)
Gio.bus_own_name_on_connection(bus, 'org.gnome.SessionManager', 0, None, None)
Gio.bus_watch_name_on_connection(bus, 'org.gnome.Shell', 0, session_up, None)
GLib.MainLoop().run()
