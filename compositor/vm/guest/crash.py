#!/usr/bin/env python3
"""Test only: a broken program that shrinks its shared memory to nothing, which panics the pinned Smithay."""
import array, os, socket, struct, sys, time

s = socket.socket(socket.AF_UNIX); s.connect(os.path.join(os.environ['XDG_RUNTIME_DIR'], os.environ['WAYLAND_DISPLAY'])); s.settimeout(5)
def send(obj, op, payload=b'', fds=()):
    msg = struct.pack('<II', obj, ((8 + len(payload)) << 16) | op) + payload
    if fds: s.sendmsg([msg], [(socket.SOL_SOCKET, socket.SCM_RIGHTS, array.array('i', fds))])
    else: s.sendall(msg)
def u(*v): return b''.join(struct.pack('<i', x) for x in v)
def string(t):
    b = t.encode() + b'\0'; return struct.pack('<I', len(b)) + b + b'\0' * (-len(b) % 4)
send(1, 1, u(2)); send(1, 0, u(3))
names, done, buf = {}, False, b''
while not done:
    buf += s.recv(65536)
    while len(buf) >= 8:
        obj, w = struct.unpack('<II', buf[:8]); n = w >> 16
        if len(buf) < n: break
        p, buf, op = buf[8:n], buf[n:], w & 0xffff
        if obj == 2 and op == 0:
            name, ln = struct.unpack('<II', p[:8]); names[p[8:8 + ln - 1].decode()] = name
        if obj == 3: done = True
send(2, 0, struct.pack('<I', names['wl_shm']) + string('wl_shm') + u(1, 4))
fd = os.memfd_create('x'); os.ftruncate(fd, 4096)
send(4, 0, u(5) + u(4096), [fd])
send(5, 2, u(0))      # resize to nothing
time.sleep(2)
print('sent')
