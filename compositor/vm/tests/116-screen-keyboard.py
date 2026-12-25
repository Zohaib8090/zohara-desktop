# session: none
# The on-screen keyboard (step 1) with the compositor's own shell: Super+Ctrl+O shows it above the bar and a second press
# hides it; the window in use keeps the keyboard; a finger on its keys types into that window (letters, Shift for one key,
# Backspace held until the text is gone); a locked screen shows only the lock, the shortcut does nothing behind it, and
# the keyboard is not there after the unlock. The keyboard is found by a picture of the bottom band (a miss fails a check,
# it cannot pass one). Where the keys are comes from the layout on a 1280x800 screen with a 48 pixel bar at the bottom
# (look at 1161-shown.png if the typing checks miss). Also: no panic in the compositor's journal.
# NOT TESTED: the mouse on the keys, two fingers at once, the Ctrl, Alt, Super and Layout keys, the second page, the
# window in use being moved up (unit test: keyboard_room::lift), a maximised window shrinking above it, the Keyboard tile
# in quick settings, and the labels of a second layout.
import re, subprocess
from drive import HERE, ENV, SHOTS

BAND = '1280x300+0+500'
locked = lambda: sh('cat /run/user/1000/zohara-locked-wayland-* 2>/dev/null').strip()
typed = lambda: last('two', 'text').split(' text', 1)[-1].strip()
# the centres of keys: rows are 58 apart from the keyboard's top edge (452), the 48 columns share 1264 pixels
Q, W, SHIFT, BACK = (61, 486), (166, 486), (87, 602), (1193, 602)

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

def tap(at):
    finger(f'tap {at[0]} {at[1]}')

try:
    sh('rm -f ~/.config/zohara/compositor.toml ~/.local/state/zohara/keyboard-shape.txt; true')
    session('sh /tmp/wmtest/start-compositor-shell.sh', ['ZOHARA_LOCK=sh /tmp/wmtest/autolock.sh'], shell=True); nap(3)
    vm.move(640, 300); nap(1); shot('1160-rest')
    check("the test window in use is active before the keyboard", state('two').get('active'), state('two'))

    key('meta_l', 'ctrl', 'o'); nap(3)
    shot('1161-shown')
    check("Super+Ctrl+O shows the keyboard along the bottom", covered('1160-rest', '1161-shown'), band_change('1160-rest', '1161-shown'))
    check("the window in use keeps the keyboard while it shows", state('two').get('active'), state('two'))

    tap(Q); tap(W)
    check("a finger on two keys types them into the window in use", typed() == 'qw', log('two')[-3:])
    tap(SHIFT); tap(Q); tap(W)
    check("Shift is for one key", typed() == 'qwQw', log('two')[-3:])
    finger(f'hold {BACK[0]} {BACK[1]}'); finger('up')
    check("Backspace held down repeats until the text is gone", typed() == '', log('two')[-3:])

    key('meta_l', 'ctrl', 'o'); nap(3)
    shot('1162-hidden')
    check("a second Super+Ctrl+O hides it", quiet('1160-rest', '1162-hidden'), band_change('1160-rest', '1162-hidden'))

    key('meta_l', 'ctrl', 'o'); nap(3)
    shot('1163-shown-again')
    check("it shows again after hiding", covered('1160-rest', '1163-shown-again'), band_change('1160-rest', '1163-shown-again'))
    key('meta_l', 'l'); nap(5)
    check("the screen is locked", locked() == 'on', locked())
    shot('1164-locked')
    check("the lock hides the keyboard", all(pixel('1164-locked', *at) == 'D02090' for at in (Q, W, BACK)), [pixel('1164-locked', *at) for at in (Q, W, BACK)])
    key('meta_l', 'ctrl', 'o'); nap(3)
    shot('1165-locked-after-shortcut')
    check("the shortcut does nothing behind the lock", quiet('1164-locked', '1165-locked-after-shortcut'), band_change('1164-locked', '1165-locked-after-shortcut'))
    typ('open'); key('ret'); nap(3)
    shot('1166-unlocked')
    check("the screen unlocks", locked() != 'on', locked())
    check("and the keyboard is not there", quiet('1160-rest', '1166-unlocked'), band_change('1160-rest', '1166-unlocked'))

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    vm.move(640, 300)
