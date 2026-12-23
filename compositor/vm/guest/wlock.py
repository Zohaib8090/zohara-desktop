#!/usr/bin/env python3
"""Test only: a lock program, spoken by hand. wlock.py LOG
/tmp/zl/mode saying "never": it gives up without locking. It unlocks when /tmp/zl/unlock appears.
It also offers a text box, so that the test can tell that no input method reaches a lock program."""
import os, struct, sys, time
from wire import Wire, u, text_of

os.makedirs('/tmp/zl', exist_ok=True)
w = Wire(sys.argv[1])
try:
    never = open('/tmp/zl/mode').read().strip() == 'never'
except OSError:
    never = False
if never:
    w.log('not locking', time.time())
    sys.exit(0)
comp, shm, seat = w.bind('wl_compositor', 4), w.bind('wl_shm', 1), w.bind('wl_seat', 5)
locked = False

def lock_events(op, p):
    global locked
    if op == 0:
        locked = True
        w.log('locked', time.time())
    else:
        w.log('refused')
        sys.exit(0)

def keyboard(op, p):
    if op == 3:
        _, _, key, state = struct.unpack('<IIII', p)
        w.log(f'key {key} {state}')

def text(op, p):
    if op == 0:
        w.send(ti, 1)
        w.send(ti, 7)
    elif op == 3:
        w.log('text', text_of(p))

w.send(seat, 1, u(w.new(keyboard)))
manager = w.bind('zwp_text_input_manager_v3', 1)
ti = w.new(text)
w.send(manager, 1, u(ti, seat))
manager = w.bind('ext_session_lock_manager_v1', 1)
lock = w.new(lock_events)
w.send(manager, 1, u(lock))

def cover(output):
    surface, cover = w.new(), w.new()
    w.send(comp, 0, u(surface))
    def configure(op, p):
        serial, width, height = struct.unpack('<III', p)
        w.send(cover, 1, u(serial))
        w.send(surface, 1, u(w.picture(shm, width, height, 0xffd02090), 0, 0))
        w.send(surface, 6)
    w.handlers[cover] = configure
    w.send(lock, 1, u(cover, surface, output))

for output in w.bind_all('wl_output', 1):
    cover(output)

def tick():
    if locked and os.path.exists('/tmp/zl/unlock'):
        os.remove('/tmp/zl/unlock')
        w.send(lock, 2)
        w.roundtrip()
        w.log('unlocked')
        sys.exit(0)

w.run(tick=tick)
