#!/usr/bin/env python3
"""Test only: a taskbar without a screen, speaking wlr-foreign-toplevel-management and ext-foreign-toplevel-list by hand.
Writes what it is told to stdout; takes `activate|min|unmin|max|unmax|full|unfull|close TITLE` and `stop` from a FIFO."""
import os, select, socket, struct, sys

s = socket.socket(socket.AF_UNIX)
s.connect(os.path.join(os.environ['XDG_RUNTIME_DIR'], os.environ['WAYLAND_DISPLAY']))
def send(obj, op, payload=b''): s.sendall(struct.pack('<II', obj, ((8 + len(payload)) << 16) | op) + payload)
def u(*v): return b''.join(struct.pack('<I', x) for x in v)
def string(t):
    b = t.encode() + b'\0'
    return u(len(b)) + b + b'\0' * (-len(b) % 4)
def text(p): n = struct.unpack('<I', p[:4])[0]; return p[4:4 + n - 1].decode(errors='replace')
def log(*a): print(*a, flush=True)

send(1, 1, u(2)); send(1, 0, u(3))   # registry 2, sync 3
globals_ = {}
buf = b''
wlr, ext = {}, {}
MANAGER, EXT, SEAT = 4, 5, 6
def bind(iface, version, new): send(2, 0, u(globals_[iface]) + string(iface) + u(version, new))
def handle(obj, op, p):
    if obj == 2 and op == 0:
        name = struct.unpack('<I', p[:4])[0]
        globals_[text(p[4:])] = name
    elif obj == 3:
        bind('zwlr_foreign_toplevel_manager_v1', 3, MANAGER); bind('ext_foreign_toplevel_list_v1', 1, EXT); bind('wl_seat', 5, SEAT)
        log('tb bound')
    elif obj == 1 and op == 0:
        log('tb error', p); sys.exit(1)
    elif obj == MANAGER and op == 0:
        wlr[struct.unpack('<I', p[:4])[0]] = {'title': '', 'states': []}
    elif obj == MANAGER and op == 1:
        log('tb finished')
    elif obj in wlr:
        w = wlr[obj]
        if op == 0: w['title'] = text(p)
        elif op == 1: w['app'] = text(p)
        elif op == 4:
            n = struct.unpack('<I', p[:4])[0]
            names = ['maximized', 'minimized', 'activated', 'fullscreen']
            w['states'] = sorted(names[struct.unpack('<I', p[4 + i:8 + i])[0]] for i in range(0, n, 4))
        elif op == 5: log('tb window', w['title'], 'app=' + w.get('app', ''), 'states=' + ','.join(w['states']))
        elif op == 6:
            log('tb closed', w['title']); send(obj, 7); del wlr[obj]
    elif obj == EXT and op == 0:
        ext[struct.unpack('<I', p[:4])[0]] = ''
    elif obj in ext:
        if op == 2: ext[obj] = text(p)
        elif op == 1: log('ext window', ext[obj])
        elif op == 0:
            log('ext closed', ext[obj]); send(obj, 0); del ext[obj]

OPS = {'max': 0, 'unmax': 1, 'min': 2, 'unmin': 3, 'close': 5, 'unfull': 9}
def command(line):
    verb, _, title = line.strip().partition(' ')
    if verb == 'stop':
        send(MANAGER, 0); return
    for obj, w in list(wlr.items()):
        if w['title'] == title:
            if verb == 'activate': send(obj, 4, u(SEAT))
            elif verb == 'full': send(obj, 8, u(0))
            else: send(obj, OPS[verb])
            log('tb sent', verb, title)

fifo = sys.argv[1]
if os.path.exists(fifo): os.unlink(fifo)
os.mkfifo(fifo)
cmd = os.open(fifo, os.O_RDWR | os.O_NONBLOCK)
while True:
    for ready in select.select([s, cmd], [], [])[0]:
        if ready is s:
            d = s.recv(65536)
            if not d: log('tb disconnected'); sys.exit(1)
            buf += d
            while len(buf) >= 8:
                obj, w = struct.unpack('<II', buf[:8]); n = w >> 16
                if len(buf) < n: break
                msg, buf = buf[8:n], buf[n:]
                handle(obj, w & 0xffff, msg)
        else:
            for line in os.read(cmd, 4096).decode().splitlines():
                command(line)
