# session: start-zshell.sh
# env: ZOHARA_WALLPAPER=file:///tmp/wmtest/wall/four%20colours.png
# The cube's overview has a side panel with the windows of every desktop and is seen from above (test 211 has the cube
# itself). The compositor logs where the panel's lines are and what it does. Look at 216*.png too: the panel, the cube
# beside it, and the front side seen from above (its top edge wider than its bottom edge).
# NOT TESTED: a touch screen, two screens, a real graphics card, a list long enough to scroll.
import re
CONF = '/home/tester/.config/zohara/compositor.toml'
said = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a 'overview:' || true")
last = lambda: said().strip().splitlines()[-1] if said().strip() else ''
def latest():
    """The panel's lines as they were last written: (groups by desktop, windows as (desktop, box))."""
    lines = said().splitlines()
    start = max((i for i, l in enumerate(lines) if 'panel at' in l), default=len(lines))
    groups, windows = {}, []
    for l in lines[start:]:
        m = re.search(r'panel group (-?\d+) at (-?\d+) (-?\d+) (\d+) (\d+)$', l)
        if m:
            groups[int(m.group(1))] = tuple(int(m.group(i)) for i in range(2, 6))
        m = re.search(r'panel window (\d+) on (-?\d+) at (-?\d+) (-?\d+) (\d+) (\d+)$', l)
        if m:
            windows.append((int(m.group(2)), tuple(int(m.group(i)) for i in range(3, 7))))
    return groups, windows
def strip():
    found = [re.search(r'desktop (\d+) at (-?\d+) (-?\d+) (\d+) (\d+)$', l) for l in said().splitlines()]
    return {int(m.group(1)): tuple(int(m.group(i)) for i in range(2, 6)) for m in found if m}
def middle(box):
    return box[0] + box[2] // 2, box[1] + box[3] // 2
def wheel(way):
    for down in (True, False):
        vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': way, 'down': down}}]})
    nap(1)
try:
    sh(f"mkdir -p /home/tester/.config/zohara; printf '[desktops]\\nswitch_style = \"cube\"\\n' > {CONF}"); nap(3)
    vm.move(640, 600); nap(1); shot('2160-desk')
    key('meta_l', 'w'); nap(2.5); shot('2161-panel')
    groups, windows = latest()
    check("the panel lists the two windows", 'panel lists 2 windows' in said() and [w[0] for w in windows] == [0, 0], repr((groups, windows)))
    check("and every desktop", all(d in groups for d in range(4)), repr(groups))
    check("the strip stands beside the panel", all(d[0] > 290 for d in strip().values()), repr(strip()))
    turned = said().count('cube turned')
    vm.move(*middle(windows[0][1])); nap(0.3); wheel('wheel-down'); wheel('wheel-down')
    check("the wheel over the panel does not turn the cube", said().count('cube turned') == turned, last())
    # up and down on the cube tips it
    drag(790, 300, 790, 420); nap(1); shot('2162-tipped')
    check("dragging down tips the cube further", 'cube tipped to 43 degrees' in said(), last())
    drag(790, 420, 790, 120); nap(1); shot('2163-level')
    check("dragging up levels it, to its limit", 'cube tipped to 0 degrees' in said(), last())
    drag(790, 300, 790, 420); nap(1)
    click(790, 400); nap(2.5)
    check("a click on the front side of the tipped cube goes there", 'cube goes to desktop 0' in said(), last())
    # a window of the panel onto another desktop's part
    key('meta_l', 'w'); nap(2.5)
    groups, windows = latest()
    drag(*middle(windows[0][1]), *middle(groups[1])); nap(2); shot('2164-moved')
    groups, windows = latest()
    check("a window is dragged to another desktop's part", 'moved panel window 0 to desktop 1' in said() and sorted(w[0] for w in windows) == [0, 1], repr((windows, last())))
    # a click on it goes there
    there = next(box for d, box in windows if d == 1)
    click(*middle(there)); nap(2.5); shot('2165-there')
    check("a click on a window of the panel goes to it", 'chose panel window' in said() and 'closed' in last(), last())
    # it is on the desktop shown now: back to the first by the strip
    key('meta_l', 'w'); nap(2.5)
    groups, windows = latest()
    i = next(n for n, (d, _) in enumerate(windows) if d == 1)
    drag(*middle(windows[i][1]), *middle(strip()[0])); nap(2); shot('2166-back')
    groups, windows = latest()
    check("and dragged onto a desktop of the strip it goes back", [w[0] for w in windows] == [0, 0], repr((windows, last())))
    click(*middle(groups[2])); nap(1.5)
    check("a click on a desktop's name turns the cube to it", 'cube turned to desktop 2' in said(), last())
    key('esc'); nap(2.5)
    # without the panel
    sh(f"printf '[desktops]\\nswitch_style = \"cube\"\\ncube_side_panel = false\\n' > {CONF}"); nap(3)
    before = said().count('panel at')
    key('meta_l', 'w'); nap(2.5); shot('2167-off')
    check("the setting takes the panel away", said().count('panel at') == before, last())
    key('esc'); nap(2)
    key('meta_l', '1'); nap(2)
    check("no panic", 'panicked' not in sh('sudo journalctl -u zt --no-pager'))
finally:
    sh(f'rm -f {CONF}')
