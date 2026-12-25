# session: start.sh
# Window feel (see SESSION.md, `[windows]` and `[appearance] dim_parent`): with `focus = "follows-mouse"` the keyboard goes
# to a window the pointer has rested on for 150 ms, not to one it only passes over, and stays where it was on empty ground;
# a modal dialog (MOD, opened by itself) takes the keys; a resize with Super and the right button shows its size in points
# at the window's middle while it lasts; Shift keeps the proportions; Ctrl grows the window about its middle; and
# Super+Shift+Escape picks a window to force close: Escape and a right click give the pick up, a click on the window ends it
# (its program is asked to stop, and the process goes). Windows ONE and TWO are used; TWO is ended at the end.
# The size label is found by its colour (#1C1E26) in a box at the middle of the window; the window's size is read from its
# own log. NOT TESTED HERE (unit tests and reading only): raise_delay, placement = "center", the rules keep_aspect and
# no_border, dimming the parent (dim_parent is set, but no picture is compared), minimising a dialog with its parent, the
# title bar flash, and keyboard resizes with Shift.
import time

CONF = '~/.config/zohara/compositor.toml'
CONFIG = '[windows]\nfocus = "follows-mouse"\n\n[appearance]\ndim_parent = true\n'
LABEL = '1C1E26'
journal = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a 'force close' || true").splitlines()
mod_log = lambda: sh('cat /tmp/wmtest/mod.log 2>/dev/null')

def hold(code, down):
    vm.qmp('input-send-event', {'events': [{'type': 'key', 'data': {'down': down, 'key': {'type': 'qcode', 'data': code}}}]})
    nap(0.2)

def right(down):
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': 'right', 'down': down}}]})
    nap(0.2)

def move_steps(x1, y1, x2, y2, n):
    for i in range(1, n + 1):
        vm.move(x1 + (x2 - x1) * i // n, y1 + (y2 - y1) * i // n)
        time.sleep(0.05)

def size(n):
    s = state(n)
    return s.get('w'), s.get('h')

def label_at(name, x, y):
    # any pixel of the label's colour in a box about the middle of a window
    return any(pixel(name, x + dx, y + dy) == LABEL for dx in range(-50, 51, 10) for dy in range(-20, 21, 5))

def alive(n):
    return sh(f'pgrep -f "win[.]py {n}"').strip() != ''

try:
    sh('pkill -f "win[.]py MOD"; pkill -f "win[.]py FC"'); nap(1)
    sh('mkdir -p ~/.config/zohara && cat > ' + CONF, CONFIG.encode()); nap(3)

    # follows the mouse: a rest of 150 ms or more takes the keyboard; a pass does not; empty ground keeps it
    check("the keyboard is with TWO to begin with", state('two').get('active') is True, state('two'))
    # ONE's title bar: the 12 points beside TWO are the edge TWO is resized by, and belong to TWO
    vm.move(1000, 300); nap(0.5); vm.move(300, 120); nap(0.8)
    check("resting on ONE takes the keyboard", state('one').get('active') is True, (state('one'), state('two')))
    vm.move(1000, 300); nap(0.8)
    check("empty ground keeps the keyboard where it was", state('one').get('active') is True, state('one'))
    vm.move(660, 300); nap(0.05); vm.move(1000, 300); nap(0.8)
    check("a pass over TWO takes nothing", state('two').get('active') is not True and state('one').get('active') is True, (state('two'), state('one')))
    vm.move(660, 300); nap(0.8)
    check("resting on TWO takes it", state('two').get('active') is True, state('two'))

    # a modal dialog opens by itself over MOD and takes the keys; MOD does not get them
    sh(ENV + ' setsid python3 -u win.py MOD alone modal > /tmp/wmtest/mod.log 2>&1 < /dev/null &')
    nap(5)
    check("a modal dialog opens over MOD", 'dialog open' in mod_log(), mod_log()[-200:])
    # a new window has the keyboard anyway: a click on its parent, left of the dialog, must leave the keys with the dialog
    vm.click(170, 300); nap(1)
    typ('zq'); nap(0.5)
    check("the keys go to the modal dialog", 'MOD dialog text zq' in mod_log(), mod_log()[-300:])
    check("and MOD itself gets none of them", 'MOD text zq' not in mod_log().splitlines(), mod_log()[-300:])
    # MOD and its dialog are closed: they would cover the points the next checks click
    sh('pkill -f "win[.]py MOD"'); nap(1.5)

    # a resize with Super and the right button from the nearest corner: the size shows in points while it lasts
    hold('meta_l', True)
    vm.move(500, 400); nap(0.8)
    start = size('two')
    right(True)
    move_steps(500, 400, 560, 430, 6)
    nap(0.5)
    shot('1070-label')
    check("the size shows at the middle while resizing", label_at('1070-label', 436, 343), (pixel('1070-label', 436, 343),))
    right(False); hold('meta_l', False); nap(1)
    s = size('two')
    check("the window grew by the drag, 60 by 30", s[0] is not None and abs(s[0] - start[0] - 60) <= 2 and abs(s[1] - start[1] - 30) <= 2, (start, s))
    shot('1071-after')
    check("no label once the resize is over", not label_at('1071-after', 436, 343), (pixel('1071-after', 436, 343),))

    # Shift keeps the proportions
    w0, h0 = size('two')
    hold('meta_l', True); hold('shift', True)
    vm.move(500, 400); nap(0.3)
    right(True)
    move_steps(500, 400, 600, 410, 8)
    right(False); hold('shift', False); hold('meta_l', False); nap(1)
    w, h = size('two')
    check("Shift keeps the window's proportions", w > w0 and abs(w / h - w0 / h0) < 0.02, (w, h, w0, h0))

    # Ctrl resizes about the middle: each side moves by as much as the edge does, so the width grows by twice the drag
    w0, h0 = size('two')
    hold('meta_l', True); hold('ctrl', True)
    vm.move(500, 400); nap(0.3)
    right(True)
    move_steps(500, 400, 540, 400, 6)
    right(False); hold('ctrl', False); hold('meta_l', False); nap(1)
    w, h = size('two')
    check("Ctrl resizes from the middle: the width grows by twice the drag", abs(w - (w0 + 80)) <= 2 and abs(h - h0) <= 2, (w, h, w0, h0))

    # force close: Escape gives the pick up, a right click too, and a click on the window ends it
    key('meta_l', 'shift', 'esc'); nap(1)
    check("the pick is on", any('a window to end is picked' in l for l in journal()), journal()[-3:])
    key('esc'); nap(1)
    vm.click(300, 300); nap(1.5)
    check("Escape gives the pick up: a click after it ends nothing", alive('TWO'), sh('pgrep -fa "win[.]py TWO"'))
    key('meta_l', 'shift', 'esc'); nap(1)
    vm.click(300, 300, button='right'); nap(1.5)
    check("a right click gives the pick up too", alive('TWO') and not any('asked to stop' in l for l in journal()), journal()[-3:])
    key('meta_l', 'shift', 'esc'); nap(1)
    mark = len(journal())
    vm.click(300, 300); nap(4)
    check("a click on a window asks its program to stop", any('asked to stop' in l for l in journal()[mark:]), journal()[mark:][-3:])
    check("and the program is gone", not alive('TWO'), sh('pgrep -fa "win[.]py TWO"'))
finally:
    hold('shift', False); hold('ctrl', False); hold('meta_l', False)
    right(False)
    sh('pkill -f "win[.]py MOD"; pkill -f "win[.]py ONE"; pkill -f "win[.]py TWO"; rm -f ~/.config/zohara/compositor.toml'); nap(1)
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("the session still runs, with no panic", errs.strip() == '' and sh('pgrep -nx zohara-session').strip() != '', errs)
