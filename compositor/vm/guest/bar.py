#!/usr/bin/env python3
# test only: bar.py bar | launcher
import sys, gi
gi.require_version("Gtk", "4.0"); gi.require_version("Gtk4LayerShell", "1.0")
from gi.repository import Gtk, Gtk4LayerShell as L, Gdk, GLib
mode = sys.argv[1]
def log(*a): print(mode, *a, flush=True)
def activate(app):
    w = Gtk.Window(application=app)
    L.init_for_window(w); L.set_namespace(w, "test-" + mode)
    css = Gtk.CssProvider(); css.load_from_string("window.bar { background: #2d6cdf; color: white; } window.launcher { background: #7b2dd1; color: white; }")
    Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), css, 800)
    w.add_css_class(mode)
    box = Gtk.Box(spacing=12, margin_start=12, margin_end=12)
    if mode == "bar":
        L.set_layer(w, L.Layer.TOP)
        for e in (L.Edge.TOP, L.Edge.LEFT, L.Edge.RIGHT): L.set_anchor(w, e, True)
        L.auto_exclusive_zone_enable(w); w.set_size_request(-1, 44)
        box.append(Gtk.Label(label="TEST BAR"))
        m = Gtk.MenuButton(label="Bar menu"); p = Gtk.Popover(); v = Gtk.Box(orientation=1, spacing=6)
        for t in ("First item", "Second item", "Third item"):
            b = Gtk.Button(label=t); b.connect("clicked", lambda b: log("menu item", b.get_label())); v.append(b)
        p.set_child(v); m.set_popover(p); p.connect("notify::visible", lambda p, _: log("menu visible", p.get_visible())); box.append(m)
    else:
        L.set_layer(w, L.Layer.OVERLAY); L.set_keyboard_mode(w, L.KeyboardMode.EXCLUSIVE); w.set_size_request(420, 90)
        en = Gtk.Entry(hexpand=True, placeholder_text="launcher"); en.connect("changed", lambda e: log("text", e.get_text()))
        box.append(en)
        k = Gtk.EventControllerKey()
        def key(c, val, *_):
            if val == Gdk.KEY_Escape: log("escape"); app.quit(); return True
            return False
        k.set_propagation_phase(Gtk.PropagationPhase.CAPTURE); k.connect("key-pressed", key); w.add_controller(k)
    w.set_child(box); w.present(); log("up")
a = Gtk.Application(application_id=None, flags=32); a.connect("activate", activate); a.run([])
