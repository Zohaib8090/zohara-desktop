# session: start.sh
# env: ZOHARA_ALLOW_CAPTURE=1
# Capture is opened to the test's own `grim` (without it no ordinary program may read the screen, test 14); locked, it must
# still fail.
# The desktop menu (`[windows] desktop_menu`, on by default) and the lock screen's eye (`[lock] reveal = true`).
# Desktop: a right click released on bare wallpaper opens a menu (Open files, Terminal, Run a command, Overview, Change
# wallpaper, Displays, Keyboard shortcuts, Settings when installed, Lock); Terminal opens foot; one finger held on the wallpaper does the same; a right click on a window's body
# opens no desktop menu.
# Lock: the eye shows only once something is typed; held on the eye, the characters show (the field changes); letting go
# shows the dots again; a screen capture while locked fails and writes no file; the password of test 21 still unlocks.
# Positions are for a 1280 by 800 screen at scale 1: the menu opens at its click with 6 points above its first row, rows 32
# points high, so Terminal's row is at y 555 for a click at (1000, 500) (low enough to fit with all nine rows); the lock's
# field is x 470 to 810, y 475 to 527 and its eye is the right-hand 52 points of it, centred at (780, 501).
# NOT TESTED: the Settings entry (not installed in the VM), Displays and Run (they open their own panels), a second screen,
# a real touch screen (a finger only through finger.py), the eye going out when the screens go off (not wired, see
# SESSION.md), `desktop_menu = false` (its settings line is unit tested only).
import os, subprocess
from drive import HERE, ENV, SHOTS

token = open(os.path.join(HERE, 'guest', 'lock-test-token')).read().strip()
CFG = '~/.config/zohara/compositor.toml'
WALL = (1000, 500)              # bare wallpaper, away from the test windows
MENU_TERMINAL = (1100, 555)     # the second row of the menu opened at WALL
MENU_BOX = '140x100+1040+540'   # inside the menu opened at WALL, clear of a pointer resting at WALL
WINDOW_BODY = (250, 450)        # inside the test window TWO, below its text field (which has a menu of its own)
EYE, FIELD_BOX = (780, 501), '340x52+470+475'
rclick = lambda x, y: vm.click(x, y, button='right')
def conf(text):
    sh(f'mkdir -p ~/.config/zohara && cat > {CFG}', text.encode()); nap(3)
def differs(a, b, box=None):
    # ImageMagick prints the count of differing pixels on stderr: 0 when the pictures (or the boxes in them) are the same
    names = [f'{SHOTS}/{a}.png', f'{SHOTS}/{b}.png']
    if box:
        names = [crop(n, box) for n in names]
    r = subprocess.run(['magick', 'compare', '-metric', 'AE', names[0], names[1], 'null:'], capture_output=True, text=True)
    return float(r.stderr.split()[0]) > 0
def crop(path, box):
    out = path[:-4] + '-' + box + '.png'
    subprocess.run(['magick', path, '-crop', box, '+repage', out], check=True)
    return out
def locked(name):
    p = pixel(name, 3, 3)
    return len(p) == 6 and abs(int(p[0:2], 16) - 26) <= 5 and abs(int(p[2:4], 16) - 34) <= 5
running = lambda: sh('pgrep -x zohara-lock').strip()
sh('sudo sh /tmp/wmtest/lock-test-pam.sh on')
try:
    conf('[windows]\ndesktop_menu = true\n[lock]\nreveal = true\n')
    sh('pkill -x foot; true')
    sh(ENV + " setsid python3 -u win.py TWO > two.log 2>&1 < /dev/null &"); nap(3)

    # --- the desktop menu
    # each pair of pictures has the mouse pointer in the same place, and the boxes compared are clear of it
    vm.move(*WALL); nap(0.8); shot('1360-bare')
    rclick(*WALL); nap(1.2); shot('1361-menu')
    check("a right click on bare wallpaper opens the desktop menu", differs('1360-bare', '1361-menu', MENU_BOX), 'no change in the menu place')
    click(*MENU_TERMINAL); nap(3)
    check("Terminal in the menu opens foot", sh('pgrep -x foot').strip() != '', sh('pgrep -a foot'))
    sh('pkill -x foot; true'); nap(1)

    vm.move(*WINDOW_BODY); nap(0.8); shot('1362-window')
    rclick(*WINDOW_BODY); nap(1.2); shot('1362-window-right')
    check("a right click on a window's body opens no desktop menu", not differs('1362-window', '1362-window-right', '140x100+290+480'), 'the place of a desktop menu changed')
    key('esc'); nap(0.5)

    # one finger held on the wallpaper for a second opens the same menu
    vm.move(100, 700); nap(0.8); shot('1363-before')
    finger(f'hold {WALL[0]} {WALL[1]}'); nap(0.5); shot('1363-held')
    check("one finger held on bare wallpaper opens the menu", differs('1363-before', '1363-held', MENU_BOX), 'no menu in its place')
    finger('up'); key('esc')

    # --- the lock screen's eye
    # a capture works before the lock, so that its failure behind the lock says something
    rc = sh(ENV + ' timeout 10 grim /tmp/wmtest/open-grim.png > /tmp/wmtest/open-grim.log 2>&1; echo exit=$?; rm -f /tmp/wmtest/open-grim.png')
    check("a screen capture works while not locked", 'exit=0' in rc, rc)
    key('meta_l', 'l'); nap(3); shot('1364-lock')
    check("the lock screen is up", locked('1364-lock') and running() != '', (pixel('1364-lock', 3, 3), running()))
    vm.move(*EYE); nap(0.3)
    typ('abc'); nap(1); shot('1365-typed')
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': 'left', 'down': True}}]}); nap(1.0)
    shot('1366-held-eye')
    check("held on the eye, the characters show: the field changes", differs('1365-typed', '1366-held-eye', FIELD_BOX), 'the field did not change')
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': 'left', 'down': False}}]}); nap(1.0)
    shot('1367-let-go')
    check("let go, the dots come back", not differs('1365-typed', '1367-let-go', FIELD_BOX), 'the field differs from the dots')

    # a screen capture while locked fails and writes no file
    rc = sh(ENV + ' rm -f /tmp/wmtest/lock-grim.png; timeout 10 grim /tmp/wmtest/lock-grim.png > /tmp/wmtest/lock-grim.log 2>&1; echo exit=$?; ls /tmp/wmtest/lock-grim.png 2>/dev/null; true')
    check("a screen capture while locked fails and writes no file", 'exit=0' not in rc and 'lock-grim.png' not in rc, rc)

    # the password still unlocks ('abc' is still typed: Escape empties the field first)
    key('esc'); typ(token); key('ret'); nap(3); shot('1368-open')
    check("the password of test 21 unlocks", running() == '', running())
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    sh('sudo sh /tmp/wmtest/lock-test-pam.sh off; pkill -9 -x zohara-lock; pkill -x foot; pkill -f "win[.]py TWO"; rm -f ~/.config/zohara/compositor.toml; true')
