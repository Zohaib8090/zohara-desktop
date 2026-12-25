#!/usr/bin/env python3
# test only: launcher-pretend.py NAME COMMANDS: a window whose program (app id NAME) sends Unity launcher signals for itself
# on the session bus, as Firefox or Telegram do, and keeps its bus name until it is killed. COMMANDS is a file the test
# appends one line to at a time: `count N` (0 hides the count), `progress F` (0 to 1), `urgent 0` or `urgent 1`, or `leave`
# (gives up the bus name, the window stays). Each other line
# sends one update with everything set so far.
import sys, gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk, GLib, Gio
name, commands = sys.argv[1], sys.argv[2]
def log(*a): print(name, *a, flush=True)
# the window's app id is the program's name, as the taskbar and the launcher name see it
GLib.set_prgname(name)
# a connection of its own, so that `leave` can give up the bus name while the window stays
bus = Gio.DBusConnection.new_for_address_sync(
    Gio.dbus_address_get_for_bus_sync(Gio.BusType.SESSION, None),
    Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION, None, None)
PATH = "/com/canonical/unity/launcherentry/1"
state = {"count": None, "progress": None, "urgent": False}
seen = [0]
def send():
    props = {"urgent": GLib.Variant("b", state["urgent"])}
    if state["count"] is not None:
        props["count"] = GLib.Variant("x", state["count"])
        props["count-visible"] = GLib.Variant("b", True)
    if state["progress"] is not None:
        props["progress"] = GLib.Variant("d", state["progress"])
        props["progress-visible"] = GLib.Variant("b", True)
    bus.emit_signal(None, PATH, "com.canonical.Unity.LauncherEntry", "Update",
                    GLib.Variant("(sa{sv})", (f"application://{name}.desktop", props)))
    log("sent", sorted(props))
def poll():
    try:
        lines = open(commands).read().splitlines()
    except OSError:
        return True
    for line in lines[seen[0]:]:
        seen[0] += 1
        word, _, value = line.partition(" ")
        if word == "leave":
            bus.close_sync(None)
            log("left the bus")
            continue
        try:
            if word == "count": state["count"] = int(value)
            elif word == "progress": state["progress"] = float(value)
            elif word == "urgent": state["urgent"] = value.strip() == "1"
            else:
                log("unknown", word)
                continue
        except ValueError:
            log("bad value", line)
            continue
        send()
    return True
def activate(app):
    w = Gtk.ApplicationWindow(application=app, title=name)
    w.set_default_size(420, 260)
    w.set_child(Gtk.Label(label="Pretend " + name))
    w.present()
    GLib.timeout_add(200, poll)
a = Gtk.Application(application_id=None, flags=32)
a.connect("activate", activate)
a.run([])
