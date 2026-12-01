#!/usr/bin/env python3
# test only: a broken client that makes a popup its own parent, speaking the Wayland protocol by hand
import os, socket, struct, sys, time
s = socket.socket(socket.AF_UNIX); s.connect(os.path.join(os.environ['XDG_RUNTIME_DIR'], os.environ['WAYLAND_DISPLAY'])); s.settimeout(3)
def send(obj, op, payload=b''): s.sendall(struct.pack('<II', obj, ((8 + len(payload)) << 16) | op) + payload)
def u(*v): return b''.join(struct.pack('<i', x) for x in v)
def string(t):
    b = t.encode() + b'\0'; return struct.pack('<I', len(b)) + b + b'\0' * (-len(b) % 4)
buf = b''
def events():
    global buf
    try:
        d = s.recv(65536)
    except socket.timeout:
        return []
    if not d: raise EOFError
    buf += d; out = []
    while len(buf) >= 8:
        obj, w = struct.unpack('<II', buf[:8]); n = w >> 16
        if len(buf) < n: break
        out.append((obj, w & 0xffff, buf[8:n])); buf = buf[n:]
    return out
send(1, 1, u(2)); send(1, 0, u(3))   # get_registry -> 2, sync -> 3
names = {}; done = False
while not done:
    for obj, op, p in events():
        if obj == 2 and op == 0:
            name, ln = struct.unpack('<II', p[:8]); iface = p[8:8 + ln - 1].decode(); names[iface] = name
        if obj == 3: done = True
def bind(iface, ver, new): send(2, 0, struct.pack('<I', names[iface]) + string(iface) + u(ver, new))
bind('wl_compositor', 4, 4); bind('xdg_wm_base', 1, 5)
send(4, 0, u(6))            # create_surface 6
send(5, 2, u(7, 6))         # get_xdg_surface 7 for 6
send(5, 1, u(8))            # create_positioner 8
send(8, 1, u(10, 10)); send(8, 2, u(0, 0, 10, 10))
send(7, 2, u(9, 7, 8))      # get_popup 9, parent = itself
send(6, 6)                  # commit
try:
    for _ in range(4):
        for obj, op, p in events():
            if obj == 1 and op == 0:
                o, code, ln = struct.unpack('<III', p[:12]); print('error object', o, 'code', code, p[12:12 + ln - 1].decode()); sys.exit(0)
    print('no error received'); sys.exit(1)
except (EOFError, ConnectionResetError):
    print('disconnected'); sys.exit(0)
