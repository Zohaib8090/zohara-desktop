# session: none
# The on-screen keyboard by itself (step 2, `[keyboard] on_screen = "auto"`, the default): a finger tap in the text field
# of window TWO shows it (the virtual touch screen counts as a touch screen) and the compositor says so in its file; a key
# held on it shows a press; a real key typed takes it away; a tap brings it back; Super+Ctrl+O closes it, and then a tap in
# the same field does not bring it again, while Super+Ctrl+O still shows it. A password field (window THREE) is marked
# secret and a key held then shows no press at all, so no picture of the screen has one. The keyboard is found by a
# picture of the bottom band (a miss fails a check, it cannot pass one).
# NOT TESTED: on_screen = "never" and "always" (unit tests only), the floating and split shapes (the Shape key; unit tests
# of osk_shape.rs only), a field in a program that is not GTK, and a computer without a touch screen. The lock is checked
# by 116.
import re, subprocess
from drive import HERE, ENV, SHOTS

BAND = '1280x300+0+500'
ENTRY = (396, 224)   # the entry of window TWO, at (116, 96) with the compositor's shell
Q = (61, 486)        # the q key, as 116 finds it
facts = lambda: sh('cat /run/user/1000/zohara-text-input-wayland-* 2>/dev/null')

def band_change(a, b):
    """The size and top of what changed in the bottom band between two pictures; 0x0 when nothing did."""
    r = subprocess.run(['magick', f'{SHOTS}/{a}.png', f'{SHOTS}/{b}.png', '-compose', 'difference', '-composite', '-crop', BAND,
                        '+repage', '-threshold', '6%', '-format', '%@', 'info:'], capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+)', r.stdout)
    return (int(m.group(1)), int(m.group(2)), int(m.group(4)) + 500) if m else (0, 0, 0)

def covered(a, b):
    """True when the picture of the bottom band changed by a keyboard's worth: most of its width, and tall enough."""
    w, h, top = band_change(a, b)
    return w >= 900 and h >= 150 and top + h >= 740

def quiet(a, b):
    w, h, _ = band_change(a, b)
    return w * h < 2000

def pressed(name):
    """How many pixels of the q key differ between it at rest and under a finger (held, then let go)."""
    shot(f'{name}-rest')
    finger(f'hold {Q[0]} {Q[1]}')
    shot(f'{name}-held')
    finger('up')
    crop = lambda n: f'{SHOTS}/{n}.png[80x40+{Q[0] - 40}+{Q[1] - 20}]'
    r = subprocess.run(['magick', 'compare', '-metric', 'AE', '-fuzz', '4%', crop(f'{name}-rest'), crop(f'{name}-held'), 'null:'],
                       capture_output=True, text=True)
    return float(r.stderr.split()[0])

def tap(at):
    finger(f'tap {at[0]} {at[1]}'); nap(1)

try:
    sh('rm -f ~/.config/zohara/compositor.toml ~/.local/state/zohara/keyboard-shape.txt; true')
    session('sh /tmp/wmtest/start-compositor-shell.sh', shell=True); nap(3)
    vm.move(640, 300); nap(1); shot('1170-rest')
    check("the test window in use is active before the field is tapped", state('two').get('active'), state('two'))

    tap(ENTRY)
    shot('1171-field-tapped')
    check("the compositor says a finger is in a text field", all(w in facts() for w in ('touch yes', 'last finger', 'field f', ' normal')), facts())
    check("a finger in a text field shows the keyboard by itself", covered('1170-rest', '1171-field-tapped'), band_change('1170-rest', '1171-field-tapped'))
    check("the field keeps the keyboard focus while the keyboard shows", state('two').get('active'), state('two'))
    change = pressed('1172-normal')
    check("a key held in an ordinary field shows a press", change > 500, change)

    key('a'); nap(3)
    shot('1173-key-typed')
    check("a real key typed in the field takes the keyboard away", quiet('1170-rest', '1173-key-typed'), band_change('1170-rest', '1173-key-typed'))

    tap(ENTRY)
    shot('1174-tapped-again')
    check("a finger in the same field brings it back", covered('1170-rest', '1174-tapped-again'), band_change('1170-rest', '1174-tapped-again'))

    key('meta_l', 'ctrl', 'o'); nap(3)
    shot('1175-closed')
    check("Super+Ctrl+O closes it", quiet('1170-rest', '1175-closed'), band_change('1170-rest', '1175-closed'))

    tap(ENTRY)
    shot('1176-closed-field-tapped')
    check("a closed keyboard does not come again for the same field", quiet('1170-rest', '1176-closed-field-tapped'), band_change('1170-rest', '1176-closed-field-tapped'))

    key('meta_l', 'ctrl', 'o'); nap(3)
    shot('1177-shown-by-hand')
    check("Super+Ctrl+O still shows it", covered('1170-rest', '1177-shown-by-hand'), band_change('1170-rest', '1177-shown-by-hand'))

    sh(ENV + " setsid python3 -u win.py THREE secret > three.log 2>&1 < /dev/null &"); nap(5)
    check("a password field is marked secret", ' secret' in facts(), facts())
    change = pressed('1178-secret')
    check("a key held in a password field shows no press", change == 0, change)
    check("and it was typed all the same", last('three', 'text').endswith('q'), log('three')[-3:])

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    vm.move(640, 300)
    sh("pkill -f 'win[.]py THREE'; true")
