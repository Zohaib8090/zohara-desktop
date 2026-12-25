# session: start-zshell.sh
# Desktops with a chosen number and names: `[desktops] count` (1 to 16) and `names` in the settings file, `dynamic`, the
# overview's plus at the end of the strip, a cross on an empty desktop, and a double click on a name to type it. The
# compositor logs the strip: `overview: opened with N windows on M screens` and `overview: desktop D at x y w h` for each
# desktop (the plus is not one), then `overview: desktop added, N in all` and `overview: desktop D removed, N left`.
# The notice on a change of desktop says its name (`notice desktop NAME` in the events log). A name typed by hand is kept in
# `~/.local/state/zohara/desktops.toml`, and the settings file is never written. Not checked here: the taskbar's buttons
# (only the compositor's log and notices are read), two screens, and a locked screen (it needs a password).
import re
SETTINGS = '~/.config/zohara/compositor.toml'
STATE = '~/.local/state/zohara/desktops.toml'
journal = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a 'overview:' || true").splitlines()
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
DESK = re.compile(r'overview: desktop (\d+) at (-?\d+) (-?\d+) (\d+) (\d+)$')
def write(text):
    # the text goes in as data, so that quotes and newlines need no shell escaping
    sh(f"mkdir -p ~/.config/zohara && cat > {SETTINGS}", text.encode()); nap(3)
def desks():
    # the desktops of the strip in the overview opened last: {index: (x, y, w, h)}
    found = {}
    for l in journal():
        if 'opened with' in l:
            found = {}
        m = DESK.search(l)
        if m:
            found[int(m.group(1))] = tuple(int(m.group(i)) for i in range(2, 6))
    return found
def centre(r):
    return r[0] + r[2] // 2, r[1] + r[3] // 2
def press(x, y, clicks=1):
    # quick clicks: a double click is two presses within the time a second tap waits
    vm.move(x, y); nap(0.3)
    for _ in range(clicks):
        vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': 'left', 'down': True}}]}); nap(0.03)
        vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': 'left', 'down': False}}]}); nap(0.03)
def start_windows(name='DSK'):
    sh(ENV + f" setsid python3 -u win.py {name} > /tmp/wmtest/{name.lower()}.log 2>&1 < /dev/null &")
    nap(2.5)
def stop_windows():
    sh('pkill -f "win[.]py DSK"'); nap(1.5)
try:
    sh('pkill -f "win[.]py DSK"'); nap(1.5)
    sh(f"rm -f {STATE}")
    write('[desktops]\ncount = 6\nnames = ["Mail", "Work"]\n')
    start_windows()
    # the count and the names: Super+Ctrl+Left goes round from the first desktop to the sixth, which says its number
    mark = len(events())
    key('meta_l', 'ctrl', 'left'); nap(3)
    check("Super+Ctrl+Left goes round to the sixth desktop, named by its number", any('notice desktop Desktop 6' in e for e in events()[mark:]), events()[mark:][-3:])
    key('meta_l', '1'); nap(1.5)
    check("Super+1 says the name from the settings", any('notice desktop Mail' in e for e in events()[mark:]), events()[mark:][-3:])
    # the overview has six desktops and a plus at the end of the strip
    key('meta_l', 'w'); nap(1.5)
    d = desks()
    check("the strip has the six desktops", sorted(d) == list(range(6)), sorted(d))
    shot('1040-desktops-six')
    # the plus adds a seventh desktop
    mark = len(journal())
    x, y = centre((d[5][0] + d[5][2] + 8, d[5][1], d[5][2], d[5][3]))
    press(x, y)
    nap(1.5)
    check("the plus adds a desktop", any('desktop added, 7 in all' in l for l in journal()[mark:]), journal()[mark:][-4:])
    # the strip is laid out again with seven desktops: the places are read from a new opening
    key('esc'); nap(1); key('meta_l', 'w'); nap(1.5)
    d = desks()
    check("the strip has seven desktops", sorted(d) == list(range(7)), sorted(d))
    # a double click on a name types a new one; Enter keeps it and the overview stays open
    mark = len(journal())
    press(*centre(d[0]), clicks=2); nap(0.6)
    typ('Home'); key('ret'); nap(1)
    check("the typed name is kept and the overview stays open", not any('went to desktop' in l for l in journal()[mark:]), journal()[mark:][-4:])
    check("the name is kept by hand in the state file, in place of the old one", '"Home"' in sh(f'cat {STATE} 2>/dev/null || true'), sh(f'cat {STATE} 2>/dev/null || true'))
    check("the settings file is not written", sh(f'cat {SETTINGS}').strip() == '[desktops]\ncount = 6\nnames = ["Mail", "Work"]', sh(f'cat {SETTINGS}'))
    # Escape gives a rename up and leaves the overview open
    d = desks()
    mark = len(journal())
    press(*centre(d[1]), clicks=2); nap(0.6)
    typ('zz'); key('esc'); nap(1)
    check("Escape gives the rename up and keeps the overview open", not any('overview: closed' in l or 'went to desktop' in l for l in journal()[mark:]), journal()[mark:][-4:])
    check("and the given up name is not kept", 'zz' not in sh(f'cat {STATE} 2>/dev/null || true'), sh(f'cat {STATE} 2>/dev/null || true'))
    # one tap goes to its desktop by itself, with nothing else happening
    mark = len(journal())
    press(*centre(d[1])); nap(1.5)
    check("one tap on a desktop goes there", any('went to desktop 1' in l for l in journal()[mark:]), journal()[mark:][-4:])
    key('meta_l', '1'); nap(1); key('meta_l', 'w'); nap(1.5)
    key('esc'); nap(1)
    # a cross on an empty desktop removes it (the desktop shown is not empty, so 5 is the empty one)
    key('meta_l', 'w'); nap(1.5)
    d = desks()
    mark = len(journal())
    cross = (d[4][0] + d[4][2] - 6, d[4][1] + 6)
    press(*cross)
    nap(1.5)
    check("a cross on an empty desktop removes it", any('desktop 4 removed' in l for l in journal()[mark:]), journal()[mark:][-4:])
    key('esc'); nap(1)
    # the number in the settings file changes while it runs: the strip has that many
    write('[desktops]\ncount = 2\n')
    key('meta_l', 'w'); nap(1.5)
    check("a count changed in the settings is used while it runs", sorted(desks()) == [0, 1], sorted(desks()))
    key('esc'); nap(1)
    # fewer desktops than the one a window is on, while the last one left is shown: the window comes to the screen
    write('[desktops]\ncount = 4\n')
    key('meta_l', '4'); nap(1.5)
    start_windows('DSKB')
    key('meta_l', '2'); nap(1.5)
    write('[desktops]\ncount = 2\n')
    mark = len(journal())
    key('meta_l', 'w'); nap(1.5)
    check("a window of a removed desktop is on the screen of the last one", any('opened with 1 windows' in l for l in journal()[mark:]), journal()[mark:][-6:])
    key('esc'); nap(1)
    sh('pkill -f "win[.]py DSKB"'); nap(1.5)
    key('meta_l', '1'); nap(1)
    # dynamic: no plus, the empty desktops that are left go, and one empty one is kept at the end
    write('[desktops]\ncount = 4\ndynamic = true\n')
    key('meta_l', 'w'); nap(1.5)
    check("dynamic: one busy desktop and one empty one", sorted(desks()) == [0, 1], sorted(desks()))
    key('esc'); nap(1)
    # a window opened on the empty one: there is another empty one after it at once, without leaving
    key('meta_l', 'ctrl', 'right'); nap(1.5)
    start_windows('DSKC')
    key('meta_l', 'w'); nap(1.5)
    check("dynamic: a window on the last desktop brings a new empty one", sorted(desks()) == [0, 1, 2], sorted(desks()))
    key('esc'); nap(1)
finally:
    stop_windows()
    sh(f'rm -f {SETTINGS} {STATE}')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("the session still runs, with no panic", errs.strip() == '' and sh('pgrep -nx zohara-session').strip() != '', errs)
