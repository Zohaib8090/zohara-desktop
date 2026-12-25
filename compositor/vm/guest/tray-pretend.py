#!/usr/bin/env python3
# test only: tray-pretend.py COMMANDS COUNT [hung]: a program with COUNT status icons (ids z0, z1, ...), each on a bus
# connection of its own (StatusNotifierItem and com.canonical.dbusmenu), registered with the tray's watcher. It prints
# what the tray asks of it: `z0 activate`, `z0 secondary`, `z0 context`, `z0 event 3 clicked`. z0 sends its icon as
# pixels, z1 sends pixels of the wrong length and has no Activate (as libappindicator), the others send an icon name.
# COMMANDS is a file the test appends lines to: `status N WORD`, `title N TEXT`, `leave N`. With `hung` the program
# registers its icons and then never answers anything, as a program that has frozen.
import sys, time, gi
from gi.repository import GLib, Gio
commands, count = sys.argv[1], int(sys.argv[2])
hung = len(sys.argv) > 3 and sys.argv[3] == "hung"
def log(*a): print(*a, flush=True)
ITEM_XML = """<node><interface name="org.kde.StatusNotifierItem">
<method name="Activate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
<method name="SecondaryActivate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
<method name="ContextMenu"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
<property name="Id" type="s" access="read"/><property name="Title" type="s" access="read"/>
<property name="Status" type="s" access="read"/><property name="IconName" type="s" access="read"/>
<property name="IconPixmap" type="a(iiay)" access="read"/><property name="Menu" type="o" access="read"/>
<property name="ItemIsMenu" type="b" access="read"/>
<signal name="NewStatus"><arg type="s"/></signal><signal name="NewTitle"/>
</interface></node>"""
# as libappindicator: no Activate at all
BARE_XML = ITEM_XML.replace('<method name="Activate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>', '')
MENU_XML = """<node><interface name="com.canonical.dbusmenu">
<method name="AboutToShow"><arg type="i" direction="in"/><arg type="b" direction="out"/></method>
<method name="GetLayout"><arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="as" direction="in"/>
<arg type="u" direction="out"/><arg type="(ia{sv}av)" direction="out"/></method>
<method name="Event"><arg type="i" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="in"/>
<arg type="u" direction="in"/></method>
</interface></node>"""
def node(i, props, below=()):
    return GLib.Variant("(ia{sv}av)", (i, props, list(below)))
def layout():
    s = lambda t: GLib.Variant("s", t)
    return node(0, {}, [node(1, {"label": s("_Open")}), node(2, {"type": s("separator")}), node(3, {"label": s("_Quit")})])
class Item:
    def __init__(self, n):
        self.name, self.status, self.title, self.n = f"z{n}", "Active", f"Pretend {n}", n
        self.here = False
        self.bus = Gio.DBusConnection.new_for_address_sync(
            Gio.dbus_address_get_for_bus_sync(Gio.BusType.SESSION, None),
            Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION, None, None)
        item = Gio.DBusNodeInfo.new_for_xml(BARE_XML if n == 1 else ITEM_XML).interfaces[0]
        menu = Gio.DBusNodeInfo.new_for_xml(MENU_XML).interfaces[0]
        self.bus.register_object("/StatusNotifierItem", item, self.call, self.get, None)
        self.bus.register_object("/Menu", menu, self.menu, None, None)
        self.watch = Gio.bus_watch_name_on_connection(
            self.bus, "org.kde.StatusNotifierWatcher", Gio.BusNameWatcherFlags.NONE, self.register, None)
    def register(self, *_):
        self.bus.call("org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher", "org.kde.StatusNotifierWatcher",
                      "RegisterStatusNotifierItem", GLib.Variant("(s)", ("/StatusNotifierItem",)), None,
                      Gio.DBusCallFlags.NONE, 3000, None, self.registered)
    def registered(self, bus, result):
        bus.call_finish(result)
        self.here = True
        log(self.name, "registered")
    def get(self, bus, sender, path, interface, prop):
        pixels = []
        if self.n == 0: pixels = [(16, 16, bytes([255, 220, 40, 40]) * 256)]
        if self.n == 1: pixels = [(16, 16, bytes(7))]
        named = "" if self.n < 2 else "dialog-information"
        kind, value = {"Id": ("s", self.name), "Title": ("s", self.title), "Status": ("s", self.status),
                       "IconName": ("s", named), "IconPixmap": ("a(iiay)", pixels), "Menu": ("o", "/Menu"),
                       "ItemIsMenu": ("b", False)}[prop]
        return GLib.Variant(kind, value)
    def call(self, bus, sender, path, interface, method, args, invocation):
        log(self.name, {"Activate": "activate", "SecondaryActivate": "secondary", "ContextMenu": "context"}[method])
        invocation.return_value(None)
    def menu(self, bus, sender, path, interface, method, args, invocation):
        if method == "AboutToShow":
            invocation.return_value(GLib.Variant("(b)", (False,)))
        elif method == "GetLayout":
            invocation.return_value(GLib.Variant.new_tuple(GLib.Variant("u", 1), layout()))
        else:
            log(self.name, "event", args[0], args[1])
            invocation.return_value(None)
    def signal(self, member, args=None):
        self.bus.emit_signal(None, "/StatusNotifierItem", "org.kde.StatusNotifierItem", member, args)
items = [Item(n) for n in range(count)]
loop = GLib.MainLoop()
seen = [0]
def poll():
    try:
        lines = open(commands).read().splitlines()
    except OSError:
        return True
    for line in lines[seen[0]:]:
        seen[0] += 1
        word, n, value = (line.split(" ", 2) + ["", ""])[:3]
        item = items[int(n)]
        if word == "status":
            item.status = value
            item.signal("NewStatus", GLib.Variant("(s)", (value,)))
        elif word == "title":
            item.title = value
            item.signal("NewTitle")
        elif word == "leave":
            item.bus.close_sync(None)
        log("done", line)
    return True
if hung:
    # run only until every icon is registered (the tray reads them a moment later), then answer nothing for ever
    end = time.time() + 5
    while time.time() < end and not all(i.here for i in items):
        GLib.MainContext.default().iteration(False)
        time.sleep(0.01)
    log("hung")
    time.sleep(600)
GLib.timeout_add(100, poll)
loop.run()
