#!/usr/bin/env python3
# test only: win.py NAME [maximized|fullscreen] [alone] [twin] [modal] [secret]
import sys, gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk, GLib, Gdk
name = sys.argv[1]; start = sys.argv[2] if len(sys.argv) > 2 else ""
def log(*a): print(name, *a, flush=True)
# "alone": an app_id of its own (NAME); otherwise every win.py window counts as one program
if "alone" in sys.argv[2:]: GLib.set_prgname(name)
def activate(app):
    # always light, whatever the desktop's setting is: the tests know these windows by their colour
    look = Gtk.Settings.get_default(); look.set_property("gtk-application-prefer-dark-theme", False)
    if look.find_property("gtk-interface-color-scheme"): look.set_property("gtk-interface-color-scheme", Gtk.InterfaceColorScheme.LIGHT)
    w = Gtk.ApplicationWindow(application=app, title=name); w.set_default_size(560, 360)
    h = Gtk.HeaderBar(); h.set_decoration_layout(":minimize,maximize,close"); w.set_titlebar(h)
    m = Gtk.MenuButton(label="Menu"); p = Gtk.Popover(); v = Gtk.Box(orientation=1, spacing=6)
    for t in ("Alpha item", "Beta item"):
        b = Gtk.Button(label=t); b.connect("clicked", lambda b: log("menu item", b.get_label())); v.append(b)
    def dialog(_):
        p.popdown()
        d = Gtk.Window(title="DLG", transient_for=w, modal="modal" in sys.argv[2:]); d.set_default_size(300, 160); e = Gtk.Entry(margin_top=30, margin_start=30, margin_end=30)
        e.connect("changed", lambda e: log("dialog text", e.get_text())); d.set_child(e); d.present(); e.grab_focus(); log("dialog open")
    bd = Gtk.Button(label="Dialog item"); bd.connect("clicked", dialog); v.append(bd)
    p.set_child(v); m.set_popover(p); p.connect("notify::visible", lambda p, _: log("menu visible", p.get_visible())); h.pack_start(m)
    box = Gtk.Box(orientation=1, spacing=8, margin_top=20, margin_start=20, margin_end=20)
    lab = Gtk.Label(label="Window " + name); lab.add_css_class("title-1"); box.append(lab)
    en = Gtk.Entry(); en.connect("changed", lambda e: log("text", e.get_text())); box.append(en); w.set_child(box)
    # "secret": the field takes a password (test text only)
    if "secret" in sys.argv[2:]: en.set_input_purpose(Gtk.InputPurpose.PASSWORD); en.set_visibility(False)
    k = Gtk.EventControllerKey()
    def key(c, val, *_):
        if val == Gdk.KEY_F11: w.unfullscreen() if w.is_fullscreen() else w.fullscreen(); return True
        return False
    k.connect("key-pressed", key); w.add_controller(k)
    last = [None]; sizes = [None]
    def watch():
        s = (w.get_width(), w.get_height(), w.is_maximized(), w.is_fullscreen(), w.is_active())
        if s != last[0]: last[0] = s; log("state w=%d h=%d max=%s full=%s active=%s" % s)
        surface = w.get_surface()
        size = surface.get_scale() if surface else 0
        if size != sizes[0]:
            sizes[0] = size; log("drawn at size %s" % size)
        return True
    GLib.timeout_add(250, watch)
    w.connect("close-request", lambda *_: (log("closed"), False)[1])
    if start == "maximized": w.maximize()
    if start == "fullscreen": w.fullscreen()
    w.present(); en.grab_focus()
    # "modal": its dialog opens by itself a moment later, as a modal one (xdg-dialog-v1 through GTK)
    if "modal" in sys.argv[2:]: GLib.timeout_add(1200, lambda: (dialog(None), False)[1])
    # "twin": a second window of this same program (the same client), for tests of one program's windows
    if "twin" in sys.argv[2:]:
        t = Gtk.ApplicationWindow(application=app, title=name + "B"); t.set_default_size(420, 260)
        t.set_child(Gtk.Label(label="Twin " + name)); t.present()
        t.connect("close-request", lambda *_: (log("twin closed"), False)[1])
        tlast = [None]
        def twin_watch():
            if t.is_active() != tlast[0]: tlast[0] = t.is_active(); log("twin state active=%s" % tlast[0])
            return True
        GLib.timeout_add(250, twin_watch)
a = Gtk.Application(application_id=None, flags=32); a.connect("activate", activate); a.run([])
