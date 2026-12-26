#!/usr/bin/env python3
# test only: wants-attention.py LOG FIFO  a plain window titled ASKS (app id zasks) that, told `ask` on the FIFO, asks
# through xdg-activation to be brought forward with a token that nobody's key press made. The desktop only notes it.
import struct, sys
from wire import Wire, u, string, text_of

w = Wire(sys.argv[1])
compositor = w.bind('wl_compositor', 4)
shm = w.bind('wl_shm', 1)
wm = w.bind('xdg_wm_base', 1, lambda op, p: op == 0 and w.send(wm, 3, p[:4]))
activation = w.bind('xdg_activation_v1', 1)
surface, xdg, top = w.new(), None, None
w.send(compositor, 0, u(surface))
buffer = w.picture(shm, 300, 200, 0xff405060)
shown = []
def configured(op, p):
    if op == 0:
        w.send(xdg, 4, p[:4])
        if not shown:
            shown.append(1)
            w.send(surface, 1, u(buffer, 0, 0))
        w.send(surface, 6)
        w.log('shown')
xdg = w.new(configured)
w.send(wm, 2, u(xdg, surface))
top = w.new()
w.send(xdg, 1, u(top))
w.send(top, 2, string('ASKS'))
w.send(top, 3, string('zasks'))
w.send(surface, 6)

def command(line):
    if line != 'ask':
        return
    def token(op, p):
        if op == 0:
            w.send(activation, 2, string(text_of(p)) + u(surface))
            w.log('asked')
    made = w.new(token)
    w.send(activation, 1, u(made))
    w.send(made, 3)

w.run(sys.argv[2], command)
