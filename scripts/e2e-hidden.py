#!/usr/bin/python3
# The machine's part of e2e-hidden.sh: a window in the open Plasma that always moves, and how many frames it was asked for, each second.
import os, sys, time
os.environ['GSK_RENDERER'] = 'cairo'  # drawn by the GPU, it would wait for its last frame and count nothing
import gi
gi.require_version('Gtk', '4.0')
from gi.repository import GLib, Gtk

n = 0


def tick(area, clock):
    global n
    n += 1
    area.queue_draw()
    return True


def draw(area, cr, w, h):
    cr.set_source_rgb(.2, .4, .8); cr.paint()
    cr.set_source_rgb(1, 1, 1); cr.rectangle((time.time() * 200) % w, 0, 40, h); cr.fill()


def second():
    global n
    print(int(time.time()), n, flush=True); n = 0
    return True


def activate(app):
    w = Gtk.ApplicationWindow(application=app, title='Test ' + os.uname().nodename, default_width=600, default_height=300)
    a = Gtk.DrawingArea(); a.set_draw_func(draw); a.add_tick_callback(tick)
    w.set_child(a); w.present()
    GLib.timeout_add(1000, second)


app = Gtk.Application(application_id='dev.gnomac.moves'); app.connect('activate', activate); sys.exit(app.run([]))
