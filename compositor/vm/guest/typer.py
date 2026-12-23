#!/usr/bin/env python3
"""Test only: a window with a text box, spoken by hand. typer.py LOG: logs what an input method types into it
(text-input-v3) and the keys it gets."""
import struct, sys
from wire import Wire, u, string, text_of

w = Wire(sys.argv[1])
comp, shm, seat = w.bind('wl_compositor', 4), w.bind('wl_shm', 1), w.bind('wl_seat', 5)
base = w.bind('xdg_wm_base', 1)
w.handlers[base] = lambda op, p: w.send(base, 3, p[:4])

def keyboard(op, p):
    if op == 3:
        _, _, key, state = struct.unpack('<IIII', p)
        w.log(f'key {key} {state}')

def text(op, p):
    if op == 0:
        w.log('ti enter')
        w.send(ti, 1)
        w.send(ti, 6, u(20, 40, 2, 16))
        w.send(ti, 7)
    elif op == 1:
        w.log('ti leave')
        w.send(ti, 2)
        w.send(ti, 7)
    elif op == 3:
        w.log('text', text_of(p))

w.send(seat, 1, u(w.new(keyboard)))
manager = w.bind('zwp_text_input_manager_v3', 1)
ti = w.new(text)
w.send(manager, 1, u(ti, seat))
surface, xdg, top = w.new(), w.new(), w.new()
drawn = False

def configure(op, p):
    global drawn
    w.send(xdg, 4, p[:4])
    if not drawn:
        drawn = True
        w.send(surface, 1, u(w.picture(shm, 300, 200, 0xff2060a0), 0, 0))
        w.send(surface, 6)
        w.log('up')

w.handlers[xdg] = configure
w.send(comp, 0, u(surface))
w.send(base, 2, u(xdg, surface))
w.send(xdg, 1, u(top))
w.send(top, 2, string('TYPER'))
w.send(surface, 6)
w.run()
