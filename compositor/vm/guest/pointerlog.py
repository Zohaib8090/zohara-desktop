#!/usr/bin/env python3
"""Test only: a maximised window that writes every pointer button and scroll (with its sign), the first motion after each button, and
   every touch it is sent. The first argument is its app_id."""
import array, mmap, os, socket, struct, sys
APP = sys.argv[1] if len(sys.argv) > 1 else 'zohara.pointerlog'
s = socket.socket(socket.AF_UNIX); s.connect(os.path.join(os.environ['XDG_RUNTIME_DIR'], os.environ['WAYLAND_DISPLAY']))
def send(obj, op, payload=b'', fds=()):
    msg = struct.pack('<II', obj, ((8 + len(payload)) << 16) | op) + payload
    if fds: s.sendmsg([msg], [(socket.SOL_SOCKET, socket.SCM_RIGHTS, array.array('i', fds))])
    else: s.sendall(msg)
def u(*v): return b''.join(struct.pack('<I', x) for x in v)
def string(t):
    b = t.encode() + b'\0'; return u(len(b)) + b + b'\0' * (-len(b) % 4)
# numbered in the order they are made: the server takes no gap
REG, SYNC, COMP, SHM, BASE, SEAT, POINTER, TOUCH, SURF, XDG, TOP = range(2, 13)
next_id, size, buf, names, moved = [12], [600, 400], b'', {}, False
send(1, 1, u(REG)); send(1, 0, u(SYNC))
def bind(iface, ver, new): send(REG, 0, u(names[iface]) + string(iface) + u(ver, new))
def new_id():
    next_id[0] += 1; return next_id[0]
def draw(w, h):
    pool, buffer = new_id(), new_id()
    fd = os.memfd_create('p'); os.ftruncate(fd, w * h * 4)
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
            send(SEAT, 0, u(POINTER)); send(SEAT, 2, u(TOUCH))
            send(COMP, 0, u(SURF)); send(BASE, 2, u(XDG, SURF)); send(XDG, 1, u(TOP))
            send(TOP, 3, string(APP)); send(TOP, 9); send(SURF, 6)
        elif obj == BASE and op == 0:
            send(BASE, 3, p[:4])
        elif obj == TOP and op == 0:
            w, h = struct.unpack('<ii', p[:8])
            if w and h: size[:] = [w, h]
        elif obj == XDG and op == 0:
            send(XDG, 4, p[:4]); draw(*size); say('drawn', *size)
        elif obj == POINTER and op == 2:
            if not moved: say('motion')
            moved = True
        elif obj == POINTER and op == 3:
            button, state = struct.unpack('<II', p[8:16]); moved = False
            say('button', button, 'down' if state else 'up')
        elif obj == POINTER and op == 4:
            axis, value = struct.unpack('<Ii', p[4:12])
            say('axis', axis, '-' if value < 0 else '+')
        elif obj == TOUCH and op in (0, 1, 4):
            say('touch', {0: 'down', 1: 'up', 4: 'cancel'}[op])
