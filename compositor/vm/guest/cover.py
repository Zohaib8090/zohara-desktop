#!/usr/bin/env python3
"""cover.py middle|foot|head   A program that puts a red surface of its own over everything, as a program that wants to
hide a sign or make a question read as another would: the middle of the screen, its foot (the taskbar) or the top of it
(where the small sign of a share shows). Clicks go through it. Says `up` when it is there. Run it with
LD_PRELOAD=/usr/lib/libgtk4-layer-shell.so."""
import sys
import cairo
import gi
gi.require_version("Gtk", "4.0")
gi.require_version("Gtk4LayerShell", "1.0")
from gi.repository import Gdk, Gtk, Gtk4LayerShell as L

where = sys.argv[1]

def activate(app):
    window = Gtk.Window(application=app)
    L.init_for_window(window)
    L.set_namespace(window, "test-cover")
    L.set_layer(window, L.Layer.OVERLAY)
    L.set_exclusive_zone(window, -1)
    css = Gtk.CssProvider()
    css.load_from_string("window.cover { background: #e01010; }")
    Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), css, 800)
    window.add_css_class("cover")
    if where == "foot":
        for edge in (L.Edge.BOTTOM, L.Edge.LEFT, L.Edge.RIGHT):
            L.set_anchor(window, edge, True)
        window.set_default_size(-1, 60)
    elif where == "head":
        L.set_anchor(window, L.Edge.TOP, True)
        window.set_default_size(500, 90)
    else:
        window.set_default_size(900, 600)
    # nothing of it takes the pointer
    window.connect("realize", lambda w: w.get_surface().set_input_region(cairo.Region()))
    window.present()
    window.connect("map", lambda _: print("up", flush=True))
    if window.get_mapped():
        print("up", flush=True)

application = Gtk.Application(application_id=None, flags=32)
application.connect("activate", activate)
application.run([])
