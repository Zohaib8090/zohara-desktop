#!/usr/bin/env python3
# test only: unsaved.py NAME: a window that refuses to close, as a program with unsaved changes does. Every close is refused
# and logged ("refused"), whether the shell asks for it or a person does. Ctrl+D, or SIGUSR1 from a test, discards the
# changes: the window closes and logs "closed".
import signal, sys, gi
gi.require_version("Gtk", "4.0")
from gi.repository import GLib, Gtk, Gdk
name = sys.argv[1]
def log(*a): print(name, *a, flush=True)
def activate(app):
    w = Gtk.ApplicationWindow(application=app, title=name); w.set_default_size(420, 260)
    w.set_child(Gtk.Label(label="Unsaved " + name))
    discard = [False]
    def close_request(*_):
        if discard[0]:
            log("closed")
            return False
        log("refused")
        return True
    def throw_away():
        discard[0] = True
        log("discarding")
        w.close()
    def key(c, val, code, state):
        if val == Gdk.KEY_d and state & Gdk.ModifierType.CONTROL_MASK:
            throw_away()
            return True
        return False
    GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, signal.SIGUSR1, lambda: (throw_away(), False)[1])
    k = Gtk.EventControllerKey(); k.connect("key-pressed", key); w.add_controller(k)
    w.connect("close-request", close_request)
    w.present()
a = Gtk.Application(application_id=None, flags=32); a.connect("activate", activate); a.run([])
