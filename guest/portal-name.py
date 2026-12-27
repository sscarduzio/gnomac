#!/usr/bin/python3
# Frees org.freedesktop.portal.Desktop for Plasma or Omarchy, before it starts (run by its session.sh in the background).
# OrbStack's settings-portal (it only answers "is the Mac dark?") holds the name on the user bus and refuses to be
# replaced: they would have no portal (file dialogs, camera and screen sharing for Flatpaks, dark style for GTK).
# So: end it and take the name, replaceably, until xdg-desktop-portal --replace (portal.conf) takes it over. OrbStack
# restarts its helper at once, which also points the user manager's WAYLAND_DISPLAY at OrbStack's display: "ready"
# is printed only after that, so the desktop's own value is the last one set. (GNOME isn't affected: private bus.)
import subprocess, sys, time
from gi.repository import Gio, GLib

NAME = 'org.freedesktop.portal.Desktop'
loop = GLib.MainLoop()
env = lambda: subprocess.run(['systemctl', '--user', 'show-environment'], capture_output=True, text=True).stdout

held = []

def acquired(*_):
    held.append(1)
    end = time.monotonic() + 5  # the helper is back once the variable is
    while 'WAYLAND_DISPLAY=' not in env() and time.monotonic() < end:
        time.sleep(0.1)
    print('ready', flush=True)
    GLib.timeout_add_seconds(120, loop.quit)  # Plasma's portal never came: OrbStack's helper gets the name back

def lost(*_):
    if held:
        loop.quit()  # replaced by Plasma's portal: done

def give_up():
    if not held:
        print('no portal name', file=sys.stderr, flush=True)
        loop.quit()

subprocess.run(['systemctl', '--user', 'unset-environment', 'WAYLAND_DISPLAY'])
Gio.bus_own_name(Gio.BusType.SESSION, NAME, Gio.BusNameOwnerFlags.ALLOW_REPLACEMENT, None, acquired, lost)
subprocess.run(['pkill', '-xf', '.*/settings-portal'])
GLib.timeout_add_seconds(8, give_up)
loop.run()
