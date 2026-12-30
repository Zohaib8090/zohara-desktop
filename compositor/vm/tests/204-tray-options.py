# session: start-zshell.sh
# The tray's own settings on the bar: an icon named in `hidden` is nowhere, and with `hover` the card opens when the
# pointer rests on the arrow, with no click. `spacing` is looked at in the screenshot `204-tray-options`.
from drive import HERE, ENV, SHOTS, vm
import os
BUS = ENV + ' export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; '
CMDS = '/tmp/wmtest/tray.cmd'
BAR_Y = 776
# the clock is at the right edge, the tray left of it
SCAN = range(1186, 900, -10)
events = lambda: sh('cat /tmp/wmtest/events.log').split()
said = lambda: sh('cat /tmp/wmtest/tray.log')
def last(prefix):
    found = [w for w in events() if w.startswith(prefix)]
    return found[-1][len(prefix):] if found else ''
# only the stand-in's icons: the system may have some of its own (the Agent, the privacy lights)
ids = lambda prefix: [w for w in last(prefix).split(',') if len(w) == 2 and w[0] == 'z']
def command(line):
    sh(f'echo "{line}" >> {CMDS}'); nap(2)
def pretend(args, log, pid):
    sh(BUS + f' setsid python3 -u tray-pretend.py {args} > /tmp/wmtest/{log} 2>&1 < /dev/null & echo $! > /tmp/wmtest/{pid}')
def stop():
    sh('for f in /tmp/wmtest/tray.pid /tmp/wmtest/hung.pid; do test -f $f && kill $(cat $f) 2>/dev/null; rm -f $f; done')
    sh(f'rm -f {CMDS}')
def right_click(x, y):
    vm.move(x, y); nap(0.3)
    for down in (True, False):
        vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': 'right', 'down': down}}]}); nap(0.2)
    nap(1)
def scan(press, found):
    """Presses along the bar until `found` is true; returns where, or None."""
    for x in SCAN:
        press(x, BAR_Y)
        if found():
            return x
    return None
try:
    session('sh /tmp/wmtest/start-zshell.sh')
    base = open(os.path.join(HERE, 'guest', 'session.toml')).read()
    part = 'type = "tray"\nmax_visible = 3\nhidden = ["pretend 0"]\nspacing = 16\nhover = true'
    with_part = base.replace('[[bar.part]]\ntype = "clock"', f'[[bar.part]]\n{part}\n\n[[bar.part]]\ntype = "clock"')
    sh('cat > /tmp/wmtest/conf/desktop.toml', with_part.encode()); nap(7)
    sh(f'rm -f {CMDS}; touch {CMDS}')
    pretend(f'{CMDS} 6', 'tray.log', 'tray.pid')
    nap(6)
    all_ids = ids('tray:bar:') + ids('tray:behind:')
    check("the hidden icon is nowhere, the other five are there", sorted(all_ids) == ['z1', 'z2', 'z3', 'z4', 'z5'],
          (last('tray:bar:'), last('tray:behind:')))
    shot('204-tray-options')
    mark = len(events())
    def rest(x, y):
        vm.move(x, y); nap(1)
    at = scan(rest, lambda: 'tray:card:opened' in events()[mark:])
    check("resting on the arrow opens the card, with no click", at is not None, events()[mark:])
    shot('204-tray-card')
    key('esc'); nap(1)
    errs = sh("grep -i -E 'panic|CRITICAL|zohara-shell: tray' /tmp/wmtest/shell.log")
    check("no panic or tray error in the shell", errs.strip() == '', errs)
finally:
    stop(); nap(2)
    sh('rm -f /tmp/wmtest/conf/desktop.toml')
