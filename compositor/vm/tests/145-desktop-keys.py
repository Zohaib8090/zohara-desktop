# session: start.sh
# Desktops by key, by dragging and by a window carried to the edge (D119). Super+Ctrl+D makes a desktop and goes to it;
# Super+Ctrl+F4 closes the one shown and its windows go to the one on the left; a desktop dragged in the overview's strip
# takes the place of the one it is let go on; with `[windows] drag_to_desktop` a dragged window held at a side edge goes
# to the next desktop with it. What is on a desktop is counted by opening the overview there ("opened with N windows").
# Positions are for a 1280 by 800 screen at scale 1. NOT TESTED: a finger, two screens, Escape or the lock during the
# wait, dynamic desktops, dialogs carried with their window.
import re
SETTINGS = '~/.config/zohara/compositor.toml'
STATE = '~/.local/state/zohara/desktops.toml'
def write(text):
    sh(f"rm -f {STATE}; mkdir -p ~/.config/zohara; printf '{text}' > {SETTINGS}"); nap(3)
def journal():
    return sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -aE 'overview:|desktops:' || true").splitlines()
def said(mark, what):
    return any(what in l for l in journal()[mark:])
def here():
    # how many windows the desktop shown has: the overview says so as it opens, and is left again
    mark = len(journal())
    key('meta_l', 'w'); nap(1.5)
    found = [int(m.group(1)) for l in journal()[mark:] for m in [re.search(r'opened with (\d+) windows', l)] if m]
    key('esc'); nap(1)
    return found[-1] if found else 0
DESK = re.compile(r'overview: desktop (\d+) at (-?\d+) (-?\d+) (\d+) (\d+)$')
def strip():
    out = {}
    for l in journal():
        m = DESK.search(l)
        if m:
            x, y, w, h = (int(m.group(i)) for i in range(2, 6))
            out[int(m.group(1))] = (x + w // 2, y + h // 2)
    return out
def kdown(code, down):
    vm.qmp('input-send-event', {'events': [{'type': 'key', 'data': {'down': down, 'key': {'type': 'qcode', 'data': code}}}]}); nap(0.3)
def carry(wait):
    # the window in use, snapped to the left half so that its place is known, is dragged by Super to the right edge
    vm.move(320, 400); nap(0.3)
    kdown('meta_l', True); button(True); nap(0.3)
    for x in (500, 800, 1000, 1279):
        vm.move(x, 400); nap(0.05)
    nap(wait)
try:
    # --- the keys
    write('[desktops]\\ncount = 1\\n')
    check("one desktop with the two test windows", here() == 2, journal()[-4:])
    key('meta_l', 'ctrl', 'd'); nap(1.5)
    check("Super+Ctrl+D goes to a new desktop, which is empty", not state('one').get('active') and not state('two').get('active') and here() == 0, (state('one'), state('two')))
    sh(ENV + " setsid python3 -u win.py THREE > three.log 2>&1 < /dev/null &"); nap(3)
    check("a third window is started on it", here() == 1, journal()[-4:])
    mark = len(journal())
    key('meta_l', 'ctrl', 'f4'); nap(1.5)
    check("Super+Ctrl+F4 closes it", said(mark, 'desktops: closed 1, 1 left'), journal()[mark:][-4:])
    check("all three windows are alive and on the desktop left", here() == 3 and not last('three', 'closed'), (journal()[-4:], log('three')[-3:]))
    check("the window that was in use keeps the keyboard", state('three').get('active'), state('three'))
    sh('pkill -f "win[.]py THREE"'); nap(1.5)

    # --- a desktop dragged in the strip
    write('[desktops]\\ncount = 4\\n')
    mark = len(journal())
    key('meta_l', 'w'); nap(1.5)
    places = strip()
    drag(*places[0], *places[2])
    check("a desktop dragged onto another takes its place", said(mark, 'overview: desktop moved 0 to 2'), journal()[mark:][-4:])
    key('esc'); nap(1)
    check("its windows are still shown, now as the third desktop", here() == 2, journal()[-4:])
    key('meta_l', '1'); nap(1.5)
    check("the first desktop is the old second one, empty", here() == 0, journal()[-4:])
    key('meta_l', '3'); nap(1.5)
    check("and the third has them", here() == 2, journal()[-4:])
    key('meta_l', '1'); nap(1.5)

    # --- a window carried over the edge
    write('[desktops]\\ncount = 4\\n[windows]\\ndrag_to_desktop = true\\n')
    key('meta_l', '3'); nap(1.5)
    key('meta_l', 'left'); nap(1.5)
    mark = len(journal())
    carry(1.5)
    check("held at the right edge the desktop changes with the window", said(mark, 'desktops: window carried to 3'), journal()[mark:][-4:])
    vm.move(640, 400); nap(0.3); button(False); kdown('meta_l', False); nap(1.5)
    check("let go in the middle it is there", here() == 1, journal()[-4:])
    key('meta_l', 'backspace'); nap(1.5)
    check("and no longer on the desktop it came from", here() == 1, journal()[-4:])
    key('meta_l', 'backspace'); nap(1.5)

    # --- let go at once: it snaps, and the desktop stays. From the fourth desktop the left edge has a neighbour
    key('meta_l', 'right'); nap(1.5)
    mark = len(journal())
    vm.move(960, 400); nap(0.3)
    kdown('meta_l', True); button(True); nap(0.3)
    for x in (700, 400, 200, 0):
        vm.move(x, 400)
    button(False); kdown('meta_l', False); nap(1.5)
    check("let go at once at the edge the desktop does not change", not said(mark, 'desktops: window carried') and here() == 1, journal()[mark:][-4:])
    shot('1450-snapped')
    check("and the window takes that half", pixel('1450-snapped', 960, 400) == '1A1C24' and pixel('1450-snapped', 100, 400) != '1A1C24', (pixel('1450-snapped', 960, 400), pixel('1450-snapped', 100, 400)))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    button(False); kdown('meta_l', False)
    sh(f'pkill -f "win[.]py THREE"; rm -f {SETTINGS} {STATE}')
