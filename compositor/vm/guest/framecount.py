#!/usr/bin/env python3
# test only: framecount.py NAME: a plain window whose frame clock is counted. Each frame GTK draws is one tick; the
# count of each second is logged as "NAME frames N". A window the compositor hides is told to draw once a second,
# so its count falls to about 1.
import sys, gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk, GLib
name = sys.argv[1]
count = [0]
def log(*a): print(name, *a, flush=True)
def tick(widget, clock):
    count[0] += 1
    # a real redraw each tick: with nothing to draw GTK commits nothing, waits for no frame callback and ticks by its own clock
    widget.get_child().set_label("Frames %s %d" % (name, count[0]))
    return GLib.SOURCE_CONTINUE
def second():
    log("frames", count[0])
    count[0] = 0
    return GLib.SOURCE_CONTINUE
def activate(app):
    w = Gtk.ApplicationWindow(application=app, title=name); w.set_default_size(400, 300)
    lab = Gtk.Label(label="Frames " + name); lab.add_css_class("title-1"); w.set_child(lab)
    w.add_tick_callback(tick)
    GLib.timeout_add(1000, second)
    w.present()
a = Gtk.Application(application_id=None, flags=32); a.connect("activate", activate); a.run([])
