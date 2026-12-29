#!/usr/bin/env python3
"""test only: explicit.py LOG  a window that says by itself when its pictures are drawn (linux-drm-syncobj-v1), written
to the wire protocol. The pictures are plain buffers of the graphics card, and nothing draws: the points are signalled
by hand, so the order can be checked. Writes to LOG: `unfinished picture held`, `finished picture shown`, `picture in use
kept`, `old picture given back`, `window answered after an unfinished subsurface was destroyed`; or the opposite of each
in capitals."""
import array, fcntl, glob, os, struct, sys, time
from wire import Wire, u, string

W, H = 200, 150
XR24, LINEAR, ANY = 0x34325258, 0, 0x00ffffffffffffff

def ioctl(nr, fmt, *values):
    data = bytearray(struct.pack(fmt, *values))
    fcntl.ioctl(card, (3 << 30) | (len(data) << 16) | (ord('d') << 8) | nr, data)
    return struct.unpack(fmt, data)

card = os.open(sorted(glob.glob('/dev/dri/card*'))[0], os.O_RDWR | os.O_CLOEXEC)

def dumb():
    """A buffer of the card: its file and the bytes in a row."""
    _, _, _, _, handle, pitch, _ = ioctl(0xB2, '<6IQ', H, W, 32, 0, 0, 0, 0)
    return ioctl(0x2D, '<IIi', handle, os.O_CLOEXEC | os.O_RDWR, -1)[2], pitch

class Timeline:
    def __init__(self):
        self.handle = ioctl(0xBF, '<II', 0, 0)[0]
        fd = ioctl(0xC1, '<IIiI', self.handle, 0, -1, 0)[2]
        self.id = w.new()
        w.send(syncobj, 2, u(self.id), [fd])                      # import_timeline
        os.close(fd)

    def _call(self, nr, point):
        handles, points = array.array('I', [self.handle]), array.array('Q', [point])
        ioctl(nr, '<QQII', handles.buffer_info()[0], points.buffer_info()[0], 1, 0)
        return points[0]

    def signal(self, point):
        self._call(0xCD, point)

    def reached(self):
        return self._call(0xCB, 0)

w = Wire(sys.argv[1])
seen = {}
def event(name):
    seen[name] = None
    return w.new(lambda op, p: seen.__setitem__(name, (op, p)))

def wait(name, seconds, true=None):
    true = true or (lambda: seen[name] is not None)
    end = time.time() + seconds
    w.s.settimeout(0.05)
    while not true() and time.time() < end:
        try:
            w.read()
        except TimeoutError:
            pass
    return true()

compositor = w.bind('wl_compositor', 4)
wm = w.new()
w.handlers[wm] = lambda op, p: w.send(wm, 3, p[:4])               # pong
w.send(w.registry, 0, u(next(n for n, i in w.globals if i == 'xdg_wm_base')) + string('xdg_wm_base') + u(1, wm))
layouts = []
def layout(op, p):
    if op == 1:
        kind, hi, lo = struct.unpack('<III', p[:12])
        if kind == XR24:
            layouts.append((hi << 32) + lo)
dmabuf = w.bind('zwp_linux_dmabuf_v1', 3, layout)
syncobj = w.bind('wp_linux_drm_syncobj_manager_v1', 1)
w.roundtrip()
modifier = LINEAR if LINEAR in layouts else ANY

def picture():
    fd, pitch = dumb()
    params, buffer = w.new(), w.new()
    w.send(dmabuf, 1, u(params))
    w.send(params, 1, u(0, 0, pitch, modifier >> 32, modifier), [fd])
    w.send(params, 3, u(buffer, W, H, XR24, 0))                   # create_immed
    os.close(fd)
    return buffer

surface, sync = w.new(), w.new()
w.send(compositor, 0, u(surface))
w.send(syncobj, 1, u(sync, surface))                              # get_surface
shell = event('configure')
top = w.new()
w.send(wm, 2, u(shell, surface))
w.send(shell, 1, u(top))
w.send(top, 2, string('EXPLICIT'))
w.send(surface, 6)
if not wait('configure', 5):
    w.log('no configure')
    raise SystemExit(1)
w.send(shell, 4, seen['configure'][1][:4])                        # ack_configure

drawn, done = Timeline(), Timeline()
def commit(name, buffer, point, on=None, on_sync=None):
    on, on_sync = on or surface, on_sync or sync
    w.send(on, 1, u(buffer, 0, 0))
    w.send(on, 2, u(0, 0, W, H))
    w.send(on_sync, 1, u(drawn.id, 0, point))                     # set_acquire_point
    w.send(on_sync, 2, u(done.id, 0, point))                      # set_release_point
    if name:
        w.send(on, 3, u(event(name)))
    w.send(on, 6)

first, second = picture(), picture()
commit('first', first, 1)
w.log('unfinished picture held' if not wait('first', 0.7) else 'unfinished picture SHOWN')
drawn.signal(1)
w.log('finished picture shown' if wait('first', 3) else 'finished picture NOT SHOWN')
time.sleep(0.5)
w.log('picture in use kept' if done.reached() == 0 else 'picture in use GIVEN BACK')
drawn.signal(2)
commit('second', second, 2)
wait('second', 3)
w.log('old picture given back' if wait('', 3, lambda: done.reached() == 1) else f'old picture NOT GIVEN BACK ({done.reached()})')

# the subsurface's picture is never finished; its commit is part of the window's, and it is destroyed
subs = w.bind('wl_subcompositor', 1)
child, sub, child_sync = w.new(), w.new(), w.new()
w.send(compositor, 0, u(child))
w.send(subs, 1, u(sub, child, surface))
w.send(syncobj, 1, u(child_sync, child))
commit(None, picture(), 1000, child, child_sync)
w.send(surface, 3, u(event('orphaned')))
w.send(surface, 6)
held = not wait('orphaned', 0.5)
w.send(child, 0)                                                  # wl_surface.destroy
w.log('window answered after an unfinished subsurface was destroyed' if held and wait('orphaned', 4) else f'window FROZEN by a destroyed subsurface, or not held ({held})')
w.log('DONE')
