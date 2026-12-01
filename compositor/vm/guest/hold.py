#!/usr/bin/env python3
"""Test only: a plain window (spoken to the protocol by hand) that confines or locks the pointer.
hold.py confine|lock   - writes the pointer events it gets to stdout."""
import array, mmap, os, socket, struct, sys

mode = sys.argv[1]
s = socket.socket(socket.AF_UNIX)
s.connect(os.path.join(os.environ['XDG_RUNTIME_DIR'], os.environ['WAYLAND_DISPLAY']))
def send(obj, op, payload=b'', fds=()):
    msg = struct.pack('<II', obj, ((8 + len(payload)) << 16) | op) + payload
    if fds:
        s.sendmsg([msg], [(socket.SOL_SOCKET, socket.SCM_RIGHTS, array.array('i', fds))])
    else:
        s.sendall(msg)
def u(*v): return b''.join(struct.pack('<I', x) for x in v)
def string(t):
    b = t.encode() + b'\0'
    return u(len(b)) + b + b'\0' * (-len(b) % 4)
def log(*a): print('hold', *a, flush=True)

REG, SYNC, COMP, SHM, BASE, SEAT, CONS = 2, 3, 4, 5, 6, 7, 8
SURF, XDG, TOP, PTR, POOL, BUF, HOLD = 9, 10, 11, 12, 13, 14, 15
send(1, 1, u(REG)); send(1, 0, u(SYNC))
globals_ = {}
def bind(iface, ver, new): send(REG, 0, u(globals_[iface]) + string(iface) + u(ver, new))
W, H = 300, 200
buf = b''
held = False
while True:
    d = s.recv(65536)
    if not d:
        log('disconnected'); break
    buf += d
    while len(buf) >= 8:
        obj, word = struct.unpack('<II', buf[:8]); n = word >> 16; op = word & 0xffff
        if len(buf) < n: break
        p, buf = buf[8:n], buf[n:]
        if obj == REG and op == 0:
            name, ln = struct.unpack('<II', p[:8]); globals_[p[8:8 + ln - 1].decode()] = name
        elif obj == SYNC and op == 0:
            bind('wl_compositor', 4, COMP); bind('wl_shm', 1, SHM); bind('xdg_wm_base', 1, BASE); bind('wl_seat', 5, SEAT)
            bind('zwp_pointer_constraints_v1', 1, CONS)
            send(COMP, 0, u(SURF)); send(BASE, 2, u(XDG, SURF)); send(XDG, 1, u(TOP)); send(TOP, 2, string('HOLD'))
            send(SURF, 6); send(SEAT, 0, u(PTR))
        elif obj == BASE and op == 0:
            send(BASE, 3, p[:4])
        elif obj == XDG and op == 0:
            send(XDG, 4, p[:4])
            fd = os.memfd_create('hold'); os.ftruncate(fd, W * H * 4)
            m = mmap.mmap(fd, W * H * 4); m.write(b'\x30\xa0\x30\xff' * (W * H))
            if 'drawn' not in globals_:
                globals_['drawn'] = 1
                send(SHM, 0, u(POOL) + struct.pack('<i', W * H * 4), [fd])
                send(POOL, 0, u(BUF) + struct.pack('<iiiiI', 0, W, H, W * 4, 1))
                send(SURF, 1, u(BUF, 0, 0)); send(SURF, 6); log('up')
        elif obj == PTR and op == 0:
            log('enter')
            if not held:
                held = True
                send(CONS, 1 if mode == 'lock' else 2, u(HOLD, SURF, PTR, 0, 2)); send(SURF, 6)
        elif obj == PTR and op == 1:
            log('leave')
        elif obj == PTR and op == 2:
            x, y = struct.unpack('<ii', p[4:12]); log('motion', x // 256, y // 256)
        elif obj == HOLD:
            log(('locked' if op == 0 else 'unlocked') if mode == 'lock' else ('confined' if op == 0 else 'unconfined'))
        elif obj == 1 and op == 0:
            log('error', p); sys.exit(1)
