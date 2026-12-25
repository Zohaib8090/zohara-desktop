# session: start.sh
# Seeing help: the magnifier (Super+equal makes the screen larger, a click still lands on what is under the pointer,
# Super+0 puts it back), the colour filter (Super+Alt+c: invert, then grey; going round to off again), the ring that finds
# the pointer (Ctrl pressed and let go alone, not Ctrl with a key) and the shaken pointer growing. Each check reads pixels
# of screenshots or the test window's log. Animations are off so that the ring stands still at its final size.
# NOT TESTED here: the magnifier on the lock screen, two screens, scaled screens, a finger through the magnifier,
# screenshots taken while magnified (render.rs `draw`, checked by reading only), the gliding, and the colour filter's
# exact colours (approximate matrices). That the filtered screen rests when nothing changes is not seen here.
import subprocess
from drive import SHOTS

CFG = '~/.config/zohara/compositor.toml'

def diff(a, b, crop=None):
    cut = []
    for n in (a, b):
        path = f'{SHOTS}/{n}.png'
        if crop:
            out = f'{SHOTS}/{n}-cut.png'
            subprocess.run(['magick', path, '-crop', crop, '+repage', out])
            path = out
        cut.append(path)
    r = subprocess.run(['magick', 'compare', '-metric', 'AE', '-fuzz', '4%', *cut, 'null:'], capture_output=True, text=True)
    try:
        return float(r.stderr.strip().split()[0])
    except (ValueError, IndexError):
        return 1e9

def rgb(name, x, y):
    hexa = pixel(name, x, y)
    return tuple(int(hexa[i:i + 2], 16) for i in (0, 2, 4)) if len(hexa) == 6 else (0, 0, 0)

def bright(c):
    return sum(c) / 3

def at_once(name):
    # the ring and the large pointer last about a second: no waiting before the picture
    nap(0.15)
    vm.shot(f'{SHOTS}/{name}.png')

blue = lambda c: c[2] > c[0] + 60

# a point of the plain desktop, away from the test windows and the bar, and the Menu button of window TWO
PLAIN = (1200, 720)
POINTER = (900, 600)
MENU = (158, 159)

try:
    sh(f'mkdir -p ~/.config/zohara && cat > {CFG}', b'[appearance]\nanimations = false\n[accessibility]\nlocate_pointer = true\nshake_pointer = true\n'); nap(3)
    vm.move(1270, 100); nap(1); shot('1130-away')
    vm.move(*POINTER); nap(1); shot('1130-plain')
    base = rgb('1130-plain', *PLAIN)

    # the magnifier: three steps up
    for _ in range(3):
        key('meta_l', 'equal')
    shot('1131-zoomed')
    check("Super+equal makes the screen larger", diff('1130-plain', '1131-zoomed') > 20000, diff('1130-plain', '1131-zoomed'))
    n = len([l for l in log('two') if 'menu visible' in l])
    click(*MENU)
    check("a click while magnified lands on what is under the pointer",
          len([l for l in log('two') if 'menu visible' in l]) > n and last('two', 'menu visible').endswith('True'), log('two')[-4:])
    key('esc')
    vm.move(*POINTER); nap(1)
    key('meta_l', '0')
    shot('1132-back')
    check("Super+0 puts the screen back as it was", diff('1130-plain', '1132-back') < 2000, diff('1130-plain', '1132-back'))

    # the colour filter: Super+Alt+c goes invert, then grey
    key('meta_l', 'alt', 'c'); nap(1)
    shot('1133-invert')
    inv = rgb('1133-invert', *PLAIN)
    check("Super+Alt+c inverts the screen", abs(bright(inv) - (255 - bright(base))) < 30, (base, inv))
    key('meta_l', 'alt', 'c'); nap(1)
    shot('1134-grey')
    grey = rgb('1134-grey', *PLAIN)
    check("the next press makes it grey", max(grey) - min(grey) <= 6, grey)
    for _ in range(4):
        key('meta_l', 'alt', 'c')
    shot('1135-off')
    # also shows that the picture is the right way up: the windows and the bar are where they were
    check("going round to off shows the colours again", diff('1130-plain', '1135-off') < 2000, diff('1130-plain', '1135-off'))

    # the ring that finds the pointer
    ring_at = (POINTER[0], POINTER[1] - 12)
    vm.press('ctrl'); at_once('1136-ring')
    check("Ctrl let go alone draws a blue ring round the pointer", blue(rgb('1136-ring', *ring_at)), rgb('1136-ring', *ring_at))
    nap(2)
    vm.press('ctrl', 'c'); at_once('1137-no-ring')
    check("Ctrl with a key after it draws no ring", not blue(rgb('1137-no-ring', *ring_at)), rgb('1137-no-ring', *ring_at))

    # the shaken pointer: what the pointer covers on empty ground, at rest and just after shaking
    around = '200x200+850+550'
    nap(2)
    usual = diff('1130-plain', '1130-away', around)
    for x in (780, 1020, 780, 1020, 780, 1020, POINTER[0]):
        vm.move(x, POINTER[1]); time.sleep(0.05)
    at_once('1138-shaken')
    large = diff('1138-shaken', '1130-away', around)
    check("a shaken pointer is drawn larger", usual > 20 and large > usual * 3, (usual, large))
    nap(2)
    shot('1139-rested')
    check("and comes back to its size", diff('1130-plain', '1139-rested', around) < 50, diff('1130-plain', '1139-rested', around))

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a -i -E 'panic|colour filter' | tail -3")
    check("no panic, and the filter's shader built", errs.strip() == '', errs)
finally:
    sh(f"rm -f {CFG}; pkill -f 'win[.]py'; true")
