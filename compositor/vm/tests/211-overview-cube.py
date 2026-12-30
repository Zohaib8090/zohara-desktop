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
    sh(f"mkdir -p /home/tester/.config/zohara; printf '[desktops]\\nswitch_style = \"cube\"\\n' > {CONF}"); nap(3)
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
    click(1110, 400); nap(1.5); shot('2116-side')
    check("a click on a side turns to it", 'cube turned to desktop 1' in last(), last())
    key('esc'); nap(2.5); shot('2117-left')
    check("Escape goes back to where it was opened", said().count('cube goes to desktop 0') == 2 and pixel('2117-left', 391, 177) == pixel('2110-desk', 391, 177), last())
    check("no panic", 'panicked' not in sh('sudo journalctl -u zt --no-pager'))
finally:
    sh(f'rm -f {CONF}')
