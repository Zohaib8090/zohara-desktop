# session: start.sh
# Overview: Super+W (or the top left corner, set in this test) shrinks the windows of this desktop into a grid of live
# pictures under a strip of the desktops. The compositor logs what it does: `overview: opened with N windows on M
# screens`, `overview: tile I at x y w h` for each picture and `overview: desktop D at x y w h` for each desktop of the
# strip, then `overview: chose tile I`, `closed tile I`, `moved tile I to desktop D`, `went to desktop D`, and
# `overview: closed` when it is left. Windows OVA and OVB take the first two pictures. Keys typed in it reach no program:
# the entry of the windows must not change. The places come from the journal
# and no pixel is guessed. A lock is not tried here (it needs a password); the lock is checked by hand.
import re
SETTINGS = '~/.config/zohara/compositor.toml'
def write(text):
    sh(f"mkdir -p ~/.config/zohara; printf '{text}' > {SETTINGS}"); nap(3)
journal = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a 'overview:' || true").splitlines()
TILE = re.compile(r'overview: tile (\d+) at (-?\d+) (-?\d+) (\d+) (\d+)$')
DESK = re.compile(r'overview: desktop (\d+) at (-?\d+) (-?\d+) (\d+) (\d+)$')
LOGS = {'a': 'ova', 'b': 'ovb'}
def latest():
    # the pictures and desktops of the overview opened last: {index: (x, y, w, h)} for each
    tiles, desks = {}, {}
    for l in journal():
        if 'opened with' in l:
            tiles, desks = {}, {}
        m = TILE.search(l)
        if m:
            tiles[int(m.group(1))] = tuple(int(m.group(i)) for i in range(2, 6))
        m = DESK.search(l)
        if m:
            desks[int(m.group(1))] = tuple(int(m.group(i)) for i in range(2, 6))
    return tiles, desks
def centre(r):
    return r[0] + r[2] // 2, r[1] + r[3] // 2
def button(which, down):
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': which, 'down': down}}]}); nap(0.2)
def click(x, y, which='left'):
    vm.move(x, y); nap(0.5); button(which, True); button(which, False); nap(1)
def start_windows():
    for n in 'ab':
        sh(ENV + f" setsid python3 -u win.py OV{n.upper()} > /tmp/wmtest/{LOGS[n]}.log 2>&1 < /dev/null &")
        nap(2.5)
    nap(1)
def stop_windows():
    sh('pkill -f "win[.]py OV"'); nap(1.5)
try:
    sh('pkill -f "win[.]py ONE"; pkill -f "win[.]py TWO"'); nap(1.5)
    stop_windows(); start_windows()
    # Super+W opens it over the two windows; the places are logged
    mark = len(journal())
    key('meta_l', 'w'); nap(1.5)
    tiles, desks = latest()
    check("Super+W opens the overview over the two windows", any('opened with 2 windows' in l for l in journal()[mark:]), journal()[mark:][-4:])
    check("each picture and each of the four desktops has a place", len(tiles) == 2 and len(desks) == 4, (tiles, desks))
    shot('980-overview-open')
    # the pictures are in front of what covers the desktop: the middle of a picture is not the backdrop's colour
    seen = [pixel('980-overview-open', *centre(tiles[i])) for i in sorted(tiles)]
    back = pixel('980-overview-open', 4, 500)
    check("the windows are seen over the backdrop", seen and all(p != back for p in seen), (seen, back))
    # Escape leaves it and nothing is chosen
    mark = len(journal())
    key('esc'); nap(1)
    check("Escape leaves the overview and chooses nothing", any('overview: closed' in l for l in journal()[mark:]) and not any('chose' in l for l in journal()[mark:]), journal()[mark:][-4:])
    # Super+W again leaves it
    key('meta_l', 'w'); nap(1.5)
    mark = len(journal())
    key('meta_l', 'w'); nap(1)
    check("Super+W again leaves it", any('overview: closed' in l for l in journal()[mark:]), journal()[mark:][-4:])
    # typed keys reach no program
    key('meta_l', 'w'); nap(1.5)
    typ('zz'); nap(1)
    check("typed keys reach no program: no entry of OVA or OVB changed", not any(' text ' in l for l in sh('cat /tmp/wmtest/ova.log /tmp/wmtest/ovb.log').splitlines()), sh('tail -3 /tmp/wmtest/ova.log /tmp/wmtest/ovb.log'))
    key('esc'); nap(1)
    # the arrow moves the mark, and Return goes to the window it is on
    key('meta_l', 'w'); nap(1.5)
    mark = len(journal())
    key('right'); key('ret'); nap(1.5)
    check("the arrow moves the mark and Return goes to the second picture", any('chose tile 1' in l for l in journal()[mark:]), journal()[mark:][-4:])
    # a click on a picture goes to it
    key('meta_l', 'w'); nap(1.5)
    tiles, desks = latest()
    mark = len(journal())
    click(*centre(tiles[0]))
    check("a click on a picture goes to it and leaves the overview", any('chose tile 0' in l for l in journal()[mark:]) and any('overview: closed' in l for l in journal()[mark:]), journal()[mark:][-4:])
    # a click on a desktop of the strip goes there (Super+BackSpace goes back)
    key('meta_l', 'w'); nap(1.5)
    tiles, desks = latest()
    mark = len(journal())
    click(*centre(desks[1]))
    check("a click on a desktop of the strip goes there", any('went to desktop 1' in l for l in journal()[mark:]), journal()[mark:][-4:])
    shot('981-overview-desktop-clicked')
    key('meta_l', 'backspace'); nap(1.5)
    # a middle click closes the window it is on; the overview goes on with the other one
    key('meta_l', 'w'); nap(1.5)
    tiles, desks = latest()
    mark = len(journal())
    click(*centre(tiles[1]), which='middle')
    check("a middle click closes its window and the overview goes on", any('closed tile 1' in l for l in journal()[mark:]) and not any(l.endswith('overview: closed') for l in journal()[mark:]), journal()[mark:][-4:])
    # Delete closes the one it is on
    mark = len(journal())
    key('delete'); nap(1.5)
    check("Delete closes the window it is on", any('closed tile 0' in l for l in journal()[mark:]), journal()[mark:][-4:])
    key('esc'); nap(1)
    # a fresh pair: the cross and dragging a window onto a desktop of the strip
    stop_windows(); start_windows()
    key('meta_l', 'w'); nap(1.5)
    tiles, desks = latest()
    x, y, w, h = tiles[0]
    mark = len(journal())
    click(x + w - 11, y - 11)
    check("the cross of a picture closes its window", any('closed tile 0' in l for l in journal()[mark:]), journal()[mark:][-4:])
    stop_windows(); start_windows()
    key('meta_l', 'w'); nap(1.5)
    tiles, desks = latest()
    mark = len(journal())
    vm.move(*centre(tiles[0])); nap(0.5); button('left', True); nap(0.2)
    dx, dy = centre(desks[2])
    sx, sy = centre(tiles[0])
    for step in range(1, 11):
        vm.move(sx + (dx - sx) * step // 10, sy + (dy - sy) * step // 10); nap(0.05)
    nap(0.5)
    button('left', False); nap(1)
    check("a window dropped on a desktop of the strip goes there", any('moved tile 0 to desktop 2' in l for l in journal()[mark:]), journal()[mark:][-4:])
    key('esc'); nap(1)
    # reduced animation: the overview still opens and leaves
    stop_windows(); start_windows()
    write('[appearance]\\nanimations = false\\n')
    mark = len(journal())
    key('meta_l', 'w'); nap(1.5)
    check("with animations off the overview opens too", any('opened with 2 windows' in l for l in journal()[mark:]), journal()[mark:][-4:])
    key('esc'); nap(1)
    # a corner: the top left corner opens it when it is set to do so
    write('[corners]\\ntop_left = "overview"\\n')
    mark = len(journal())
    vm.move(400, 400); nap(0.8); vm.move(0, 0); nap(1.5)
    check("the top left corner opens the overview", any('overview: opened' in l for l in journal()[mark:]), journal()[mark:][-4:])
    key('esc'); nap(1)
finally:
    button('left', False); button('middle', False)
    stop_windows()
    sh('rm -f ~/.config/zohara/compositor.toml')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("the session still runs, with no panic", errs.strip() == '' and sh('pgrep -nx zohara-session').strip() != '', errs)
