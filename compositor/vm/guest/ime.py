#!/usr/bin/env python3
"""Test only: an input method and on-screen keyboard. ime.py LOG FIFO
Lines written to FIFO: "commit TEXT", "vkey CODE" (a key from a virtual keyboard), "grab" (take the keyboard)."""
import os, struct, sys
from wire import Wire, u, string, text_of

w = Wire(sys.argv[1])
has_im, has_vk = w.offered('zwp_input_method_manager_v2'), w.offered('zwp_virtual_keyboard_manager_v1')
w.log(f'offered input_method={has_im} virtual_keyboard={has_vk} text_input={w.offered("zwp_text_input_manager_v3")}')
if not (has_im and has_vk):
    sys.exit(0)
comp, shm, seat = w.bind('wl_compositor', 4), w.bind('wl_shm', 1), w.bind('wl_seat', 5)
dones, pending = 0, None

def method(op, p):
    global dones, pending
    if op in (0, 1):
        pending = 'active' if op == 0 else 'inactive'
    elif op == 5:
        dones += 1
        if pending:
            w.log(pending)
            pending = None
    elif op == 6:
        w.log('unavailable')

def grabbed(op, p):
    if op == 1:
        _, _, key, state = struct.unpack('<IIII', p)
        w.log(f'grabbed key {key} {state}')

im_manager = w.bind('zwp_input_method_manager_v2', 1)
im = w.new(method)
w.send(im_manager, 0, u(seat, im))
# the list of words an input method would show: a green square under the text cursor
surface, popup = w.new(), w.new(lambda op, p: w.log('popup rect', *struct.unpack('<iiii', p)))
w.send(comp, 0, u(surface))
w.send(im, 4, u(popup, surface))
w.send(surface, 1, u(w.picture(shm, 60, 30, 0xff30c040), 0, 0))
w.send(surface, 6)
vk_manager = w.bind('zwp_virtual_keyboard_manager_v1', 1)
vk = w.new()
w.send(vk_manager, 0, u(seat, vk))
# "no keymap": the compositor's own is used
nothing = os.memfd_create('none')
os.ftruncate(nothing, 1)
w.send(vk, 0, u(0, 1), [nothing])
w.log('ready')

def command(line):
    what, _, arg = line.partition(' ')
    if what == 'commit':
        w.send(im, 0, string(arg))
        w.send(im, 3, u(dones))
    elif what == 'vkey':
        w.send(vk, 1, u(0, int(arg), 1))
        w.send(vk, 1, u(1, int(arg), 0))
    elif what == 'grab':
        w.send(im, 5, u(w.new(grabbed)))
    w.log('did', line)

w.run(sys.argv[2], command)
