#!/usr/bin/env python3
"""Test only: a window that, while maximised, asks to leave full screen and to stop being maximised in one go, as GTK does
when such a window is dragged. Written straight to the protocol, so that both arrive together. Prints whether any answer
after that still called the window maximised."""
import array, os, socket, struct, time

s = socket.socket(socket.AF_UNIX); s.connect(os.path.join(os.environ['XDG_RUNTIME_DIR'], os.environ['WAYLAND_DISPLAY']))
def send(obj, op, payload=b'', fds=()):
    msg = struct.pack('<II', obj, ((8 + len(payload)) << 16) | op) + payload
    if fds: s.sendmsg([msg], [(socket.SOL_SOCKET, socket.SCM_RIGHTS, array.array('i', fds))])
    else: s.sendall(msg)
def u(*v): return b''.join(struct.pack('<i', x) for x in v)
def string(t):
    b = t.encode() + b'\0'; return struct.pack('<I', len(b)) + b + b'\0' * (-len(b) % 4)

buf, names, seen = b'', {}, []
WM = 5
def wait(want, seconds=3):
    """Reads events until `want(object, opcode, payload)` is true; false when time runs out."""
    global buf
    end = time.time() + seconds
    while True:
        while len(buf) >= 8:
            obj, w = struct.unpack('<II', buf[:8]); n = w >> 16
            if len(buf) < n: break
            p, buf, op = buf[8:n], buf[n:], w & 0xffff
            if obj == 2 and op == 0:
                name, ln = struct.unpack('<II', p[:8]); names[p[8:8 + ln - 1].decode()] = name
            if obj == WM and op == 0: send(WM, 3, p[:4])          # ping, pong
            if want(obj, op, p): return True
        s.settimeout(max(end - time.time(), 0.01))
        try:
            got = s.recv(65536)
        except socket.timeout:
            return False
        if not got: raise SystemExit('the compositor closed the connection')
        buf += got
        if time.time() > end + 0.5: return False

send(1, 1, u(2)); send(1, 0, u(3)); wait(lambda o, op, p: o == 3)
def bind(interface, version, new):
    send(2, 0, struct.pack('<I', names[interface]) + string(interface) + u(version, new))
bind('wl_compositor', 4, 4); bind('xdg_wm_base', 1, WM); bind('wl_shm', 1, 6)
send(4, 0, u(7))                      # surface
send(WM, 2, u(8, 7)); send(8, 1, u(9)); send(9, 2, string('STILL')); send(7, 6)
serial = []
wait(lambda o, op, p: o == 8 and op == 0 and (serial.append(p[:4]) or True))
send(8, 4, serial[0])
told = []          # (maximised, width) for every size the window is told
def note(o, op, p):
    if o == 8 and op == 0: send(8, 4, p[:4])
    if o == 9 and op == 0:
        w, h, n = struct.unpack('<iiI', p[:12])
        states = struct.unpack('<%dI' % (n // 4), p[12:12 + n])
        told.append((1 in states, w))
    return False
send(9, 9); wait(note, 1.5)                     # maximise
print('maximised', bool(told) and told[-1][0], flush=True)
told.clear()
send_both = struct.pack('<II', 9, (8 << 16) | 12) + struct.pack('<II', 9, (8 << 16) | 10)
s.sendall(send_both); wait(note, 1.5)           # leave full screen + unmaximise
print('answers', len(told), flush=True)
print('STALE', sum(m for m, _ in told), flush=True)
time.sleep(60)
