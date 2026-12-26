# session: start-zshell.sh
# The system tray: a stand-in program (guest/tray-pretend.py) registers six status icons, z0 to z5. Four stand on the bar
# and two behind the arrow; one that needs attention comes to the bar; a passive one goes behind the arrow; a click on an
# icon activates it; a right click opens its menu; a frozen program does not hold the bar. The shell logs `tray:bar:` and
# `tray:behind:` (the ids), `tray:activate:ID`, `tray:menu:N:ID` and `tray:card:opened`. The icons and the arrow are found
# by clicking along the bar from the right. Not checked: the pictures themselves (screenshots `93-tray`, `93-menu`) and a
# click on a menu entry (the shell's own GTK test tray_gtk does that).
from drive import HERE, ENV, SHOTS, vm
import os
BUS = ENV + ' export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; '
CMDS = '/tmp/wmtest/tray.cmd'
BAR_Y = 776
# the clock is at the right edge, the tray left of it
SCAN = range(1186, 1040, -10)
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
    with_part = base.replace('[[bar.part]]\ntype = "clock"', '[[bar.part]]\ntype = "tray"\n\n[[bar.part]]\ntype = "clock"')
    sh('cat > /tmp/wmtest/conf/desktop.toml', with_part.encode()); nap(7)
    sh(f'rm -f {CMDS}; touch {CMDS}')
    pretend(f'{CMDS} 6', 'tray.log', 'tray.pid')
    nap(6)
    check("the stand-in's icons are registered", said().count('registered') == 6 and 'Traceback' not in said(), said())
    check("four icons stand on the bar", len(last('tray:bar:').split(',')) == 4 and ids('tray:bar:') != [], last('tray:bar:'))
    check("the others are behind the arrow", len(ids('tray:bar:')) + len(ids('tray:behind:')) == 6, (last('tray:bar:'), last('tray:behind:')))
    shot('93-tray')

    hidden = ids('tray:behind:')[0] if ids('tray:behind:') else 'z5'
    command(f'status {hidden[1:]} NeedsAttention')
    check("one that needs attention comes to the bar", hidden in ids('tray:bar:'), (hidden, last('tray:bar:')))
    command(f'status {hidden[1:]} Passive')
    check("a passive one goes behind the arrow", hidden in ids('tray:behind:'), (hidden, last('tray:behind:')))

    at = scan(click, lambda: ' activate' in said())
    check("a left click on an icon activates it", at is not None, said())
    mark = len(events())
    at = scan(right_click, lambda: any(w.startswith('tray:menu:3:') for w in events()[mark:]))
    check("a right click opens the icon's menu", at is not None, events()[mark:])
    shot('93-menu')
    key('esc'); nap(1)
    mark = len(events())
    at = scan(click, lambda: 'tray:card:opened' in events()[mark:])
    check("the arrow opens the card with the rest", at is not None, events()[mark:])
    shot('93-card')
    key('esc'); nap(1)

    # a program that registers and then answers nothing: the bar goes on working
    pretend(f'{CMDS} 1 hung', 'hung.log', 'hung.pid')
    nap(6)
    check("the frozen stand-in registered", 'hung' in sh('cat /tmp/wmtest/hung.log'), sh('cat /tmp/wmtest/hung.log'))
    before = said().count(' activate')
    at = scan(click, lambda: said().count(' activate') > before)
    check("with a frozen program there, a click still works", at is not None, said())
    key('esc'); nap(1)

    stop(); nap(3)
    check("the icons go with their programs", ids('tray:bar:') == [] and ids('tray:behind:') == [],
          (last('tray:bar:'), last('tray:behind:')))
    errs = sh("grep -i -E 'panic|CRITICAL|zohara-shell: tray' /tmp/wmtest/shell.log")
    check("no panic or tray error in the shell", errs.strip() == '', errs)
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic in the compositor", errs.strip() == '', errs)
finally:
    stop(); nap(2)
    sh('rm -f /tmp/wmtest/conf/desktop.toml')
