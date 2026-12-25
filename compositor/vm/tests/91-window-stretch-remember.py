# session: start3.sh
# Windows, part 3: a normal window is stretched to the height of its screen by a middle click on its maximise button
# (the compositor logs `stretch: Vertical WxH`), or to its width by a right click (`stretch: Horizontal WxH`) or the
# shortcuts Super+Alt+Up and Super+Alt+Right; asked again, it goes back to its old size, exactly. With
# `[windows] remember = true`, a program's window that closes stretched opens at that size and place next time (the
# compositor logs `remembered: placed at X,Y WxH`, and the file is ~/.local/state/zohara/windows.toml), and a second
# window of the same program is not put exactly over the first. The framed terminal `foot` (app id foot) is used,
# as in test 28.
import os, re
SETTINGS = '~/.config/zohara/compositor.toml'
STATE = '~/.local/state/zohara/windows.toml'
ACTIVE = '#26283A'
def find(name, colour=ACTIVE):
    # the box around every pixel of this colour: (x, y, width, height), or None
    r = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-fill', 'black', '+opaque', colour, '-fill', 'white', '-opaque', colour, '-bordercolor', 'black', '-border', '1', '-format', '%@', 'info:'], capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+)', r.stdout)
    if not m or int(m.group(1)) == 0 or int(m.group(2)) == 0: return None
    w, h, x, y = (int(v) for v in m.groups()); return None if w >= 1282 else (x - 1, y - 1, w, h)
def bar(name, colour=ACTIVE):
    vm.move(1275, 795); nap(0.9); shot(name); return find(name, colour)
def press(x, y, which):
    # the harness's click sends the left button only; this sends the one named (middle, right)
    vm.move(x, y); nap(0.5)
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': which, 'down': True}}]}); nap(0.2)
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': which, 'down': False}}]}); nap(1)
journal = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a -e 'stretch:' -e 'remembered: placed' || true")
lines = lambda tag: [l.split(tag, 1)[1].strip() for l in journal().splitlines() if tag in l]
def open_foot(title):
    sh(ENV + f" setsid foot --title={title} -- sh -c 'sleep 600' > foot-{title}.log 2>&1 < /dev/null &"); nap(4)
def write(text):
    sh(f"mkdir -p ~/.config/zohara; printf '{text}' > {SETTINGS}"); nap(3)
try:
    sh('pkill -x foot; true'); nap(1.5)
    write('[windows]\\nremember = true\\n')
    sh(f'rm -f {STATE}')
    # 1. a middle click on the maximise button stretches the window up and down; another middle click gives it back
    open_foot('STRETCH'); b = bar('910-foot')
    check("the terminal gets a title bar", b is not None and b[3] == 32, b)
    x, y, w, h = b
    mx, my = x + w - 18 - 28, y + h // 2
    press(mx, my, 'middle'); nap(2); s = bar('911-stretched-up')
    v = lines('stretch: Vertical ')
    check("a middle click stretches it to the height of the screen", v and int(v[-1].split('x')[1]) > 600 and s is not None and s[1] < y, (v, b, s))
    press(s[0] + s[2] - 46, s[1] + s[3] // 2, 'middle'); nap(2); back = bar('912-back')
    check("another middle click gives back the old size and place", back == b, (back, b))
    # 2. a right click stretches it across; the shortcut Super+Alt+Up stretches it up and down
    press(mx, my, 'right'); nap(2); r = bar('913-across')
    hz = lines('stretch: Horizontal ')
    check("a right click stretches it to the width of the screen", hz and int(hz[-1].split('x')[0]) >= 1200, (hz, r))
    key('meta_l', 'alt', 'up'); nap(2); v2 = lines('stretch: Vertical ')
    check("Super+Alt+Up stretches it up and down, from across", len(v2) >= 2 and int(v2[-1].split('x')[1]) > 600, v2)
    up = bar('913-up'); check("and the width is the old one again", up is not None and abs(up[2] - w) <= 2, (up, b))
    key('meta_l', 'alt', 'up'); nap(2); back = bar('914-back-again')
    check("and Super+Alt+Up again gives back the old size", back == b, (back, b))
    # 3. with remember on, a window closed stretched opens stretched next time, and a second window is not put over it
    key('meta_l', 'alt', 'up'); nap(2)
    closed = bar('914-closing')
    sh('pkill -x foot'); nap(3)
    check("the closed window is in the file under its app id", 'app_id = "foot"' in sh(f'cat {STATE} 2>/dev/null'), sh(f'cat {STATE} 2>/dev/null'))
    open_foot('REMEMBERED'); p1 = lines('remembered: placed at')
    check("the next window of the program opens at the size it closed at", p1 and int(p1[-1].split()[-1].split('x')[1]) > 600, p1)
    again = bar('915-again'); check("and at the place it closed at", again == closed, (again, closed))
    open_foot('SECOND'); p2 = lines('remembered: placed at')
    # each reads "X,Y WxH"
    check("a second window of the program is not put exactly over the first", len(p2) >= 2 and p2[-1].split()[0] != p2[-2].split()[0], p2[-2:])
    bar('915-two-windows')
finally:
    sh('pkill -x foot; true')
    sh(f'rm -f {STATE}')
    write('')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3")
check("no panic", errs.strip() == '', errs)
