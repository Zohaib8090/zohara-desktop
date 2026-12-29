#!/usr/bin/env python3
"""test only: presented.py LOG  a window that asks when its pictures were shown (wp-presentation-time), written to the
wire protocol. Writes to LOG: `clock N`; `presented N of 30`; `times rise True`; `times are now True`; `refresh NS`;
`flags N` for each kind of answer seen; `unchanged picture answered`; `replaced: N discarded, N presented, N without an
answer` for pictures replaced at once by the next one."""
import struct, sys, time
from wire import Wire, u, string

w = Wire(sys.argv[1])
seen = {}
def event(name):
    seen[name] = None
    return w.new(lambda op, p: seen.__setitem__(name, (op, p)))

def wait(names, seconds):
    end = time.time() + seconds
    w.s.settimeout(0.1)
    while any(seen[n] is None for n in names) and time.time() < end:
        try:
            w.read()
        except TimeoutError:
            pass
    return all(seen[n] is not None for n in names)

compositor = w.bind('wl_compositor', 4)
wm = w.new()
w.handlers[wm] = lambda op, p: w.send(wm, 3, p[:4])               # pong
w.send(w.registry, 0, u(next(n for n, i in w.globals if i == 'xdg_wm_base')) + string('xdg_wm_base') + u(1, wm))
shm = w.bind('wl_shm', 1)
clock = []
presentation = w.bind('wp_presentation', 2, lambda op, p: clock.append(struct.unpack('<I', p[:4])[0]))
w.roundtrip()
w.log('clock', clock[0] if clock else 'NOT TOLD')

surface = w.new()
w.send(compositor, 0, u(surface))
shell = event('configure')
top = w.new()
w.send(wm, 2, u(shell, surface))
w.send(shell, 1, u(top))
w.send(top, 2, string('PRESENTED'))
w.send(surface, 6)
if not wait(['configure'], 5):
    w.log('no configure')
    raise SystemExit(1)
w.send(shell, 4, seen['configure'][1][:4])                        # ack_configure
pictures = [w.picture(shm, 200, 150, 0xff204080), w.picture(shm, 200, 150, 0xff802040)]

def commit(name, n, change=True):
    if change:
        w.send(surface, 1, u(pictures[n % 2], 0, 0))
        w.send(surface, 2, u(0, 0, 200, 150))
    w.send(presentation, 1, u(surface, kept(name)))               # feedback
    w.send(surface, 6)

def kept(name):
    """A feedback object: its last event (presented or discarded) is kept, not the screen it names first."""
    seen[name] = None
    return w.new(lambda op, p: seen.__setitem__(name, (op, p)) if op else None)

def shown(name):
    """(time, refresh, count, flags) of a picture that was presented."""
    if not seen[name] or seen[name][0] != 1:
        return None
    hi, lo, ns, refresh, count_hi, count_lo, flags = struct.unpack('<7I', seen[name][1][:28])
    return ((hi << 32) + lo) * 10**9 + ns, refresh, (count_hi << 32) + count_lo, flags

commit('first', 0)
wait(['first'], 5)
time.sleep(0.5)                                                   # the opening animation is over
answers, near = [], True
for n in range(30):
    asked = time.clock_gettime_ns(time.CLOCK_MONOTONIC)
    commit(f'p{n}', n)
    if not wait([f'p{n}'], 3) or not shown(f'p{n}'):
        break
    answers.append(shown(f'p{n}'))
    # shown after it was asked for (a few ms of leave for a card whose time is the start of the picture), before now
    near &= asked - 5 * 10**6 <= answers[-1][0] <= time.clock_gettime_ns(time.CLOCK_MONOTONIC) + 5 * 10**6
w.log(f'presented {len(answers)} of 30')
w.log('times rise', len(answers) > 1 and all(a[0] < b[0] for a, b in zip(answers, answers[1:])))
w.log('times are now', bool(answers) and near)
for refresh in sorted({a[1] for a in answers}):
    w.log('refresh', refresh)
for flags in sorted({a[3] for a in answers}):
    w.log('flags', flags)

commit('still', 0, change=False)
w.log('unchanged picture answered' if wait(['still'], 3) and shown('still') else 'unchanged picture NOT answered')

names = [f'r{n}' for n in range(40)]
for n, name in enumerate(names):
    commit(name, n)
wait(names, 4)
kinds = [seen[n][0] if seen[n] else 0 for n in names]
w.log(f'replaced: {kinds.count(2)} discarded, {kinds.count(1)} presented, {kinds.count(0)} without an answer')
w.log('last one', {1: 'presented', 2: 'discarded', 0: 'not answered'}[kinds[-1]])
w.log('DONE')
