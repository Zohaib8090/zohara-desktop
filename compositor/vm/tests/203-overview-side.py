# session: start.sh
# The overview's strip stands down the left, the windows beside it, and a window carried to a desktop is small on the way.
# The setting `[desktops] overview_strip = "top"` puts the strip along the top again. The places come from the journal;
# 983-carried.png shows the carried window.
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
    key('meta_l', 'w'); nap(1.5)
    tiles, desks = latest()
    check("the overview opens with two windows and four desktops", len(tiles) == 2 and len(desks) == 4, (tiles, desks))
    check("the desktops stand one under another", len({d[0] for d in desks.values()}) == 1 and len({d[1] for d in desks.values()}) == 4, desks)
    check("the windows are to the right of them", min(t[0] for t in tiles.values()) >= desks[0][0] + desks[0][2], (tiles, desks))
    shot('982-strip-side')
    # carry the first picture towards the third desktop and look on the way
    x, y = centre(tiles[0])
    tx, ty = centre(desks[2])
    vm.move(x, y); nap(0.5); button('left', True)
    for i in range(1, 9):
        vm.move(x + (tx - x) * i // 8, y + (ty - y) * i // 8); nap(0.05)
    nap(1)
    shot('983-carried')
    mark = len(journal())
    button('left', False); nap(1.5)
    check("dropping it on a desktop sends it there", any('moved tile 0 to desktop 2' in l for l in journal()[mark:]), journal()[mark:][-4:])
    key('esc'); nap(1)
    write('[desktops]\noverview_strip = "top"\n')
    key('meta_l', 'w'); nap(1.5)
    tiles, desks = latest()
    check("the setting puts the desktops along the top", len({d[1] for d in desks.values()}) == 1, desks)
    key('esc'); nap(1)
finally:
    sh(f"rm -f {SETTINGS}")
    stop_windows()
