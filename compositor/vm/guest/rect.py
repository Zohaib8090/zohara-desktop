#!/usr/bin/env python3
"""Test only: rect.py TITLE FIFO   A taskbar that only says where a window's button is, speaking the protocol by hand.
Takes `rect X Y W H` (set_rectangle; no size takes it away) and `activate` from FIFO. The surface it names is a plain
one, not a layer surface, so the rectangle is in screen points."""
import sys
from wire import Wire, u, text_of

title, fifo = sys.argv[1], sys.argv[2]
wire = Wire('rect.log')
found = []

def handle(obj):
    def event(op, p):
        if op == 0 and text_of(p) == title:
            found.append(obj)
            wire.log('rect found')
    return event

def manager(op, p):
    if op == 0:   # the compositor makes the handle and gives its number
        obj = int.from_bytes(p[:4], sys.byteorder)
        wire.handlers[obj] = handle(obj)

compositor = wire.bind('wl_compositor', 4)
seat = wire.bind('wl_seat', 5)
wire.bind('zwlr_foreign_toplevel_manager_v1', 3, manager)
surface = wire.new()
wire.send(compositor, 0, u(surface))
wire.roundtrip()
wire.roundtrip()

def command(line):
    words = line.split()
    for obj in found[-1:]:
        if words[0] == 'rect':
            wire.send(obj, 6, u(surface, *map(int, words[1:])))
        elif words[0] == 'activate':
            wire.send(obj, 4, u(seat))
        wire.log('rect sent', line)

wire.run(fifo, command)
