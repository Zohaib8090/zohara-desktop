# session: start.sh
# Gestures (D89): three and four finger touchpad swipes (the desktops follow the fingers and spring back or go on, the
# overview opens and closes), pinches, holds and unbound swipes reaching the program, swipes in from a touchscreen's
# edges, [gestures] settings and the lock. The touchpad is a uinput device in the VM (guest/pads.py), so libinput makes
# the events. Which desktop is shown is read from the overview's log (desktop 1 has the two windows, the others none).
# The distances are millimetres of finger and depend on libinput's speeding up: a swipe that lands on the wrong side of
# "half way" fails a check, it cannot pass one.
# NOT TESTED: a real touchpad and touchscreen, two screens (shared edges are a unit test), unplugging a screen or removing
# a desktop mid-swipe, a window drag or an open menu at the start, and that the start menu and notification list really
# open from their edges (only that the compositor chose the edge: this session has no shell).
import subprocess
SETTINGS = '~/.config/zohara/compositor.toml'
journal = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -aE 'gesture|overview:' || true").splitlines()
program = lambda: sh('cat /tmp/wmtest/gestures.log 2>/dev/null').splitlines()

def conf(text):
    sh('mkdir -p ~/.config/zohara && cat > ' + SETTINGS, text.encode()); nap(3)

def pad(line, wait=1.5):
    sh(f"echo '{line}' > /tmp/pad.fifo"); nap(wait)

def since(mark, word):
    return [l for l in journal()[mark:] if word in l]

def here():
    """How many windows the desktop shown has, asked through the overview."""
    mark = len(journal())
    key('meta_l', 'w'); nap(1)
    found = since(mark, 'opened with')
    key('esc'); nap(1)
    return int(found[-1].split('opened with ')[1].split()[0]) if found else -1

def apart(a, b):
    r = subprocess.run(['magick', 'compare', '-metric', 'AE', '-fuzz', '4%', f'{SHOTS}/{a}.png', f'{SHOTS}/{b}.png', 'null:'], capture_output=True, text=True)
    return float((r.stderr.split() or ['1e9'])[0])

try:
    sh(f'rm -f {SETTINGS} /tmp/pad.fifo'); nap(1.5)
    sh('sudo sh -c "setsid python3 /tmp/wmtest/pads.py /tmp/pad.fifo >/tmp/wmtest/pad.log 2>&1 </dev/null &"')
    check("the virtual touchpad started", wait_for(lambda: 'ok' in sh('test -p /tmp/pad.fifo && echo ok')), sh('cat /tmp/wmtest/pad.log'))
    nap(2)
    vm.move(640, 400); nap(1)
    check("desktop 1 has both windows", here() == 2, journal()[-4:])
    vm.move(640, 400); nap(1); shot('1100-rest')

    # held part of the way: the desktop has moved; lifted after a rest it springs back
    mark = len(journal())
    pad('start 3', 0.3); pad('by -8 0 300'); shot('1101-held')
    check("the desktop follows the fingers", apart('1100-rest', '1101-held') > 20000, (apart('1100-rest', '1101-held'), journal()[mark:]))
    pad('lift')
    shot('1102-back')
    check("and springs back", since(mark, 'spring back') and apart('1100-rest', '1102-back') < 3000 and here() == 2, (journal()[mark:], apart('1100-rest', '1102-back')))

    mark = len(journal())
    pad('swipe 3 -45 0 150')
    check("a quick swipe left goes to desktop 2", since(mark, 'gesture: desktop 1') and here() == 0, journal()[mark:])
    mark = len(journal())
    pad('swipe 4 45 0 150')
    check("four fingers bring desktop 1 back", since(mark, 'gesture: desktop 0') and here() == 2, journal()[mark:])
    mark = len(journal())
    pad('swipe 3 45 0 150')
    check("nothing goes past the first desktop", since(mark, 'spring back') and not since(mark, 'gesture: desktop') and here() == 2, journal()[mark:])

    mark = len(journal())
    pad('start 3', 0.3); pad('by -8 0 300'); key('shift'); pad('by -30 0 150', 0.5); pad('lift')
    check("a key ends the swipe and the rest of it does nothing", since(mark, 'spring back') and not since(mark, 'gesture: desktop') and here() == 2, journal()[mark:])

    mark = len(journal())
    pad('swipe 3 0 -40 200')
    check("three fingers up open the overview", since(mark, 'gesture: overview open') and since(mark, 'opened with 2') and not since(mark, 'overview: closed'), journal()[mark:])
    mark = len(journal())
    pad('swipe 3 0 40 200')
    check("and down closes it", since(mark, 'gesture: overview closed') and since(mark, 'overview: closed'), journal()[mark:])
    vm.move(640, 400); nap(1)
    pad('swipe 3 0 40 200'); shot('1103-desktop')
    check("down again shows the desktop", apart('1100-rest', '1103-desktop') > 100000, apart('1100-rest', '1103-desktop'))
    pad('swipe 3 0 40 200'); shot('1104-windows')
    check("and once more brings the windows back", apart('1100-rest', '1104-windows') < 20000, apart('1100-rest', '1104-windows'))

    # reduced animation: nothing follows, the change comes at the end
    conf('[appearance]\nanimations = false\n')
    vm.move(640, 400); nap(1); shot('1105-rest')
    mark = len(journal())
    pad('start 3', 0.3); pad('by -30 0 200'); shot('1105-held')
    check("without animations nothing follows", apart('1105-rest', '1105-held') < 3000, apart('1105-rest', '1105-held'))
    pad('lift')
    check("and the desktop changes when the fingers lift", here() == 0, journal()[mark:])
    pad('swipe 3 30 0 200')
    conf('[gestures]\nswipe_3_up = "rm -rf"\nedge_bottom = "overview"\nedge_left = "show-desktop"\n')
    check("a bad value is left out and named", since(0, 'gestures.swipe_3_up left out'), journal()[-5:])

    # a maximised program that writes what it is sent: it reaches the screen's left edge
    sh(ENV + ' setsid python3 -u gesturelog.py > gestures.log 2>&1 < /dev/null &'); nap(3)
    vm.move(600, 400); nap(1)
    mark = len(program())
    pad('pinch 300')
    check("a pinch reaches the program", any(l.startswith('pinch begin 2') for l in program()[mark:]), program()[mark:])
    pad('hold 3 900')
    check("a hold reaches the program", any(l.startswith('hold begin 3') for l in program()[mark:]), program()[mark:])
    mark = len(program())
    pad('start 3', 0.3); pad('by -8 0 400'); pad('lift')
    check("a swipe of ours does not", not any(l.startswith('swipe') for l in program()[mark:]), program()[mark:])

    mark = len(program())
    finger('tap 3 400')
    check("a tap at the edge is the program's", program()[mark:] == ['touch down', 'touch up'], program()[mark:])
    mark = len(program())
    finger('drag 3 300 3 500 8')
    check("so is a drag along it", 'touch down' in program()[mark:] and 'touch up' in program()[mark:], program()[mark:])
    mark = len(program())
    finger('hold 3 400'); nap(1); shot('1106-held'); finger('up')
    check("a finger resting there reaches the program after a moment", program()[mark:] == ['touch down', 'touch up'], program()[mark:])
    mark, ours = len(program()), len(journal())
    finger('flick 400 798 400 600 10')
    check("a swipe up from the bottom edge does its action", since(ours, 'gesture: edge Bottom') and since(ours, 'overview: opened'), journal()[ours:])
    check("and the program hears nothing of it", program()[mark:] == [], program()[mark:])
    key('esc'); nap(1)
    mark, ours = len(program()), len(journal())
    finger('flick 1277 400 1100 400 10')
    check("a swipe in from the right edge does its default, and the program hears nothing", since(ours, 'gesture: edge Right') and program()[mark:] == [], (program()[mark:], journal()[ours:]))
    # a bottom corner: the way the finger goes says which edge it is
    ours = len(journal())
    finger('flick 2 798 8 600 10')
    check("up from the bottom left corner is the bottom edge's", since(ours, 'gesture: edge Bottom') and not since(ours, 'gesture: edge Left'), journal()[ours:])
    key('esc'); nap(1)
    ours = len(journal())
    finger('flick 2 798 200 792 10')
    check("and sideways from it is the left edge's", since(ours, 'gesture: edge Left'), journal()[ours:])
    # the windows that show-desktop took away come back
    pad('swipe 3 0 40 200')
    # the bar of this session is along the top: only that nothing is taken can be seen there
    ours = len(journal())
    finger('flick 640 2 640 300 10')
    check("the top edge does nothing by default", not since(ours, 'gesture: edge'), journal()[ours:])

    conf('[gestures]\nswipe_3_left_right = "none"\nswipe_3_up = "none"\nswipe_3_down = "none"\n')
    vm.move(600, 400); nap(1)
    mark = len(program())
    pad('swipe 3 -20 0 200')
    check("with nothing bound the swipe is the program's", 'swipe begin 3' in program()[mark:] and 'swipe end' in program()[mark:], program()[mark:])
    conf('')

    key('meta_l', 'l'); nap(5)
    locked = sh('cat /run/user/1000/zohara-locked-wayland-* 2>/dev/null').strip()
    check("the screen is locked", locked == 'on', locked)
    mark = len(journal())
    pad('swipe 3 -45 0 150'); pad('swipe 3 0 -40 200'); finger('flick 400 798 400 600 10')
    check("no gesture does anything while locked", not since(mark, 'gesture:') and not since(mark, 'overview: opened'), journal()[mark:])
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    sh('echo quit > /tmp/pad.fifo 2>/dev/null & sleep 1; sudo pkill -f "pads[.]py"; pkill -f "gesturelog[.]py"; sudo rm -f /tmp/pad.fifo; rm -f ' + SETTINGS)
