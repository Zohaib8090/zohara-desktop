# session: start.sh
# The overview, more (see 98 for the basics): a minimised window is a plain card in the grid, and a click on the card
# brings the window back; the overview opens over a full-screen window, which is still full screen after it is left;
# and leaving it puts the pictures back first (`overview: leaving`) and ends it a moment later (`overview: closed`).
# The compositor logs `overview: opened with N windows on M screens` and `overview: tile I at x y w h`. The card is the
# picture whose top left corner is the card's ground colour (dark theme: 303448) and no window's own colour. Windows OVA
# and OVB are used; OVB is the one minimised and it is full screen with F11 (win.py). Not tried here: a lock (it needs
# a password), and a window hidden from captures (no capture is taken here).
import re
journal = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a 'overview:' || true").splitlines()
TILE = re.compile(r'overview: tile (\d+) at (-?\d+) (-?\d+) (\d+) (\d+)$')
CARD = '303448'
DESK = re.compile(r'overview: desktop (\d+) at (-?\d+) (-?\d+) (\d+) (\d+)$')
def desk(n):
    # the centre of a desktop of the strip in the overview opened last
    at = [m for m in map(DESK.search, journal()) if m and int(m.group(1)) == n][-1]
    x, y, w, h = (int(at.group(i)) for i in range(2, 6))
    return x + w // 2, y + h // 2
def drag(a, b):
    vm.move(*a); nap(0.5); button('left', True)
    for step in range(1, 11):
        vm.move(a[0] + (b[0] - a[0]) * step // 10, a[1] + (b[1] - a[1]) * step // 10); nap(0.05)
    nap(0.5); button('left', False); nap(1.5)
def tiles_now():
    # the pictures of the overview opened last: {index: (x, y, w, h)}
    tiles = {}
    for l in journal():
        if 'opened with' in l:
            tiles = {}
        m = TILE.search(l)
        if m:
            tiles[int(m.group(1))] = tuple(int(m.group(i)) for i in range(2, 6))
    return tiles
def button(which, down):
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': which, 'down': down}}]}); nap(0.2)
def click(x, y):
    vm.move(x, y); nap(0.5); button('left', True); button('left', False); nap(1.5)
def start_windows():
    for n in 'ab':
        sh(ENV + f" setsid python3 -u win.py OV{n.upper()} > /tmp/wmtest/ov{n}.log 2>&1 < /dev/null &")
        nap(2.5)
    nap(1)
def stop_windows():
    sh('pkill -f "win[.]py OV"'); nap(1.5)
try:
    sh('pkill -f "win[.]py ONE"; pkill -f "win[.]py TWO"'); nap(1.5)
    stop_windows(); start_windows()
    check("OVB has the keyboard before anything", state('ovb').get('active') is True, state('ovb'))
    # a minimised window is still a picture in the grid, as a card
    key('meta_l', 'm'); nap(1.5)
    check("Super+M minimises OVB", state('ovb').get('active') is False, state('ovb'))
    mark = len(journal())
    key('meta_l', 'w'); nap(1.5)
    tiles = tiles_now()
    check("the overview opens over both windows, the minimised one too", any('opened with 2 windows' in l for l in journal()[mark:]), journal()[mark:][-4:])
    shot('1030-cards')
    cards = [i for i, (x, y, w, h) in tiles.items() if pixel('1030-cards', x + 6, y + 6) == CARD]
    check("one of the pictures is a plain card (the minimised window)", len(cards) == 1, (tiles, [pixel('1030-cards', x + 6, y + 6) for x, y, w, h in tiles.values()]))
    if cards:
        x, y, w, h = tiles[cards[0]]
        # a click on the card brings the window back and leaves the overview
        mark = len(journal())
        click(x + w // 2, y + h // 2)
        check("a click on the card goes to it", any('chose tile %d' % cards[0] in l for l in journal()[mark:]), journal()[mark:][-4:])
        check("and the minimised window is back on the screen", state('ovb').get('active') is True, state('ovb'))
    # a full-screen window stays full screen under the overview and after it
    key('f11'); nap(1.5)
    check("OVB is full screen", state('ovb').get('full') is True, state('ovb'))
    shot('1031-full')
    mark = len(journal())
    key('meta_l', 'w'); nap(1.5)
    check("the overview opens over a full-screen window", any('opened with 2 windows' in l for l in journal()[mark:]), journal()[mark:][-4:])
    # and is seen there, not only logged: the left edge is the backdrop, no longer the full-screen window
    shot('1032-over-full')
    before, over = pixel('1031-full', 4, 500), pixel('1032-over-full', 4, 500)
    check("it is drawn over the full-screen window", before != over, (before, over))
    # leaving: the pictures go back first, and the overview ends after that
    mark = len(journal())
    key('esc'); nap(0.05)
    check("leaving starts", any('overview: leaving' in l for l in journal()[mark:]), journal()[mark:][-4:])
    nap(1.5)
    check("and ends: the overview is closed", any('overview: closed' in l for l in journal()[mark:]), journal()[mark:][-4:])
    check("the full-screen window is still full screen after it", state('ovb').get('full') is True, state('ovb'))
    key('f11'); nap(1.5)
    # a card dropped on a desktop of the strip takes its minimised window there
    key('meta_l', 'm'); nap(1.5)
    key('meta_l', 'w'); nap(1.5)
    tiles = tiles_now()
    shot('1033-drag-card')
    cards = [i for i, (x, y, w, h) in tiles.items() if pixel('1033-drag-card', x + 6, y + 6) == CARD]
    check("the minimised window is a card again", len(cards) == 1, tiles)
    if cards:
        x, y, w, h = tiles[cards[0]]
        mark = len(journal())
        drag((x + w // 2, y + h // 2), desk(1))
        check("the card is dropped on the second desktop", any('moved tile %d to desktop 1' % cards[0] in l for l in journal()[mark:]), journal()[mark:][-4:])
        mark = len(journal())
        click(*desk(1))
        key('meta_l', 'w'); nap(1.5)
        check("and its window is there", any('opened with 1 windows' in l for l in journal()[mark:]), journal()[mark:][-4:])
        key('esc'); nap(1)
        key('meta_l', 'backspace'); nap(1.5)
    else:
        key('esc'); nap(1)
finally:
    button('left', False)
    stop_windows()
    sh('rm -f ~/.config/zohara/compositor.toml')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("the session still runs, with no panic", errs.strip() == '' and sh('pgrep -nx zohara-session').strip() != '', errs)
