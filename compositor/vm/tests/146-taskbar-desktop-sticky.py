# session: start-zshell.sh
# env: DESKTOP_BUTTONS=1
# D120. `[windows] taskbar_this_desktop`: the taskbar lists only the windows of the desktop shown and those on all desktops.
# Ctrl+Alt+Tab: a switcher that stays open. A window that asked for attention has an orange dot on its row.
# Positions are for a 1280 by 800 screen at scale 1. The task buttons are right of the desktop buttons (which end near
# x 190) on the bar at the bottom; the list panel is 400 wide and centred, its rows 32 high under an edge of 6.
# NOT TESTED: the dot on a thumbnail, a minimised window on another desktop, a pinned program, two screens, Delete.
import subprocess
from drive import SHOTS
CFG = '~/.config/zohara/compositor.toml'
BAR = '420x40+200+756'
def conf(text):
    sh(f'mkdir -p ~/.config/zohara && cat > {CFG}', text.encode()); nap(3)
def elsewhere():
    return sorted(l.split('\t')[1] for l in sh('cat /run/user/1000/zohara-elsewhere-*').splitlines() if '\t' in l)
def bar(name):
    shot(name)
    out = f'{SHOTS}/{name}-bar.png'
    subprocess.run(['magick', f'{SHOTS}/{name}.png', '-crop', BAR, '+repage', out], check=True)
    return out
def differ(a, b):
    # the number of pixels that differ by more than a little
    r = subprocess.run(['magick', a, b, '-compose', 'difference', '-composite', '-colorspace', 'gray', '-threshold', '8%', '-format', '%[fx:mean*w*h]', 'info:'], capture_output=True, text=True)
    return float(r.stdout or 0)
events = lambda: sh('cat /tmp/wmtest/events.log')
journal = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager")
in_use = lambda n: state(n).get('active') is True
def kdown(code, down):
    vm.qmp('input-send-event', {'events': [{'type': 'key', 'data': {'down': down, 'key': {'type': 'qcode', 'data': code}}}]}); nap(0.4)
def row_at(rows, i):
    return 640, (800 - (32 * rows + 12)) // 2 + 6 + 32 * i + 16
def panel_shade(rows, name):
    shot(name); return pixel(name, 446, (800 - (32 * rows + 12)) // 2 + 20)
try:
    # --- the taskbar
    conf('[windows]\nswitcher = "list"\n')
    vm.move(900, 500); nap(0.5)
    both = bar('1460-both')
    conf('[windows]\nswitcher = "list"\ntaskbar_this_desktop = true\n[shortcuts]\nall-desktops = "Super+T"\n')
    check("nothing is elsewhere while every window is here", elsewhere() == [], elsewhere())
    check("and the buttons are as they were", differ(both, bar('1461-on')) < 100, differ(both, f'{SHOTS}/1461-on-bar.png'))
    key('meta_l', '2'); nap(1.5)
    check("on the second desktop both windows are listed as elsewhere", elsewhere() == ['ONE', 'TWO'], elsewhere())
    empty = bar('1462-second')
    # against the same desktop with the setting off: across desktops the lit button alone would make a difference
    conf('[windows]\nswitcher = "list"\n[shortcuts]\nall-desktops = "Super+T"\n')
    listed = bar('1462-second-listed')
    check("and their buttons are gone", differ(listed, empty) > 300, differ(listed, empty))
    conf('[windows]\nswitcher = "list"\ntaskbar_this_desktop = true\n[shortcuts]\nall-desktops = "Super+T"\n')
    mark = len(events())
    key('meta_l', '1'); nap(1.5)
    said = events()[mark:]
    check("back on the first they return", elsewhere() == [] and 'window:ONE' in said and 'window:TWO' in said, (elsewhere(), said))
    # TWO, the window in use, on all desktops
    key('meta_l', 't'); nap(1)
    key('meta_l', '2'); nap(1.5)
    check("a window on all desktops is not left out", elsewhere() == ['ONE'], elsewhere())
    # one button (icon, three letters, the line under it) is about 240 pixels; an empty bar against itself is none
    check("and keeps its button", differ(empty, bar('1463-sticky')) > 150, differ(empty, f'{SHOTS}/1463-sticky-bar.png'))
    # off all desktops it stays where it is shown, so this is done back on the first, with TWO chosen again
    key('meta_l', '1'); nap(1.5)
    key('alt', 'tab'); nap(1)
    key('meta_l', 't'); nap(1)
    check("both are windows of the first desktop again", elsewhere() == [] and in_use('two'), (elsewhere(), state('two')))
    key('meta_l', '2'); nap(1.5)
    check("and both are elsewhere from the second", elsewhere() == ['ONE', 'TWO'], elsewhere())
    key('meta_l', '1'); nap(1.5)

    # --- the switcher that stays
    sh(ENV + " setsid python3 -u win.py THREE > three.log 2>&1 < /dev/null &"); nap(3)
    # the other of ONE and TWO is used once more, so that which window is third in the list is known
    key('alt', 'tab'); nap(1)
    second = 'one' if in_use('one') else 'two'
    third = 'two' if second == 'one' else 'one'
    base = panel_shade(3, '1464-before')
    key('ctrl', 'alt', 'tab'); nap(1)
    check("Ctrl+Alt+Tab keeps the panel up when the keys are let go", panel_shade(3, '1465-sticky') != base, (base, pixel('1465-sticky', 446, 366)))
    key('tab'); key('ret'); nap(1)
    check("Tab and Enter choose the third in the list", in_use(third), (third, state('one'), state('two'), state('three')))
    closed = panel_shade(3, '1466-before-escape')
    key('ctrl', 'alt', 'tab'); nap(0.5); key('esc'); nap(1)
    check("Escape closes it and nothing changes", in_use(third) and panel_shade(3, '1466-closed') == closed, (third, state(third), closed, pixel('1466-closed', 446, 366)))
    key('ctrl', 'alt', 'tab'); nap(0.5); click(*row_at(3, 1)); nap(1)
    check("a click on the second row goes to the window used before", in_use(second), (second, state('one'), state('two'), state('three')))

    # --- attention
    sh('rm -f /tmp/wmtest/asks.fifo /tmp/wmtest/asks.log')
    sh(ENV + " setsid python3 -u wants-attention.py asks.log asks.fifo > asks.out 2>&1 < /dev/null &"); nap(3)
    key('alt', 'tab'); nap(1)
    sh('echo ask > /tmp/wmtest/asks.fifo'); nap(1.5)
    check("asking without the keyboard is noted", 'attention: a window asked for attention' in journal(), (sh('tail -5 /tmp/wmtest/asks.log /tmp/wmtest/asks.out')))
    key('ctrl', 'alt', 'tab'); nap(1); shot('1467-dot')
    x, y = 826, row_at(4, 1)[1]
    check("its row, the second, has the orange dot", pixel('1467-dot', x, y) == 'FF9500', pixel('1467-dot', x, y))
    check("and the first row has none", pixel('1467-dot', x, row_at(4, 0)[1]) != 'FF9500', pixel('1467-dot', x, row_at(4, 0)[1]))
    key('esc'); nap(1)
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3; grep -i panic /tmp/wmtest/shell.log")
    check("no panic", errs.strip() == '', errs)
finally:
    kdown('alt', False); kdown('ctrl', False)
    sh(f'pkill -f "win[.]py THREE"; pkill -f "wants-attention[.]py"; rm -f {CFG} /tmp/wmtest/asks.fifo')
