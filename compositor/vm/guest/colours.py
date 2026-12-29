#!/usr/bin/env python3
# test only: colours.py [WIDTH HEIGHT | maximized]
# A window whose colour changes every second (red, green, blue, and round again) with a white square that moves across
# it, so that a recording can be told apart from a still picture and its time from its colour.
import sys, time, gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk, GLib

COLOURS = [(230, 30, 30), (30, 190, 60), (40, 70, 220)]
args = sys.argv[1:]
began = time.monotonic()


def draw(_area, cr, width, height):
    passed = time.monotonic() - began
    r, g, b = COLOURS[int(passed) % len(COLOURS)]
    cr.set_source_rgb(r / 255, g / 255, b / 255)
    cr.paint()
    cr.set_source_rgb(1, 1, 1)
    cr.rectangle((passed * 90) % max(width - 40, 1), height - 80, 40, 40)
    cr.fill()


def activate(app):
    w = Gtk.ApplicationWindow(application=app, title="COLOURS")
    w.set_decorated(False)
    size = (int(args[0]), int(args[1])) if len(args) == 2 else (480, 300)
    w.set_default_size(*size)
    area = Gtk.DrawingArea()
    area.set_draw_func(draw)
    w.set_child(area)
    GLib.timeout_add(40, lambda: (area.queue_draw(), True)[1])
    last = [None]

    def watch():
        now = (w.get_width(), w.get_height())
        if now != last[0]:
            last[0] = now
            print("colours size", *now, flush=True)
        return True

    GLib.timeout_add(200, watch)
    if args == ["maximized"]:
        w.maximize()
    w.present()


GLib.set_prgname("COLOURS")
a = Gtk.Application(application_id=None, flags=32)
a.connect("activate", activate)
a.run([])
