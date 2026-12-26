# session: start-zshell.sh
# env: ZOHARA_ALLOW_CAPTURE=1
# D124: a finger held still is a right click in a listed program only, a ring shows under a finger (on the screen, not in a
# capture), and one double-click time for our title bars and, by the GNOME key, GTK programs. A uinput touchscreen
# (guest/finger.py) and a maximised logging window (guest/pointerlog.py) under the finger at 640,400. 273 is the right
# button.
# NOT TESTED: a real touch screen (finger jitter against 12 points, the feel of the hold, the ring's size and cost), a GTK
# program obeying the double-click key, X11 programs, the screenshot chooser's double tap.
import os, re, subprocess, time
SETTINGS = '~/.config/zohara/compositor.toml'
RT = 'export XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; '
RADIUS = 30   # of the ring, render/touch_marks.rs
said = lambda: sh('cat /tmp/wmtest/ptr.log 2>/dev/null').splitlines()
key_value = lambda: sh(RT + 'gsettings get org.gnome.desktop.peripherals.mouse double-click').strip()
buttons = lambda lines: [l for l in lines if l.startswith('button')]
RIGHT = ['button 273 down', 'button 273 up']

def conf(text):
    sh('mkdir -p ~/.config/zohara && cat > ' + SETTINGS, text.encode()); nap(3)

def touch(*lines, wait=1.5):
    """Writes the lines to the touchscreen at once, and returns what the window was sent meanwhile."""
    mark = len(said())
    sh('cat > /tmp/finger.fifo', ''.join(line + '\n' for line in lines).encode()); nap(wait)
    return said()[mark:]

def title():
    """The box of the terminal's title bar, in the active frame's colour, or None."""
    vm.move(1275, 795); nap(0.9); shot('150-title')
    # without the bar at the bottom, whatever its colour
    r = subprocess.run(['magick', f'{SHOTS}/150-title.png', '-crop', '1280x740+0+0', '+repage', '-fill', 'black', '+opaque', '#26283A', '-fill', 'white', '-opaque', '#26283A', '-bordercolor', 'black', '-border', '1', '-format', '%@', 'info:'], capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+)', r.stdout)
    if not m or int(m.group(1)) == 0:
        return None
    w, h, x, y = (int(v) for v in m.groups())
    return (x - 1, y - 1, w, h)

def two_clicks(x, y):
    vm.move(x, y); nap(0.3)
    vm.click(x, y); time.sleep(0.5); vm.click(x, y); nap(2)

try:
    sh(f'rm -f {SETTINGS} ~/.config/zohara/desktop.toml ~/.local/state/zohara/double-click.shell; ' + RT + 'gsettings reset org.gnome.desktop.peripherals.mouse double-click')
    nap(1.5)

    # the title bar: two clicks 800 ms apart are two clicks as it is, and one double click with 1200 ms
    sh(ENV + " setsid foot --title=FRAMED -- sh -c 'sleep 600' > foot.log 2>&1 < /dev/null &"); nap(4)
    b = title()
    check("the terminal has our title bar", b is not None and b[2] < 1280, b)
    x, y = b[0] + 60, b[1] + b[3] // 2
    two_clicks(x, y)
    check("unset, two slow clicks do not maximise", title() == b, (b, title()))
    conf('[mouse]\ndouble_click_ms = 1200\n')
    check("the shell sets the GNOME key", wait_for(lambda: key_value() == '1200', 10), key_value())
    two_clicks(x, y)
    full = title()
    check("with 1200 ms the same two clicks maximise", full is not None and full[:3] == (0, 0, 1280), full)
    conf('')
    check("removed, the key is reset", wait_for(lambda: key_value() == '400', 10), key_value())
    sh('pkill -x foot'); nap(2)

    sh(ENV + ' setsid python3 -u pointerlog.py > ptr.log 2>&1 < /dev/null &')
    check("the logging window is up", wait_for(lambda: 'drawn' in ' '.join(said()), 20), said())
    nap(2)

    got = touch('hold 640 400') + touch('up')
    check("not listed: a held finger is only a touch", got == ['touch down', 'touch up'], got)
    conf('[touchscreen]\nhold_right_click = ["zohara.pointerlog"]\n')
    got = touch('hold 640 400') + touch('up')
    check("listed: held for a second it is a right click, after the touch is cancelled", buttons(got) == RIGHT and 'touch cancel' in got and got.index('touch cancel') < got.index(RIGHT[0]) and 'touch up' not in got, got)
    got = touch('tap 640 400')
    check("a tap is still a tap", buttons(got) == [] and 'touch up' in got, got)
    got = touch('tap 3 400')
    check("a tap at a screen's edge, held back and then given to the program, gives no click later", buttons(got) == [] and 'touch up' in got, got)
    got = touch('hold 640 400', 'move 670 400') + touch('up')
    check("a finger that moves more than 12 points gives no click", buttons(got) == [], got)
    got = touch('hold 640 400', 'd1 800 400') + touch('u1', 'up')
    check("nor does one with a second finger down", buttons(got) == [], got)

    # the ring: on the screen while held, never in a capture
    at = (640, 400 - RADIUS)
    conf('[touchscreen]\nshow_touches = false\n')
    vm.move(1275, 795)
    touch('hold 640 400'); shot('150-off'); touch('up')
    conf('[touchscreen]\nshow_touches = true\n')
    vm.move(1275, 795)
    touch('hold 640 400'); shot('150-on')
    sh(ENV + ' rm -f /tmp/wmtest/capture.png; grim /tmp/wmtest/capture.png')
    fetch('cat /tmp/wmtest/capture.png', '150-capture.png')
    touch('up'); shot('150-lifted')
    check("a ring shows under the finger", pixel('150-on', *at) != pixel('150-off', *at), (pixel('150-on', *at), pixel('150-off', *at)))
    check("a capture does not have it", pixel('150-capture', *at) == pixel('150-off', *at), (pixel('150-capture', *at), pixel('150-off', *at)))
    check("and it goes with the finger", pixel('150-lifted', *at) == pixel('150-off', *at), pixel('150-lifted', *at))

    check("no panic", sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3").strip() == '')
finally:
    sh(f'rm -f {SETTINGS}; pkill -x foot; pkill -f "[p]ointerlog.py"')
