#!/usr/bin/env python3
"""Test only: a window that asks for the shortcuts to be left alone (keyboard-shortcuts-inhibit), spoken by hand.
inhibit-client.py LOG [again]   writes `inhibit:ready`, `inhibit:off`, `key CODE` (each key pressed) to LOG.
With "again" it drops its inhibitor and asks anew each time it is switched off, as a program would that wants to keep
the shortcuts after Super+Escape."""
import os, struct, sys
from wire import Wire, u, string

w = Wire(sys.argv[1])
again = 'again' in sys.argv[2:]
W, H = 320, 220

compositor = w.bind('wl_compositor', 4)
shm = w.bind('wl_shm', 1)
base = w.new()
def pong(op, p):
    if op == 0:
        w.send(base, 3, p[:4])
w.handlers[base] = pong
w.send(w.registry, 0, u(next(n for n, i in w.globals if i == 'xdg_wm_base')) + string('xdg_wm_base') + u(1, base))
seat = w.bind('wl_seat', 5)
manager = w.bind('zwp_keyboard_shortcuts_inhibit_manager_v1', 1)

surface = w.new()
w.send(compositor, 0, u(surface))

def keys(op, p):
    if op == 3:
        key, down = struct.unpack('<II', p[8:16])
        if down:
            w.log('key', key)

keyboard = w.new(keys)
w.send(seat, 1, u(keyboard))

inhibitor = 0
def ask():
    global inhibitor
    inhibitor = w.new(told)
    w.send(manager, 1, u(inhibitor, surface, seat))

def told(op, p):
    if op == 0:
        w.log('inhibit:ready')
    else:
        w.log('inhibit:off')
        if again:
            w.send(inhibitor, 0)
            ask()

drawn = False
def configured(op, p):
    global drawn
    w.send(xdg, 4, p[:4])
    if drawn:
        return
    drawn = True
    fd = os.memfd_create('inhibit')
    os.ftruncate(fd, W * H * 4)
    os.pwrite(fd, b'\x80\x50\x30\xff' * (W * H), 0)
    pool, buffer = w.new(), w.new()
    w.send(shm, 0, u(pool) + struct.pack('<i', W * H * 4), [fd])
    w.send(pool, 0, u(buffer) + struct.pack('<iiiiI', 0, W, H, W * 4, 1))
    w.send(surface, 1, u(buffer, 0, 0))
    w.send(surface, 6)
    w.log('up')

xdg = w.new(configured)
w.send(base, 2, u(xdg, surface))
top = w.new()
w.send(xdg, 1, u(top))
w.send(top, 2, string('INHIBIT'))
w.send(surface, 6)
ask()
while True:
    w.read()
