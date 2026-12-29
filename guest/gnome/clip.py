#!/usr/bin/python3
# SPDX-License-Identifier: GPL-2.0-or-later
# wl-copy and wl-paste for GNOME, as far as clip-sink.py uses them. Mutter lets no program watch the clipboard (no data-control), so
# this asks our Shell extension. The session step links both names to it in /opt/gnomac/gnome, which comes first in the clipboard service's PATH.
import os, sys, tempfile
from gi.repository import Gio, GLib
bus = Gio.bus_get_sync(Gio.BusType.SESSION); arg = sys.argv[1:]; mime = arg[arg.index('-t') + 1] if '-t' in arg else 'text/plain;charset=utf-8'
def shell(method, *a):
    return bus.call_sync('dev.gnomac.Shell', '/dev/gnomac/Shell', 'dev.gnomac.Shell', method, GLib.Variant('(%s)' % ('s' * len(a)), a), None, Gio.DBusCallFlags.NO_AUTO_START, 8000)
def there(): print(flush=True)
if '--watch' in arg: # one line now and one for each change, until GNOME ends
    loop = GLib.MainLoop()
    bus.signal_subscribe('dev.gnomac.Shell', 'dev.gnomac.Shell', 'Changed', None, None, 0, lambda *_: there())
    Gio.bus_watch_name_on_connection(bus, 'dev.gnomac.Shell', 0, lambda *_: there(), lambda *_: loop.quit()); loop.run()
elif '-l' in arg: print(*shell('Types').unpack()[0], sep='\n')
else:
    with tempfile.NamedTemporaryFile(dir=os.environ['XDG_RUNTIME_DIR']) as f: # memory, and only this user's
        if sys.argv[0].endswith('wl-copy'): f.write(sys.stdin.buffer.read()); f.flush(); shell('Write', mime, f.name)
        else: shell('Read', mime, f.name); sys.stdout.buffer.write(open(f.name, 'rb').read())
