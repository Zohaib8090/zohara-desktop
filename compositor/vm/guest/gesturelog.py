#!/usr/bin/env python3
"""Test only: a maximised window that writes every touch event and every pointer gesture it is sent."""
import array, mmap, os, socket, struct
s = socket.socket(socket.AF_UNIX); s.connect(os.path.join(os.environ['XDG_RUNTIME_DIR'], os.environ['WAYLAND_DISPLAY']))
def send(obj, op, payload=b'', fds=()):
    msg = struct.pack('<II', obj, ((8 + len(payload)) << 16) | op) + payload
    if fds: s.sendmsg([msg], [(socket.SOL_SOCKET, socket.SCM_RIGHTS, array.array('i', fds))])
    else: s.sendall(msg)
def u(*v): return b''.join(struct.pack('<I', x) for x in v)
def string(t):
    b = t.encode() + b'\0'; return u(len(b)) + b + b'\0' * (-len(b) % 4)
# numbered in the order they are made: the server takes no gap
REG, SYNC, COMP, SHM, BASE, SEAT, GESTURES, POINTER, TOUCH, SWIPE, PINCH, HOLD, SURF, XDG, TOP = range(2, 17)
next_id, size, buf, names = [16], [600, 400], b'', {}
send(1, 1, u(REG)); send(1, 0, u(SYNC))
def bind(iface, ver, new): send(REG, 0, u(names[iface]) + string(iface) + u(ver, new))
def new_id():
    next_id[0] += 1; return next_id[0]
def draw(w, h):
    pool, buffer = new_id(), new_id()
    fd = os.memfd_create('g'); os.ftruncate(fd, w * h * 4)
    mmap.mmap(fd, w * h * 4).write(b'\x40\x90\x40\xff' * (w * h))
    send(SHM, 0, u(pool) + struct.pack('<i', w * h * 4), [fd])
    send(pool, 0, u(buffer) + struct.pack('<iiiiI', 0, w, h, w * 4, 1))
    send(SURF, 1, u(buffer, 0, 0)); send(SURF, 6)
def say(*words): print(*words, flush=True)
while True:
    d = s.recv(65536)
    if not d: break
    buf += d
    while len(buf) >= 8:
        obj, word = struct.unpack('<II', buf[:8]); n = word >> 16; op = word & 0xffff
        if len(buf) < n: break
        p, buf = buf[8:n], buf[n:]
        if obj == REG and op == 0:
            name, ln = struct.unpack('<II', p[:8]); names[p[8:8 + ln - 1].decode()] = name
        elif obj == SYNC and op == 0:
            bind('wl_compositor', 4, COMP); bind('wl_shm', 1, SHM); bind('xdg_wm_base', 1, BASE); bind('wl_seat', 5, SEAT)
            bind('zwp_pointer_gestures_v1', 3, GESTURES)
            send(SEAT, 0, u(POINTER)); send(SEAT, 2, u(TOUCH))
            send(GESTURES, 0, u(SWIPE, POINTER)); send(GESTURES, 1, u(PINCH, POINTER)); send(GESTURES, 3, u(HOLD, POINTER))
            send(COMP, 0, u(SURF)); send(BASE, 2, u(XDG, SURF)); send(XDG, 1, u(TOP)); send(TOP, 9); send(SURF, 6)
        elif obj == BASE and op == 0:
            send(BASE, 3, p[:4])
        elif obj == TOP and op == 0:
            w, h = struct.unpack('<ii', p[:8])
            if w and h: size[:] = [w, h]
        elif obj == XDG and op == 0:
            send(XDG, 4, p[:4]); draw(*size); say('drawn', *size)
        elif obj == TOUCH and op in (0, 1, 4):
            say('touch', {0: 'down', 1: 'up', 4: 'cancel'}[op])
        elif obj in (SWIPE, PINCH, HOLD):
            kind = {SWIPE: 'swipe', PINCH: 'pinch', HOLD: 'hold'}[obj]
            last = 1 if obj == HOLD else 2
            if op == 0: say(kind, 'begin', struct.unpack('<I', p[-4:])[0])
            elif op == last: say(kind, 'end')
