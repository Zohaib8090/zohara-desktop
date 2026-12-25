#!/usr/bin/env python3
"""sharer.py [TYPES]   Asks the portal to share (1 a screen, 2 a window, 3 either), as a call does, and says on standard
output what came of it: `sources N`, `answer N` (0 yes, 1 no), `stream NODE`, `frames N WxH` every second, `closed`.
Needs python-gobject, and for the frames gstreamer's Python parts and gst-plugin-pipewire."""
import os, sys
import gi
gi.require_version('Gst', '1.0')
from gi.repository import Gio, GLib, Gst

types = int(sys.argv[1]) if len(sys.argv) > 1 else 3
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
NAME, PATH, CAST = 'org.freedesktop.portal.Desktop', '/org/freedesktop/portal/desktop', 'org.freedesktop.portal.ScreenCast'
loop = GLib.MainLoop()
say = lambda *words: print(*words, flush=True)
count = 0

def call(method, args):
    return bus.call_sync(NAME, PATH, CAST, method, args, None, 0, 600000, None)

def request(method, before, options, then):
    """Calls a method that answers with a Response signal."""
    global count
    count += 1
    token = f'zohara{count}'
    path = f"{PATH}/request/{bus.get_unique_name()[1:].replace('.', '_')}/{token}"
    def answered(_bus, _sender, _path, _interface, _signal, values):
        bus.signal_unsubscribe(sub)
        then(*values.unpack())
    sub = bus.signal_subscribe(NAME, 'org.freedesktop.portal.Request', 'Response', path, None, 0, answered)
    options = dict(options, handle_token=GLib.Variant('s', token))
    call(method, GLib.Variant.new_tuple(*before, GLib.Variant('a{sv}', options)))

def created(answer, values):
    global session
    session = values['session_handle']
    bus.signal_subscribe(NAME, 'org.freedesktop.portal.Session', 'Closed', session, None, 0, lambda *_: (say('closed'), loop.quit()))
    request('SelectSources', [GLib.Variant('o', session)], {'types': GLib.Variant('u', types), 'cursor_mode': GLib.Variant('u', 2)}, selected)

def selected(answer, values):
    if answer != 0:
        say('answer', answer); loop.quit(); return
    request('Start', [GLib.Variant('o', session), GLib.Variant('s', '')], {}, started)

def started(answer, values):
    say('answer', answer)
    if answer != 0:
        loop.quit(); return
    node = values['streams'][0][0]
    say('stream', node)
    got, fds = bus.call_with_unix_fd_list_sync(NAME, PATH, CAST, 'OpenPipeWireRemote',
        GLib.Variant('(oa{sv})', (session, {})), None, 0, -1, None, None)
    fd = os.dup(fds.get(got.unpack()[0]))
    global pipe
    pipe = Gst.parse_launch(f'pipewiresrc fd={fd} path={node} ! videoconvert ! video/x-raw,format=RGB ! fakesink name=end sync=false signal-handoffs=true')
    seen = {'n': 0, 'size': '?'}
    def frame(_sink, buffer, pad):
        shape = pad.get_current_caps().get_structure(0)
        seen['n'] += 1
        seen['size'] = f"{shape.get_value('width')}x{shape.get_value('height')}"
    pipe.get_by_name('end').connect('handoff', frame)
    pipe.set_state(Gst.State.PLAYING)
    GLib.timeout_add(1000, lambda: (say('frames', seen['n'], seen['size']), True)[1])

Gst.init(None)
known = bus.call_sync(NAME, PATH, 'org.freedesktop.DBus.Properties', 'Get', GLib.Variant('(ss)', (CAST, 'AvailableSourceTypes')), None, 0, -1, None)
say('sources', known.unpack()[0])
request('CreateSession', [], {'session_handle_token': GLib.Variant('s', 'zohara')}, created)
loop.run()
