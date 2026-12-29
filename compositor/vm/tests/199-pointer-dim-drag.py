# session: start3.sh
# `[mouse] pointer_theme`, `[appearance] dim_strength` and `[windows] drag_snap`, changed while the session runs.
# The theme is made here: one red square of 48 pixels for the arrow. A name that is a path is refused with the whole file.
# NOT TESTED: the theme in programs started afterwards (they are told by XCURSOR_THEME), X11 programs, the dim before the
# screens go off (`[power] dim_strength`, the same factor), a finger's drag.
import struct

CFG = '~/.config/zohara/compositor.toml'
THEME = '~/.local/share/icons/ZTest'
size = lambda: (state('two').get('w'), state('two').get('h'))
normal = lambda: size() == (560, 360) and not state('two').get('max')
ONE_AT = [(95, 350), (95, 300), (88, 300)]     # inside ONE and outside TWO (test 128)
red = lambda hexed: int(hexed[:2], 16) > 200 and int(hexed[2:4], 16) < 60


def conf(text):
    sh(f'mkdir -p ~/.config/zohara && cat > {CFG}', text.encode()); nap(2.5)


def square(side):
    # an Xcursor file: header, one table entry, one image (premultiplied, blue first)
    head = b'Xcur' + struct.pack('<III', 16, 0x10000, 1) + struct.pack('<III', 0xfffd0002, side, 28)
    image = struct.pack('<IIIIIIIII', 36, 0xfffd0002, side, 1, side, side, 0, 0, 0)
    return head + image + struct.pack('<I', 0xffff0000) * (side * side)


def under_pointer(name):
    vm.move(1100, 650); nap(1); shot(name)
    return pixel(name, 1106, 656)


try:
    conf('')
    sh(f'mkdir -p {THEME}/cursors; printf "[Icon Theme]\\nName=ZTest\\n" > {THEME}/index.theme; cat > {THEME}/cursors/default', square(48))
    check('the usual pointer is not the red one', not red(under_pointer('1970-usual')), pixel('1970-usual', 1106, 656))
    conf('[mouse]\npointer_theme = "ZTest"\n')
    vm.move(1000, 600)
    check('the chosen theme is drawn at once', red(under_pointer('1971-theme')), pixel('1971-theme', 1106, 656))
    conf('[mouse]\npointer_theme = "../ZTest"\n')
    said = sh('cat /run/user/1000/zohara-settings-notice-* 2>/dev/null')
    check('a path is refused', 'pointer_theme' in said, said)
    conf('')
    vm.move(1000, 600)
    check('and without the key it is the usual one again', not red(under_pointer('1972-back')), pixel('1972-back', 1106, 656))

    # the dim of the window not in use: ONE, sampled left of TWO
    click(660, 440); nap(1); vm.move(1100, 700); nap(1)
    level = {}
    for strength in (None, 0.2, 0.8):
        conf('[appearance]\ndim_inactive = %s\n' % ('false' if strength is None else f'true\ndim_strength = {strength}'))
        name = f'1973-dim-{strength}'; shot(name)
        level[strength] = max(int(pixel(name, x, y)[:2], 16) for x, y in ONE_AT)
    check('a light dim takes a fifth of the light', abs(level[0.2] - level[None] * 0.8) < 8, level)
    check('a strong one four fifths', abs(level[0.8] - level[None] * 0.2) < 8, level)

    conf('[windows]\ndrag_snap = "sides"\n')
    click(392, 250)
    drag(392, 115, 700, 0); nap(1)
    check('with the sides only, the top does nothing', normal(), state('two'))
    at = state('two')
    conf('[windows]\ndrag_snap = "off"\n')
    key('meta_l', 'left'); nap(1); check('the keys still snap', size() == (640, 800), size())
    drag(320, 23, 500, 200); check('it is pulled out', normal(), state('two'))
    drag(500, 200, 0, 300); nap(1)
    check('switched off, the side does nothing', normal(), state('two'))
finally:
    sh(f'rm -rf {CFG} {THEME}'); nap(2)
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check('no panic', not errs.strip(), errs)
