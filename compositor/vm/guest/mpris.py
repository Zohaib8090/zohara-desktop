#!/usr/bin/env python3
"""Test only: a media player on the session bus. `mpris.py LOG` writes each control it is told into LOG and changes
between Playing and Paused on PlayPause. `name=X` takes the bus name org.mpris.MediaPlayer2.X, for two at once. `mpris.py LOG hang` answers no question about itself, to show that the lock
screen does not wait for it."""
import sys, time
from gi.repository import Gio, GLib

XML = '''<node><interface name="org.mpris.MediaPlayer2.Player">
<method name="Previous"/><method name="PlayPause"/><method name="Next"/>
<property name="PlaybackStatus" type="s" access="read"/><property name="Metadata" type="a{sv}" access="read"/>
</interface></node>'''
log, hang = sys.argv[1], 'hang' in sys.argv[2:]
name = next((a[5:] for a in sys.argv[2:] if a.startswith('name=')), 'zoharatest')
playing = True

def told(conn, sender, path, iface, method, params, invocation):
    global playing
    with open(log, 'a') as f:
        f.write(method + '\n')
    if method == 'PlayPause':
        playing = not playing
    invocation.return_value(None)

def asked(conn, sender, path, iface, name):
    if hang:
        time.sleep(3600)
    if name == 'PlaybackStatus':
        return GLib.Variant('s', 'Playing' if playing else 'Paused')
    return GLib.Variant('a{sv}', {'xesam:title': GLib.Variant('s', 'A test song with a long title'),
                                  'xesam:artist': GLib.Variant('as', ['Somebody'])})

bus = Gio.bus_get_sync(Gio.BusType.SESSION)
bus.register_object('/org/mpris/MediaPlayer2', Gio.DBusNodeInfo.new_for_xml(XML).interfaces[0], told, asked, None)
Gio.bus_own_name_on_connection(bus, 'org.mpris.MediaPlayer2.' + name, Gio.BusNameOwnerFlags.NONE, None, None)
GLib.MainLoop().run()
