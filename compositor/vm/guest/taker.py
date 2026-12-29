#!/usr/bin/env python3
"""taker.py SCREEN GO [SESSION]   A program that tries to get a share the person allows to another one. It calls
xdg-desktop-portal-wlr itself, naming the screen in "restore data" so that no chooser runs for it. It waits for the file
GO, then queues its calls behind whatever that program is busy with (the other program's picker). With SESSION it instead
asks to start that session, which is the other program's. Says on standard output what came of it: `ready`, `queued`,
`started RESPONSE NODE`, `error ...`, `frames N`, `middle RRGGBB`."""
import os, sys, time
import gi
gi.require_version('Gst', '1.0')
from gi.repository import Gio, GLib, Gst

screen, go = sys.argv[1], sys.argv[2]
other = sys.argv[3] if len(sys.argv) > 3 else None
say = lambda *words: print(*words, flush=True)
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
NAME, PATH, CAST = 'org.freedesktop.impl.portal.desktop.wlr', '/org/freedesktop/portal/desktop', 'org.freedesktop.impl.portal.ScreenCast'
REQUEST, SESSION = '/org/freedesktop/portal/desktop/request/taker/%s', '/org/freedesktop/portal/desktop/session/taker/one'
loop = GLib.MainLoop()
Gst.init(None)

def call(method, args, then=None):
    """Sends the call now; `then` gets the answer when it comes."""
    def done(_source, result):
        try:
            values = bus.call_finish(result).unpack()
        except GLib.Error as e:
            say('error', method, e.message)
            return
        if then:
            then(*values)
    bus.call(NAME, PATH, CAST, method, args, None, 0, 600000, None, done)

def watch(node):
    pipe = Gst.parse_launch(f'pipewiresrc path={node} ! videoconvert ! video/x-raw,format=RGB ! fakesink name=end sync=false signal-handoffs=true')
    seen = {'n': 0, 'middle': '?'}
    def frame(_sink, buffer, pad):
        shape = pad.get_current_caps().get_structure(0)
        width, height = shape.get_value('width'), shape.get_value('height')
        ok, mapped = buffer.map(Gst.MapFlags.READ)
        if ok:
            data = bytes(mapped.data)
            buffer.unmap(mapped)
            at = height // 2 * (len(data) // height) + width // 2 * 3
            seen['n'] += 1
            seen['middle'] = data[at:at + 3].hex().upper()
    def tell():
        say('frames', seen['n'])
        say('middle', seen['middle'])
        return True
    pipe.get_by_name('end').connect('handoff', frame)
    pipe.set_state(Gst.State.PLAYING)
    GLib.timeout_add(1000, tell)

def started(response, results):
    streams = results.get('streams') or [(0, {})]
    say('started', response, streams[0][0])
    if response == 0:
        watch(streams[0][0])

def fire():
    if not os.path.exists(go):
        return True
    session = other or SESSION
    if not other:
        restore = GLib.Variant('(suv)', ('wlroots', 1, GLib.Variant('a{sv}', {'output_name': GLib.Variant('s', screen)})))
        call('SelectSources', GLib.Variant('(oosa{sv})', (REQUEST % 'b', session, '', {'types': GLib.Variant('u', 1), 'restore_data': restore})))
    call('Start', GLib.Variant('(oossa{sv})', (REQUEST % 'c', session, '', '', {})), started)
    bus.flush_sync(None)
    say('queued')
    return False

if not other:
    call('CreateSession', GLib.Variant('(oosa{sv})', (REQUEST % 'a', SESSION, '', {})), lambda *_: say('ready'))
else:
    say('ready')
GLib.timeout_add(100, fire)
loop.run()
