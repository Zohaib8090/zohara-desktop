# session: start.sh
# Dialog family (see SESSION.md, "Window feel"): a modal dialog goes to another desktop with its parent and comes back
# with it; a parent with a modal dialog open is dimmed (`dim_parent`) by a picture comparison; a window with
# `placement = "center"` opens in the middle; the rule keep_aspect keeps the proportions in a resize with the pointer;
# and a minimised parent takes its dialog down and brings it back with it. First, raise_delay with ONE and TWO: a rest on
# ONE raises it, so the pointer then meets ONE where TWO was. Last, no_border on the terminal `foot` (as in test 28).
# MOD and MOD2 are GTK windows whose modal dialog DLG opens by itself (win.py "modal"); their title bars are drawn by
# the program, so the dim is checked on MOD's body. NOT TESTED HERE: the dim of a frame the compositor draws (needs a
# framed program that opens a modal dialog), the ring's picture, and the taskbar's list with a minimised parent. Seen
# to pass in the VM on 2026-12-25.
import re, time

CONF = '~/.config/zohara/compositor.toml'
CONFIG = ('[windows]\n'
          'focus = "follows-mouse"\n'
          'focus_delay = 150\n'
          'raise_delay = 300\n'
          'placement = "center"\n\n'
          '[appearance]\n'
          'dim_parent = true\n\n'
          '[window_rules]\n'
          '"KEEP" = { keep_aspect = true, no_border = true }\n')
ACTIVE = '#26283A'         # our title bar, dark
def find(name):
    r = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-fill', 'black', '+opaque', ACTIVE, '-fill', 'white', '-opaque', ACTIVE, '-bordercolor', 'black', '-border', '1', '-format', '%@', 'info:'], capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)\+', r.stdout)
    return bool(m and int(m.group(1)) and int(m.group(2)) and int(m.group(1)) < 1282)
def foot_bar(name):
    sh(ENV + " setsid foot --title=BARE -- sh -c 'sleep 600' > foot.log 2>&1 < /dev/null &"); nap(4)
    vm.move(1275, 795); nap(0.9); shot(name)
    found = find(name)
    sh('pkill -x foot'); nap(1.5)
    return found
DIM_PROBE = (380, 480)     # inside MOD's body, away from the dialog that opens over the middle
CENTRE_PROBE = (640, 420)  # inside a centred window
OUTSIDE_PROBE = (330, 420) # left of a centred window
journal = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a 'window_rules\\|stretch\\|dialog' || true").splitlines()
mod_log = lambda n: sh(f'cat /tmp/wmtest/{n}.log 2>/dev/null')

def rgb(name, x, y):
    hex_ = pixel(name, x, y)
    return tuple(int(hex_[i:i + 2], 16) for i in (0, 2, 4)) if len(hex_) == 6 else (-1, -1, -1)

def light(name, x, y):
    return sum(rgb(name, x, y)) > 600

def alive(n):
    return sh(f'pgrep -f "win[.]py {n}"').strip() != ''

def drag_right(x1, y1, x2, y2, steps):
    right(True)
    move_steps(x1, y1, x2, y2, steps)
    right(False)

def right(down):
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': 'right', 'down': down}}]})
    nap(0.2)

def move_steps(x1, y1, x2, y2, n):
    for i in range(1, n + 1):
        vm.move(x1 + (x2 - x1) * i // n, y1 + (y2 - y1) * i // n)
        time.sleep(0.05)

def hold(code, down):
    vm.qmp('input-send-event', {'events': [{'type': 'key', 'data': {'down': down, 'key': {'type': 'qcode', 'data': code}}}]})
    nap(0.2)

def size(n):
    s = state(n)
    return s.get('w'), s.get('h')

try:
    sh('pkill -f "win[.]py MOD"; pkill -f "win[.]py MOD2"; pkill -f "win[.]py CEN"; pkill -f "win[.]py KEEP"'); nap(1)
    sh('mkdir -p ~/.config/zohara && cat > ' + CONF, CONFIG.encode()); nap(3)

    # 0. raise_delay: a rest on ONE's left strip (TWO covers the rest of it) raises ONE
    check("TWO is in front before", state('two').get('active') is True, state('two'))
    vm.move(900, 700); nap(0.6)
    vm.move(95, 300); nap(2)
    check("a rest on ONE gives it the keyboard", state('one').get('active') is True, state('one'))
    vm.move(400, 300); nap(2)
    check("and raises it: over where TWO was, ONE keeps the keyboard", state('one').get('active') is True and state('two').get('active') is False, (state('one'), state('two')))
    sh('pkill -f "win[.]py ONE"; pkill -f "win[.]py TWO"'); nap(1.5)

    # 1. the dim: a modal dialog opens over MOD by itself; the body under it is darker than with the dialog closed
    sh(ENV + ' setsid python3 -u win.py MOD alone modal > /tmp/wmtest/mod.log 2>&1 < /dev/null &')
    nap(5)
    check("the modal dialog opened over MOD", 'dialog open' in mod_log('mod'), mod_log('mod')[-200:])
    shot('109-dim-on')
    dimmed = rgb('109-dim-on', *DIM_PROBE)
    # the dialog takes the keys: Alt+F4 closes it, not MOD
    key('alt', 'f4'); nap(2)
    shot('109-dim-off')
    plain = rgb('109-dim-off', *DIM_PROBE)
    check("the parent is darkened while its modal dialog is open", plain != (-1, -1, -1) and dimmed != (-1, -1, -1) and sum(dimmed) < sum(plain) * 0.75, (dimmed, plain))
    check("and about 60 per cent of its colour (black at 40 per cent)", all(abs(d - round(p * 0.6)) <= 6 for d, p in zip(dimmed, plain)), (dimmed, plain))
    check("MOD itself is still there after the dialog is closed", alive('MOD'), sh('pgrep -fa "win[.]py MOD"'))
    sh('pkill -f "win[.]py MOD"'); nap(1.5)

    # 2. a dialog goes with its parent to desktop 2, and comes back with it when desktop 2 is shown
    sh(ENV + ' setsid python3 -u win.py MOD2 alone modal > /tmp/wmtest/mod2.log 2>&1 < /dev/null &')
    nap(5)
    check("MOD2 and its dialog are open", 'dialog open' in mod_log('mod2'), mod_log('mod2')[-200:])
    shot('109-desk1')
    key('meta_l', 'shift', '2'); nap(2)
    shot('109-desk2-away')
    check("sent to desktop 2, MOD2 and its dialog are no longer on desktop 1", not light('109-desk2-away', *CENTRE_PROBE) and pixel('109-desk2-away', *DIM_PROBE) != pixel('109-desk1', *DIM_PROBE),
          (pixel('109-desk2-away', *CENTRE_PROBE), pixel('109-desk2-away', *DIM_PROBE), pixel('109-desk1', *DIM_PROBE)))
    key('meta_l', '2'); nap(2)
    shot('109-desk2')
    check("the parent is on desktop 2, dimmed as before", pixel('109-desk2', *DIM_PROBE) == pixel('109-desk1', *DIM_PROBE), (pixel('109-desk2', *DIM_PROBE), pixel('109-desk1', *DIM_PROBE)))
    typ('dq'); nap(0.5)
    check("the dialog came to desktop 2 with its parent and takes the keys", 'dialog text dq' in mod_log('mod2'), mod_log('mod2')[-300:])

    # 3. minimise takes the dialog down with the parent; a click on empty ground brings both back
    key('meta_l', 'm'); nap(2)
    shot('109-minimised')
    check("minimising MOD2 takes its dialog down too", not light('109-minimised', *CENTRE_PROBE) and pixel('109-minimised', *DIM_PROBE) == pixel('109-desk2-away', *DIM_PROBE),
          (pixel('109-minimised', *CENTRE_PROBE), pixel('109-minimised', *DIM_PROBE)))
    vm.click(900, 700); nap(2)
    shot('109-restored')
    typ('rz'); nap(0.5)
    check("a click on empty ground brings MOD2 and its dialog back", 'dialog text dqrz' in mod_log('mod2') and light('109-restored', *CENTRE_PROBE), mod_log('mod2')[-300:])
    sh('pkill -f "win[.]py MOD2"'); nap(1.5)

    # 4. placement = "center": a new window opens in the middle of the screen
    sh(ENV + ' setsid python3 -u win.py CEN alone > /tmp/wmtest/cen.log 2>&1 < /dev/null &')
    nap(4)
    shot('109-centre')
    check("a new window opens in the middle", light('109-centre', *CENTRE_PROBE) and not light('109-centre', *OUTSIDE_PROBE), (pixel('109-centre', 640, 420), pixel('109-centre', 330, 420)))
    sh('pkill -f "win[.]py CEN"'); nap(1)

    # 5. keep_aspect: a resize with the pointer (Super and the right button) keeps the window's proportions
    sh(ENV + ' setsid python3 -u win.py KEEP alone > /tmp/wmtest/keep.log 2>&1 < /dev/null &')
    nap(4)
    w0, h0 = size('keep')
    hold('meta_l', True)
    vm.move(640, 400); nap(0.6)
    drag_right(640, 400, 700, 420, 6)
    hold('meta_l', False); nap(1)
    w, h = size('keep')
    check("keep_aspect: the proportions are kept in a resize that is not in them", w0 and h0 and w != w0 and abs(w / h - w0 / h0) < 0.03, (w0, h0, w, h))
    check("the keep_aspect and no_border rule is not called wrong", not any('"KEEP" left out' in l for l in journal()), journal()[-3:])
    sh('pkill -f "win[.]py KEEP"'); nap(1)

    # 6. no_border: the terminal leaves its frame to us, and a rule takes ours away
    check("without a rule the terminal has our title bar", foot_bar('109-foot-framed'))
    sh('cat > ' + CONF, b'[window_rules]\n"foot" = { no_border = true }\n'); nap(3)
    check("no_border: with the rule it has none of ours", not foot_bar('109-foot-bare'))
finally:
    hold('meta_l', False)
    right(False)
    sh('pkill -f "win[.]py MOD"; pkill -f "win[.]py MOD2"; pkill -f "win[.]py CEN"; pkill -f "win[.]py KEEP"; pkill -x foot; rm -f ~/.config/zohara/compositor.toml'); nap(1)
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("the session still runs, with no panic", errs.strip() == '' and sh('pgrep -nx zohara-session').strip() != '', errs)
