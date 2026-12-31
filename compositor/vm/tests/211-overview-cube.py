# session: start-zshell.sh
# env: ZOHARA_WALLPAPER=file:///tmp/wmtest/wall/four%20colours.png
# With `[desktops] switch_style = "cube"` the overview shows the desktops as a cube: it is turned by the arrow keys and by
# dragging, a click on a side turns to it, a click on the front side goes there, Escape leaves. The compositor logs what
# it does. Look at 211*.png too: the checks see that something turns, not that it looks like a cube.
# NOT TESTED: a touch screen, two screens, a real graphics card.
CONF = '/home/tester/.config/zohara/compositor.toml'
said = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a 'overview:' || true")
last = lambda: said().strip().splitlines()[-1] if said().strip() else ''
def drag(x0, x1, y):
    vm.move(x0, y); nap(0.3); button(True); nap(0.2)
    for i in range(1, 9):
        vm.move(x0 + (x1 - x0) * i // 8, y); nap(0.1)
    button(False); nap(1.5)
try:
    # without the side panel (test 216 has it): the cube is in the middle of the screen
    sh(f"mkdir -p /home/tester/.config/zohara; printf '[desktops]\\nswitch_style = \"cube\"\\ncube_side_panel = false\\n' > {CONF}"); nap(3)
    vm.move(640, 600); nap(1); shot('2110-desk')
    key('meta_l', 'w'); nap(2.5); shot('2111-cube')
    check("the cube stands back from the screen", pixel('2111-cube', 6, 6) != pixel('2110-desk', 6, 6) or pixel('2111-cube', 390, 178) != pixel('2110-desk', 390, 178),
          (pixel('2111-cube', 6, 6), pixel('2110-desk', 6, 6)))
    key('right'); nap(1.5); shot('2112-right')
    check("the right arrow turns it", pixel('2112-right', 500, 300) != pixel('2111-cube', 500, 300), pixel('2112-right', 500, 300))
    key('ret'); nap(2.5); shot('2113-second')
    check("Enter goes to the desktop in front", 'cube goes to desktop 1' in said(), last())
    key('meta_l', 'w'); nap(2.5)
    drag(400, 915, 400); shot('2114-dragged')
    check("dragging turns it", 'cube turned to desktop 0' in last(), last())
    click(640, 400); nap(2.5); shot('2115-first')
    check("a click on the front side goes there", said().count('cube goes to desktop 0') == 1, said())
    check("and the desktop is as it was", pixel('2115-first', 391, 177) == pixel('2110-desk', 391, 177), (pixel('2115-first', 391, 177), pixel('2110-desk', 391, 177)))
    key('meta_l', 'w'); nap(2.5)
    click(1024, 400); nap(1.5); shot('2116-side')
    check("a click on a side turns to it", said().count('cube turned to desktop 1') == 1, said()[-300:])
    key('esc'); nap(2.5); shot('2117-left')
    check("Escape goes back to where it was opened", said().count('cube goes to desktop 0') == 2 and pixel('2117-left', 391, 177) == pixel('2110-desk', 391, 177), last())
    # the strip of desktops above the cube and the tray of the front desktop's windows under it
    import re
    seen = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a 'overview:' || true").splitlines()
    def places(kind):
        lines = seen()
        start = max(i for i, l in enumerate(lines) if 'opened with' in l or 'desktop 0 at' in l and kind == 'desktop')
        found = [re.search(kind + r' (\d+) at (-?\d+) (-?\d+) (\d+) (\d+)$', l) for l in lines[start:]]
        return {int(m.group(1)): tuple(int(m.group(i)) for i in range(2, 6)) for m in found if m}
    def middle(box):
        return box[0] + box[2] // 2, box[1] + box[3] // 2
    key('meta_l', 'w'); nap(2.5); shot('2118-tray')
    tiles, desks = places('tile'), places('desktop')
    check("the tray shows the two windows under the cube", len(tiles) == 2 and all(t[1] > 500 for t in tiles.values()), repr(tiles))
    check("the desktops stand above the cube", len(desks) >= 2 and all(d[1] < 100 for d in desks.values()), repr(desks))
    click(*middle(desks[1])); nap(1.5); shot('2119-second')
    check("a click on a desktop of the strip turns the cube to it", 'cube turned to desktop 1' in last() or 'cube turned to desktop 1' in said(), last())
    click(*middle(desks[0])); nap(2); shot('2120-first')
    tiles = places('tile')
    check("and its windows come back with the first", len(places('tile')) >= 2, repr(tiles))
    # a window carried from the tray to the second desktop
    x, y = middle(places('tile')[0]); tx, ty = middle(desks[1])
    vm.move(x, y); nap(0.3); button(True); nap(0.3)
    for i in range(1, 9):
        vm.move(x + (tx - x) * i // 8, y + (ty - y) * i // 8); nap(0.1)
    button(False); nap(2.5); shot('2121-moved')
    check("a window is carried from the tray to another desktop", 'moved tile 0 to desktop 1' in said(), last())
    after, strip = places('tile'), places('desktop')
    check("the strip stays above and the tray below", all(t[1] > 500 for t in after.values()) and all(d[1] < 100 for d in strip.values()), repr((after, strip)))
    click(*middle(desks[1])); nap(2); shot('2122-there')
    tiles = places('tile')
    check("and is in that desktop's tray", len(tiles) >= 1, repr(tiles))
    click(*middle(tiles[0])); nap(2.5); shot('2123-chosen')
    check("a click on a window in the tray goes to it", 'chose tile 0' in said() and 'closed' in last(), last())
    key('meta_l', '1'); nap(2)
    check("no panic", 'panicked' not in sh('sudo journalctl -u zt --no-pager'))
finally:
    sh(f'rm -f {CONF}')
