# session: start.sh
# Snap layouts: Super+Z (and resting the pointer on a maximise button for 0.4 s) opens the panel of layouts. The compositor
# logs where the panel and each zone are (`layouts: opened from`, `layouts: zone N ... at x y w h`), and what is chosen
# (`layouts: chose ...`), closed (`layouts: closed`) or dropped on the bar at the top (`layouts: dropped on ...`). Enter
# and a click put the window in a zone; snap assist then offers the other window for the free half; the arrows move the
# mark; Escape and a click elsewhere close the panel; a drag to the top of the screen shows the bar, and a drop at the very
# top edge still maximises; `[windows] snap_layouts = false` turns all of it off.
# Windows SNZA and SNZB (GTK) draw their own buttons, so resting is tried on two `foot` windows, which this desktop frames.
# The zone and button places come from the journal.
import re
SETTINGS = '~/.config/zohara/compositor.toml'
def write(text):
    sh(f"mkdir -p ~/.config/zohara; printf '{text}' > {SETTINGS}"); nap(3)
ZONE = re.compile(r'layouts: zone (\d+) (.*) at (-?\d+) (-?\d+) (\d+) (\d+)$')
journal = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a 'layouts:' || true").splitlines()
LOGS = {'a': '/tmp/wmtest/snz-a.log', 'b': '/tmp/wmtest/snz-b.log'}
def width(n):
    m = re.search(r'w=(\d+)', sh("grep -a ' state ' " + LOGS[n] + " | tail -1"))
    return int(m.group(1)) if m else -1
def maximised():
    return 'max=True' in sh("grep -a ' state ' /tmp/wmtest/snz-a.log /tmp/wmtest/snz-b.log | tail -2")
def button(down):
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'down': down, 'button': 'left'}}]}); nap(0.2)
def click(x, y):
    vm.move(x, y); nap(0.5); button(True); button(False); nap(1)
def hold(name, down):
    vm.qmp('input-send-event', {'events': [{'type': 'key', 'data': {'down': down, 'key': {'type': 'qcode', 'data': name}}}]}); nap(0.3)
def last_zones():
    # the zones of the latest panel opened: (index, mode, x, y, w, h)
    out = []
    for l in journal():
        if 'opened from' in l:
            out = []
        m = ZONE.search(l)
        if m:
            out.append((int(m.group(1)), m.group(2), int(m.group(3)), int(m.group(4)), int(m.group(5)), int(m.group(6))))
    return out
def anchor():
    line = [l for l in journal() if 'opened from' in l][-1]
    return tuple(int(v) for v in line.split('opened from ')[1].split())
def centre(zone):
    return zone[2] + zone[4] // 2, zone[3] + zone[5] // 2
try:
    sh('pkill -f "win[.]py ONE"; pkill -f "win[.]py TWO"'); nap(1.5)
    for n in 'ab':
        sh(ENV + f" setsid python3 -u win.py SNZ{n.upper()} > {LOGS[n]} 2>&1 < /dev/null &")
        nap(2.5)
    nap(1)
    # Super+Z: the panel opens by the window in use; five layouts make thirteen zones on this screen
    mark = len(journal())
    key('meta_l', 'z'); nap(1.5)
    zones = last_zones()
    check("Super+Z opens the snap layouts panel", len(zones) > 0 and 'opened from' in ' '.join(journal()[mark:]), journal()[mark:][-4:])
    check("with the thirteen zones of five layouts on this screen", len(zones) == 13, zones)
    shot('970-layouts-open')
    key('ret'); nap(1.5)
    check("Enter puts the window in the first zone: the left half", 540 <= width('b') <= 680, (width('a'), width('b')))
    # snap assist: the other window is offered for the free half, and Enter places it there
    key('ret'); nap(1.5)
    check("snap assist offers the other window for the free half, and Enter places it", 540 <= width('a') <= 680, (width('a'), width('b')))
    # the arrows move the mark: Right, Right is the third zone, the two thirds on the left
    mark = len(journal())
    key('meta_l', 'z'); nap(1)
    key('right'); key('right'); nap(0.5)
    key('ret'); nap(1.5)
    check("the arrows and Enter put the window in the two-thirds zone", any('chose Columns(Columns { first: 0, last: 1 })' in l for l in journal()[mark:]), journal()[mark:][-4:])
    # Escape closes the panel without a change
    mark = len(journal())
    key('meta_l', 'z'); nap(1)
    key('esc'); nap(1)
    check("Escape closes the panel", any('layouts: closed' in l for l in journal()[mark:]) and not any('chose' in l for l in journal()[mark:]), journal()[mark:][-4:])
    # a click elsewhere closes it too, and the click goes on to the screen
    mark = len(journal())
    key('meta_l', 'z'); nap(1)
    click(1200, 740)
    check("a click elsewhere closes the panel", any('layouts: closed' in l for l in journal()[mark:]), journal()[mark:][-4:])
    # resting on the maximise button of a window behind: the panel comes, the keyboard stays with the window in use
    sh('pkill -f "win[.]py SNZ"'); nap(1.5)
    for title in ('BACK', 'FRONT'):
        sh(ENV + f" setsid foot --title={title} -- sh -c 'cat > /tmp/wmtest/typed-{title}; sleep 600' > /dev/null 2>&1 < /dev/null &"); nap(4)
    # the anchor of the panel is that button (from Super+Z), and it opens after 0.4 s
    key('meta_l', 'z'); nap(1)
    ax, ay, aw, ah = anchor()
    key('esc'); nap(1)
    check("the maximise button of the window in use has a place on the screen", aw > 0 and ah > 0, (ax, ay, aw, ah))
    mark = len(journal())
    vm.move(ax + aw // 2, ay + ah // 2); nap(0.8)
    check("resting on the maximise button opens the panel by it", any('opened from' in l for l in journal()[mark:]) and anchor() == (ax, ay, aw, ah), journal()[mark:][-4:])
    shot('971-rested')
    typ('x'); key('ret'); nap(1)
    check("a key goes to the program and closes the panel", 'x' in sh('cat /tmp/wmtest/typed-FRONT') and any('layouts: closed' in l for l in journal()[mark:]), (sh('cat /tmp/wmtest/typed-FRONT'), journal()[mark:][-3:]))
    vm.move(1000, 700); nap(0.5)
    mark = len(journal())
    vm.move(ax + aw // 2, ay + ah // 2); nap(0.8)
    vm.move(1000, 700); nap(0.8)
    check("moving away closes it", any('opened from' in l for l in journal()[mark:]) and any('layouts: closed' in l for l in journal()[mark:]), journal()[mark:][-3:])
    vm.move(ax + aw // 2, ay + ah // 2); nap(0.8)
    # a click on the middle third puts the window there
    zones = last_zones()
    middle = [z for z in zones if z[1] == 'Columns(Columns { first: 1, last: 1 })']
    check("the panel has the middle third", len(middle) == 1, zones)
    if middle:
        mark = len(journal())
        click(*centre(middle[0]))
        check("a click on a zone puts the window in it", any('chose Columns(Columns { first: 1, last: 1 })' in l for l in journal()[mark:]), journal()[mark:][-4:])
    # the bar: a window dragged to the top shows the layouts; a drop on the middle column of it places the window there
    mark = len(journal())
    hold('meta_l', True)
    vm.move(700, 400); nap(0.3); button(True); nap(0.2)
    for step in range(1, 11):
        vm.move(700 + (746 - 700) * step // 10, 400 - (400 - 85) * step // 10); nap(0.05)
    nap(0.5); shot('972-bar')
    button(False); hold('meta_l', False); nap(1)
    check("a drop on the bar at the top places the window in the zone under the pointer", any('layouts: dropped on Columns(Columns { first: 1, last: 1 })' in l for l in journal()[mark:]), journal()[mark:][-4:])
    # the very top edge still maximises, away from the bar
    mark = len(journal())
    hold('meta_l', True)
    vm.move(700, 400); nap(0.3); button(True); nap(0.2)
    for step in range(1, 11):
        vm.move(700, 400 - 400 * step // 10); nap(0.05)
    nap(0.5)
    button(False); hold('meta_l', False); nap(1)
    shot('973-top')
    # maximised: the window reaches both sides of the screen
    sides = [pixel('973-top', x, 500) for x in (60, 1220)]
    check("a drop at the very top edge, not on the bar, maximises", not any('dropped on' in l for l in journal()[mark:]) and '1A1C24' not in sides, (sides, journal()[mark:][-2:]))
    # the setting turns it all off
    write('[windows]\\nsnap_layouts = false\\n')
    mark = len(journal())
    key('meta_l', 'z'); nap(1.5)
    check("with snap_layouts = false, Super+Z opens nothing", not any('opened from' in l for l in journal()[mark:]), journal()[mark:][-4:])
finally:
    button(False)
    sh('pkill -f "win[.]py SNZ"; pkill -x foot; rm -f ~/.config/zohara/compositor.toml')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("the session still runs, with no panic", errs.strip() == '' and sh('pgrep -nx zohara-session').strip() != '', errs)
