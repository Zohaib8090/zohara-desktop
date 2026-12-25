# session: start3.sh
# A program that leaves its frame to us (the terminal `foot`) gets a title bar, a border and three buttons, each sized
# by the preset; programs that draw their own keep theirs. Measured from the screen.
import os, re
preset = '~/.config/zohara/desktop.toml'
ACTIVE, BORDER, LIGHT = '#26283A', '#464A68', '#E8EAF0'
def find(name, colour=ACTIVE):
    # the box around every pixel of this colour: (x, y, width, height), or None
    r = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-fill', 'black', '+opaque', colour, '-fill', 'white', '-opaque', colour, '-bordercolor', 'black', '-border', '1', '-format', '%@', 'info:'], capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+)', r.stdout)
    if not m or int(m.group(1)) == 0 or int(m.group(2)) == 0: return None
    w, h, x, y = (int(v) for v in m.groups()); return None if w >= 1282 else (x - 1, y - 1, w, h)
def bar(name, colour=ACTIVE):
    vm.move(1275, 795); nap(0.9); shot(name); return find(name, colour)
feet = lambda: sh('pgrep -cx foot').strip()
def open_foot():
    sh(ENV + " rm -f /tmp/wmtest/typed; setsid foot --title=FRAMED -- sh -c 'cat >> /tmp/wmtest/typed' > foot.log 2>&1 < /dev/null &"); nap(4)
def write(text):
    sh(f"mkdir -p ~/.config/zohara; printf '{text}' > {preset}"); nap(2.5)
sh(f'rm -f {preset}')
try:
    check("programs with their own title bar get none from us", bar('280-gtk') is None, find('280-gtk'))
    key('meta_l', 'm'); key('meta_l', 'm'); open_foot()
    b = bar('281-framed'); check("the terminal gets a title bar 32 high", b is not None and b[3] == 32 and b[2] > 200, (b, sh('cat /tmp/wmtest/foot.log | tail -3')))
    x, y, w, h = b
    typ('hello'); key('ret'); check("and the keyboard", 'hello' in sh('cat /tmp/wmtest/typed'), sh('cat /tmp/wmtest/typed'))
    drag(x + 60, y + 16, x + 260, y + 166); m = bar('282-moved')
    check("its title bar moves it", m is not None and abs(m[0] - x - 200) <= 8 and abs(m[1] - y - 150) <= 8, (b, m))
    x, y, w, h = m
    drag(x + w + 1, y + 120, x + w + 101, y + 120); r = bar('283-wider')
    check("its right edge makes it wider", r is not None and 80 <= r[2] - w <= 110 and r[:2] == (x, y), (m, r))
    x, y, w, h = r
    nap(0.8); vm.click(x + 60, y + 16, double=True); nap(1.5); full = bar('284-double')
    check("a double click on the title maximises", full is not None and full[:3] == (0, 0, 1280), full)
    nap(0.8); vm.click(60, 16, double=True); nap(1.5); back = bar('285-again')
    check("and again restores", back == (x, y, w, h), (back, r))
    close_at = lambda b: (b[0] + b[2] - 8 - 10, b[1] + b[3] // 2)
    cx, cy = close_at((x, y, w, h)); click(cx - 28, cy); nap(1); full = bar('286-max-button')
    check("the maximise button maximises", full is not None and full[:3] == (0, 0, 1280), full)
    cx2, cy2 = close_at(full); click(cx2 - 28, cy2); nap(1); back = bar('287-restore-button')
    check("and restores", back == (x, y, w, h), (back, r))
    click(cx - 56, cy); nap(1); check("the minimise button hides the window", bar('288-min') is None, find('288-min'))
    click(640, 760); nap(1); back = bar('289-back'); check("and it comes back", back == (x, y, w, h), back)
    # sizes of their own, and the other side
    write('[windows]\\nbuttons = "left"\\n[ui.titlebar]\\nheight = 48\\ntext = 20\\n[ui.buttons]\\nsize = 32\\nspacing = 12\\n[ui.border]\\nwidth = 8\\n')
    big = bar('290-big'); check("the preset sizes the title bar at once", big is not None and big[3] == 48 and big[2] == w, (big, sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep sizes | tail -2')))
    x, y, w, h = big
    check("and the border", pixel('290-big', x - 4, y + 100) == BORDER[1:] and pixel('290-big', x - 10, y + 100) != BORDER[1:], (pixel('290-big', x - 4, y + 100), pixel('290-big', x - 10, y + 100)))
    click(x + 12 + 32 + 12 + 32 + 12 + 16, y + 24); nap(1); full = bar('291-left-max')
    check("buttons at the left work there, at their new size", full is not None and full[:3] == (0, 0, 1280) and full[3] == 48, full)
    click(12 + 32 + 12 + 32 + 12 + 16, 24); nap(1)
    click(x + 12 + 16, y + 24); nap(1.5); check("the close button closes", feet() == '0' and bar('292-closed') is None, (feet(), find('292-closed')))
    write('[look]\\nmode = "light"\\n')
    open_foot(); b = bar('293-light', LIGHT); check("the light look has a light bar", b is not None and b[3] == 32, b)
    x, y, w, h = b
    finger(f'hold {x + 60} {y + 16}', f'move {x + 120} {y + 66}', f'move {x + 220} {y + 116}', 'up'); m = bar('294-finger', LIGHT)
    check("a finger moves it by its title bar", m is not None and m[0] - x >= 120 and m[1] - y >= 70, (b, m))
    x, y, w, h = m
    finger(f'tap {x + w - 18} {y + 16}'); nap(1.5); check("and a tap closes it", feet() == '0', feet())
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3"); check("no panic", errs.strip() == '', errs)
finally:
    sh(f'rm -f {preset}; pkill -x foot')
