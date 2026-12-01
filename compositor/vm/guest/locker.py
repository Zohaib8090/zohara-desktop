#!/usr/bin/env python3
"""Test only: a lock screen. locker.py NAME - magenta screens with a text box; typing "open" and Enter unlocks."""
import sys, gi
gi.require_version("Gtk", "4.0"); gi.require_version("Gtk4SessionLock", "1.0")
from gi.repository import Gtk, Gdk, GLib, Gtk4SessionLock as SL
name = sys.argv[1]
def log(*a): print(name, *a, flush=True)
def activate(app):
    css = Gtk.CssProvider(); css.load_from_string("window.lock { background: #d02090; color: white; }")
    Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), css, 800)
    lock = SL.Instance.new()
    lock.connect("locked", lambda *_: log("lock locked"))
    lock.connect("failed", lambda *_: (log("lock failed"), app.quit()))
    def window(monitor):
        w = Gtk.Window(application=app); w.add_css_class("lock")
        e = Gtk.Entry(halign=3, valign=3, width_request=300)
        e.connect("changed", lambda e: log("text", e.get_text()))
        def go(e):
            if e.get_text().endswith("open"):
                log("lock unlocking"); lock.unlock(); Gdk.Display.get_default().sync(); app.quit()
        e.connect("activate", go); w.set_child(e); e.grab_focus()
        lock.assign_window_to_monitor(w, monitor); w.present()
    if not lock.lock(): log("lock refused at start"); app.quit(); return
    monitors = Gdk.Display.get_default().get_monitors()
    for i in range(monitors.get_n_items()): window(monitors.get_item(i))
    app.keep = lock; app.hold()
a = Gtk.Application(application_id=None, flags=32); a.connect("activate", activate); a.run([])
