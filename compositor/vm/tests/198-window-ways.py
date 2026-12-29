# session: start-zshell.sh
# env: ZOHARA_ANIMATION_MS=6000
# `[appearance]` open_animation, close_animation and minimise_animation: a third window is opened and closed, and TWO goes to
# its taskbar button and back. The time is 6 s, so that a picture taken soon after the start catches a window beside its place:
# up to 42 points to the side it comes from. What is measured is the left edge of what changed on the screen, against the
# window at rest.
# NOT TESTED: smoothness, a real screen, menus and pop-ups (the same drawing), two screens.
import re
import subprocess

from drive import ENV, SHOTS, check, key, nap, sh, shot, state, vm, wait_for

CFG = '~/.config/zohara/compositor.toml'


def conf(text):
    sh(f'mkdir -p ~/.config/zohara && cat > {CFG}', f'[appearance]\n{text}\n'.encode()); nap(2.5)


def box(a, b):
    """Where two pictures differ above the bar: left, top, right, bottom."""
    r = subprocess.run(['magick', f'{SHOTS}/{a}.png', f'{SHOTS}/{b}.png', '-compose', 'difference', '-composite', '-crop',
                        '1280x740+0+0', '+repage', '-colorspace', 'gray', '-threshold', '3%', '-format', '%@ %[fx:mean]', 'info:'],
                       capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+) (\S+)', r.stdout)
    if not m or float(m.group(5)) == 0:
        return None
    w, h, x, y = map(int, m.groups()[:4])
    return x, y, x + w, y + h


small = lambda b: b is None or (b[2] - b[0] < 6 or b[3] - b[1] < 6)


def third(way, close, name):
    """The window as it opens, at rest, and as it closes: each against the screen without it."""
    conf(f'open_animation = "{way}"\nclose_animation = "{close}"')
    shot(f'{name}-none')
    sh(ENV + ' rm -f three.log; setsid python3 -u win.py THREE > three.log 2>&1 < /dev/null &')
    wait_for(lambda: state('three').get('w'), 15, 0.1)
    shot(f'{name}-early'); nap(6.5); shot(f'{name}-rest')
    key('alt', 'f4'); shot(f'{name}-closing'); nap(6.5); shot(f'{name}-gone')
    return [box(f'{name}-none', f'{name}-{part}') for part in ('early', 'rest', 'closing', 'gone')]


try:
    nap(7); vm.move(1000, 745); nap(1)
    conf('minimise_animation = "none"')
    shot('1963-rest'); key('meta_l', 'm'); shot('1963-leaving'); nap(6.5); shot('1963-gone')
    # by size: the text cursor of a window blinks
    check('a window can go to the taskbar at once', small(box('1963-leaving', '1963-gone')) and not small(box('1963-rest', '1963-gone')),
          (box('1963-leaving', '1963-gone'), box('1963-rest', '1963-gone')))
    key('alt', 'tab'); shot('1963-back')
    check('and come back at once', small(box('1963-back', '1963-rest')), box('1963-back', '1963-rest'))

    # on an empty screen from here on
    sh("pkill -f '[w]in.py'"); nap(7)
    for way, close, name in [('from-left', 'from-right', '1960'), ('drop', 'fade', '1961'), ('none', 'none', '1962')]:
        early, rest, closing, gone = seen = third(way, close, name)
        check(f'{way}: the window opens and closes', rest is not None and gone is None, seen)
        if not rest or not early:
            continue
        # a fading edge or shadow is seen a few points short of its end
        near = lambda a, b: abs(a - b) < 5
        if way == 'from-left':
            check('one from the left is left of its place at first', early[2] < rest[2] - 6 and near(early[3], rest[3]), seen)
            check('and goes to the right when it closes so', closing and closing[0] > rest[0] + 6 and near(closing[3], rest[3]), seen)
        elif way == 'drop':
            check('one from above is above its place at first', early[3] < rest[3] - 4 and near(early[2], rest[2]), seen)
            check('one that only fades stays in its place', closing and all(near(a, b) for a, b in zip(closing, rest)), seen)
        else:
            check('without movement it is there at once', all(near(a, b) for a, b in zip(early, rest)), seen)
            check('and gone at once', closing is None, seen)
finally:
    sh(f'rm -f {CFG}'); nap(2)
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check('no panic', not errs.strip(), errs)
