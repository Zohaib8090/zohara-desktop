#!/usr/bin/env python3
# test only: a bottom bar that takes the keyboard on demand, with a text box, a menu and a submenu
import gi
gi.require_version("Gtk", "4.0"); gi.require_version("Gtk4LayerShell", "1.0")
from gi.repository import Gtk, Gtk4LayerShell as L
def log(*a): print("dock", *a, flush=True)
def activate(app):
    w = Gtk.Window(application=app); L.init_for_window(w); L.set_namespace(w, "test-dock"); L.set_layer(w, L.Layer.TOP)
    for e in (L.Edge.BOTTOM, L.Edge.LEFT, L.Edge.RIGHT): L.set_anchor(w, e, True)
    L.set_keyboard_mode(w, L.KeyboardMode.ON_DEMAND); L.auto_exclusive_zone_enable(w); w.set_size_request(-1, 60)
    box = Gtk.Box(spacing=12, margin_start=12, margin_end=12)
    en = Gtk.Entry(width_request=300, valign=3); en.connect("changed", lambda e: log("text", e.get_text())); box.append(en)
    m = Gtk.MenuButton(label="Dock menu", valign=3); p = Gtk.Popover(); v = Gtk.Box(orientation=1, spacing=6, width_request=160)
    sm = Gtk.MenuButton(label="Submenu"); sp = Gtk.Popover(); sv = Gtk.Box(orientation=1, width_request=140)
    b = Gtk.Button(label="Deep item"); b.connect("clicked", lambda b: log("deep item")); sv.append(b); sp.set_child(sv); sm.set_popover(sp); sm.set_direction(Gtk.ArrowType.RIGHT)
    sp.connect("notify::visible", lambda p, _: log("sub visible", p.get_visible()))
    v.append(sm); p.set_child(v); m.set_popover(p); p.connect("notify::visible", lambda p, _: log("menu visible", p.get_visible())); box.append(m)
    w.set_child(box); w.present(); log("up")
a = Gtk.Application(application_id=None, flags=32); a.connect("activate", activate); a.run([])
