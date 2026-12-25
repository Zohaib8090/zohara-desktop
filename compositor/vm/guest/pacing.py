#!/usr/bin/env python3
"""test only: pacing.py LOG  a window that paces itself (wp-fifo and wp-commit-timing), written to the wire protocol.
Writes `timed first commit answered`, `fifo N of 30`, `timed frame answered` and `window answered after a held
subsurface was destroyed` to LOG: a compositor that holds such
commits and never lets them go leaves those lines out."""
import struct, sys, time
from wire import Wire, u, string

w = Wire(sys.argv[1])
seen = {}
def event(name):
    seen[name] = False
    return w.new(lambda op, p: seen.__setitem__(name, (op, p)))

def wait(name, seconds):
    end = time.time() + seconds
    w.s.settimeout(0.1)
    while not seen[name] and time.time() < end:
        try:
            w.read()
        except TimeoutError:
            pass
    return seen[name]

def later(timer, seconds):
    at = time.clock_gettime(time.CLOCK_MONOTONIC) + seconds
    whole = int(at)
    w.send(timer, 0, u(0, whole, int((at - whole) * 1e9)))       # set_timestamp

compositor = w.bind('wl_compositor', 4)
wm = w.new()
def ping(op, p):
    w.send(wm, 3, p[:4])
w.handlers[wm] = ping
w.send(w.registry, 0, u(next(n for n, i in w.globals if i == 'xdg_wm_base')) + string('xdg_wm_base') + u(1, wm))
shm = w.bind('wl_shm', 1)
fifos = w.bind('wp_fifo_manager_v1', 1)
timers = w.bind('wp_commit_timing_manager_v1', 1)

surface, fifo, timer = w.new(), w.new(), w.new()
w.send(compositor, 0, u(surface))
w.send(fifos, 1, u(fifo, surface))
w.send(timers, 1, u(timer, surface))
shell = event('configure')
top = w.new()
w.send(wm, 2, u(shell, surface))
w.send(shell, 1, u(top))
w.send(top, 2, string('PACING'))
# the very first commit is held until its time: nothing but the commit itself has been seen of this surface yet
later(timer, 0.3)
w.send(surface, 6)
got = wait('configure', 5)
if not got:
    w.log('timed first commit NOT answered')
    raise SystemExit(1)
w.log('timed first commit answered')
w.send(shell, 4, got[1][:4])                                     # ack_configure
buffer = w.picture(shm, 200, 150, 0xff804020)

def commit(name=None, wait_barrier=True):
    w.send(surface, 1, u(buffer, 0, 0))
    w.send(surface, 2, u(0, 0, 200, 150))
    if name:
        w.send(surface, 3, u(event(name)))
    if wait_barrier:
        w.send(fifo, 1)                                          # wait_barrier
    w.send(fifo, 0)                                              # set_barrier
    w.send(surface, 6)

commit('mapped', wait_barrier=False)
wait('mapped', 3)
done = 0
for n in range(30):
    commit(f'fifo{n}')
    if not wait(f'fifo{n}', 3):
        break
    done += 1
w.log(f'fifo {done} of 30')
started = time.time()
later(timer, 0.5)
commit('timed')
answered = wait('timed', 4)
w.log('timed frame answered' if answered and time.time() - started >= 0.4 else f'timed frame wrong after {time.time() - started:.2f} s')

# a subsurface's commit waits for its time inside the window's commit; the surface is destroyed before that time
subs = w.bind('wl_subcompositor', 1)
child, sub, child_timer = w.new(), w.new(), w.new()
w.send(compositor, 0, u(child))
w.send(subs, 1, u(sub, child, surface))
w.send(timers, 1, u(child_timer, child))
later(child_timer, 3600)
w.send(child, 1, u(buffer, 0, 0))
w.send(child, 6)
w.send(surface, 3, u(event('orphaned')))
w.send(surface, 6)
w.send(child, 0)                                                 # wl_surface.destroy
w.log('window answered after a held subsurface was destroyed' if wait('orphaned', 4) else 'window FROZEN by a destroyed subsurface')
