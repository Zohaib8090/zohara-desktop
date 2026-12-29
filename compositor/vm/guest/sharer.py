#!/usr/bin/env python3
"""sharer.py [TYPES [TOKEN]]   Asks the portal to share (1 a screen, 2 a window, 3 either), as a call does, and says on
standard output what came of it: `sources N`, `answer N` (0 yes, 1 no), `stream NODE`, `token T` (if the portal offers to
remember the choice), `frames N WxH` every second, `middle RRGGBB` (the colour in the middle of the last picture),
`closed`. TOKEN is one an earlier run was given. With SHARER_SAVE=DIR every second's last picture is kept as DIR/last.ppm.
Needs python-gobject, and for the frames gstreamer's Python parts and gst-plugin-pipewire."""
import os, sys
import gi
gi.require_version('Gst', '1.0')
from gi.repository import Gio, GLib, Gst

types = int(sys.argv[1]) if len(sys.argv) > 1 else 3
token = sys.argv[2] if len(sys.argv) > 2 else None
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
    options = {'types': GLib.Variant('u', types), 'cursor_mode': GLib.Variant('u', 2), 'persist_mode': GLib.Variant('u', 2)}
    if token:
        options['restore_token'] = GLib.Variant('s', token)
    request('SelectSources', [GLib.Variant('o', session)], options, selected)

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
    if values.get('restore_token'):
        say('token', values['restore_token'])
    got, fds = bus.call_with_unix_fd_list_sync(NAME, PATH, CAST, 'OpenPipeWireRemote',
        GLib.Variant('(oa{sv})', (session, {})), None, 0, -1, None, None)
    fd = os.dup(fds.get(got.unpack()[0]))
    global pipe
    pipe = Gst.parse_launch(f'pipewiresrc fd={fd} path={node} {os.environ.get('SHARER_SRC', '')} ! videoconvert ! video/x-raw,format=RGB ! fakesink name=end sync=false signal-handoffs=true')
    seen = {'n': 0, 'size': '?', 'middle': '?', 'data': None}
    def frame(_sink, buffer, pad):
        shape = pad.get_current_caps().get_structure(0)
        width, height = shape.get_value('width'), shape.get_value('height')
        seen['n'] += 1
        seen['size'] = f"{width}x{height}"
        ok, mapped = buffer.map(Gst.MapFlags.READ)
        if ok:
            data = bytes(mapped.data)
            buffer.unmap(mapped)
            row = len(data) // height
            at = height // 2 * row + width // 2 * 3
            seen['middle'] = data[at:at + 3].hex().upper()
            seen['data'] = (width, height, row, data)
    def tell():
        say('frames', seen['n'], seen['size'])
        say('middle', seen['middle'])
        where = os.environ.get('SHARER_SAVE')
        if where and seen['data']:
            width, height, row, data = seen['data']
            with open(f'{where}/last.part', 'wb') as out:
                out.write(f'P6 {width} {height} 255\n'.encode())
                for y in range(height):
                    out.write(data[y * row:y * row + width * 3])
            os.replace(f'{where}/last.part', f'{where}/last.ppm')
        return True
    pipe.get_by_name('end').connect('handoff', frame)
    watch = pipe.get_bus()
    watch.add_signal_watch()
    watch.connect('message::error', lambda _bus, m: say('pipeline', 'error', m.parse_error()[0].message, m.parse_error()[1]))
    watch.connect('message::warning', lambda _bus, m: say('pipeline', 'warning', m.parse_warning()[0].message))
    pipe.set_state(Gst.State.PLAYING)
    GLib.timeout_add(1000, tell)

Gst.init(None)
known = bus.call_sync(NAME, PATH, 'org.freedesktop.DBus.Properties', 'Get', GLib.Variant('(ss)', (CAST, 'AvailableSourceTypes')), None, 0, -1, None)
say('sources', known.unpack()[0])
request('CreateSession', [], {'session_handle_token': GLib.Variant('s', 'zohara')}, created)
loop.run()
