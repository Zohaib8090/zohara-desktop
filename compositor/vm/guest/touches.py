#!/usr/bin/env python3
"""Test only: a full-screen window that writes every touch event it is sent."""
import array, mmap, os, socket, struct
s = socket.socket(socket.AF_UNIX); s.connect(os.path.join(os.environ['XDG_RUNTIME_DIR'], os.environ['WAYLAND_DISPLAY']))
def send(obj, op, payload=b'', fds=()):
    msg = struct.pack('<II', obj, ((8 + len(payload)) << 16) | op) + payload
    if fds: s.sendmsg([msg], [(socket.SOL_SOCKET, socket.SCM_RIGHTS, array.array('i', fds))])
    else: s.sendall(msg)
def u(*v): return b''.join(struct.pack('<I', x) for x in v)
def string(t):
    b = t.encode() + b'\0'; return u(len(b)) + b + b'\0' * (-len(b) % 4)
REG, SYNC, COMP, SHM, BASE, SEAT, SURF, XDG, TOP, TOUCH, POOL, BUF = range(2, 14)
send(1, 1, u(REG)); send(1, 0, u(SYNC))
names, buf, drawn, W, H = {}, b'', False, 600, 400
def bind(iface, ver, new): send(REG, 0, u(names[iface]) + string(iface) + u(ver, new))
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
            send(COMP, 0, u(SURF)); send(BASE, 2, u(XDG, SURF)); send(XDG, 1, u(TOP)); send(SEAT, 2, u(TOUCH)); send(SURF, 6)
        elif obj == BASE and op == 0:
            send(BASE, 3, p[:4])
        elif obj == XDG and op == 0:
            send(XDG, 4, p[:4])
            if not drawn:
                drawn = True
                fd = os.memfd_create('t'); os.ftruncate(fd, W * H * 4)
                mmap.mmap(fd, W * H * 4).write(b'\x20\x80\xe0\xff' * (W * H))
                send(SHM, 0, u(POOL) + struct.pack('<i', W * H * 4), [fd])
                send(POOL, 0, u(BUF) + struct.pack('<iiiiI', 0, W, H, W * 4, 1))
                send(SURF, 1, u(BUF, 0, 0)); send(SURF, 6)
        elif obj == TOUCH and op in (0, 1, 2, 4):
            print('touch', {0: 'down', 1: 'up', 2: 'motion', 4: 'cancel'}[op], flush=True)
