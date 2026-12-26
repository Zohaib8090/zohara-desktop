# session: start-compositor-shell.sh
# shell: compositor
# The colour picker and the window extras. Super+Shift+C: a round magnifier at the pointer, a click copies the colour of
# the pixel as #RRGGBB (the screen's own, also while the colour filter inverts the screen), Escape copies nothing. The
# window menu's "Small, in the corner" makes TWO small in the lower right corner, over ONE and on all desktops; dragged it
# goes to a corner, pushed past the side it stays half out; "Normal size" brings it back. Super+Ctrl and the wheel let the
# desktop show through ONE, never below a fifth; the menu's "Full opacity" ends it. dim_inactive darkens ONE alone.
# A miss fails a check, it cannot pass one. A colour is read beside the pointer, never under it (the arrow is in the
# picture). The window menu is used by the keyboard: its rows end with "On all desktops", "Small, in the corner", ("Full opacity",) "Close".
# NOT TESTED: the colour picker by touch and on a second screen, rgb form, the tile and --pick-colour, a flick (the VM's
# moves have no steady speed), a browser's own picture-in-picture title, the pip rule, pips over a full-screen window.
import subprocess

def wl_paste():
    return sh(ENV + ' timeout 5 wl-paste -n 2>/dev/null').strip()

def journal(word):
    return sh(f"sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a '{word}' | tail -5")

def conf(text):
    sh('mkdir -p ~/.config/zohara && cat > ~/.config/zohara/compositor.toml', text.encode()); nap(3)

def mods(down):
    for code in ('meta_l', 'ctrl'):
        vm.qmp('input-send-event', {'events': [{'type': 'key', 'data': {'down': down, 'key': {'type': 'qcode', 'data': code}}}]})
        nap(0.1)

def wheel(times):
    mods(True)
    for _ in range(times):
        for down in (True, False):
            vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': 'wheel-down', 'down': down}}]})
        nap(0.15)
    mods(False); nap(0.5)

def menu(ups):
    key('alt', 'spc')
    for _ in range(ups):
        key('up')
    key('ret'); nap(1.5)

def size_of_two():
    s = state('two')
    return (s.get('w', 0), s.get('h', 0))

from drive import state
try:
    sh('wl-copy --clear 2>/dev/null; true'); sh('rm -f ~/.config/zohara/compositor.toml'); nap(2)
    # TWO is in front from 116,96; 500,300 is its plain background
    vm.move(1100, 700); nap(1); shot('1280-rest')
    want = '#' + pixel('1280-rest', 500, 300)
    key('meta_l', 'shift', 'c'); nap(0.7)
    vm.move(500, 300); nap(0.7); shot('1281-loupe')
    check("the magnifier is at the pointer", pixel('1281-loupe', 565, 300) != pixel('1280-rest', 565, 300), (pixel('1281-loupe', 565, 300), pixel('1280-rest', 565, 300)))
    click(500, 300); nap(2)
    check("a click copies the pixel's colour", wl_paste() == want, (wl_paste(), want, journal('colour-picker')))
    shot('1282-after')
    check("and the magnifier goes", pixel('1282-after', 565, 300) == pixel('1280-rest', 565, 300), pixel('1282-after', 565, 300))

    sh(ENV + ' wl-copy --clear'); nap(1)
    key('meta_l', 'shift', 'c'); nap(0.7); vm.move(520, 320); nap(0.5); key('esc'); nap(0.5); click(520, 320); nap(1.5)
    check("Escape closes it and nothing is copied", wl_paste() == '' and journal('colour-picker: taken').count('taken') == 1, (wl_paste(), journal('colour-picker')))

    conf('[accessibility]\ncolour_filter = "invert"\n')
    vm.move(1100, 700); nap(1); shot('1283-inverted')
    check("the screen is inverted", pixel('1283-inverted', 500, 300) != want[1:], pixel('1283-inverted', 500, 300))
    key('meta_l', 'shift', 'c'); nap(0.7); click(500, 300); nap(2)
    check("and the colour copied is the screen's own, not the filtered one", wl_paste() == want, (wl_paste(), want))
    conf('')

    # small in the corner: the focused window TWO
    click(500, 140); nap(0.5)
    before = size_of_two()
    menu(2); nap(1.5); shot('1284-small')
    w, h = size_of_two()
    check("Small, in the corner makes TWO small", 180 <= w <= 420 and w < before[0], (before, (w, h), journal('pip:')))
    x, y = 1264 - w // 2, 736 - h // 2
    check("it is in the lower right corner", pixel('1284-small', x, y) != pixel('1280-rest', x, y), (x, y, pixel('1284-small', x, y)))
    # ONE is maximised so that it lies under the small window: without that the check would pass by itself. A click where
    # the small window is must then still reach TWO
    click(100, 300); nap(1); key('meta_l', 'up'); nap(1.5); shot('1285-above')
    under = state('one').get('max') and pixel('1285-above', 900, 700) != pixel('1284-small', 900, 700)
    click(x, y); nap(1)
    check("and stays over the window in use", under and state('two').get('active'), (under, state('one'), state('two')))
    click(100, 300); nap(1); key('meta_l', 'up'); nap(1.5)
    key('meta_l', '2'); nap(1.5); shot('1286-desktop2')
    check("and is on the other desktop too", pixel('1286-desktop2', x, y) == pixel('1284-small', x, y) and pixel('1286-desktop2', 300, 300) != pixel('1285-above', 300, 300),
          (pixel('1286-desktop2', x, y), pixel('1284-small', x, y)))
    key('meta_l', '1'); nap(1.5)

    # dragged by its title bar to the upper left, then past the left side
    drag(1264 - w // 2, 736 - h + 18, 300, 150); nap(1.5); shot('1287-corner')
    check("dragged and let go it goes to the upper left corner", 'right=false bottom=false half-out=false' in journal('pip: corner'), journal('pip:'))
    check("and is there", pixel('1287-corner', 16 + w // 2, 16 + h // 2) != pixel('1280-rest', 16 + w // 2, 16 + h // 2), pixel('1287-corner', 16 + w // 2, 16 + h // 2))
    drag(16 + w // 2, 16 + 18, 4, 40); nap(1.5); shot('1288-half')
    check("pushed past the side it stays half out", 'right=false bottom=false half-out=true' in journal('pip: corner'), journal('pip:'))
    drag(w // 4, 16 + 18, 1270, 700); nap(1.5)
    lines = journal('pip: corner').strip().split('\n')
    check("and comes back in", 'right=true bottom=true half-out=false' in lines[-1], lines)
    menu(2); nap(1.5)
    check("Normal size brings it back", size_of_two() == before and 'pip: off' in journal('pip:'), (size_of_two(), before))

    # opacity: ONE's own part left of TWO, the wallpaper behind it. The pointer at 88,300 is outside TWO's resize margin
    # (which is not drawn, and would get the wheel); the colour is read at 95,350
    one = lambda name: pixel(name, 95, 350)
    click(88, 300); nap(1); shot('1289-solid')
    check("ONE is in use", state('one').get('active'), (state('one'), state('two')))
    solid = one('1289-solid')
    wheel(3); shot('1290-through')
    through = one('1290-through')
    check("Super+Ctrl and the wheel let the desktop show through", through != solid, (solid, through))
    wheel(20); shot('1291-least')
    wheel(3); shot('1292-still')
    # and at the least the window is still there: well lighter than the bare wallpaper, read below both windows
    left, wall = int(one('1291-least')[:2], 16), int(pixel('1291-least', 95, 700)[:2], 16)
    check("but no further than a fifth", one('1291-least') == one('1292-still') != solid and left > wall + 20, (one('1291-least'), one('1292-still'), solid, wall))
    menu(2); shot('1293-full')
    check("Full opacity makes it solid again", one('1293-full') == solid, (one('1293-full'), solid))

    # dimming of the window not in use: TWO is taken into use by the strip of it right of ONE
    click(660, 300); nap(1); vm.move(1100, 700); nap(1); shot('1294-before')
    check("TWO is in use", state('two').get('active'), (state('one'), state('two')))
    plain = one('1294-before')
    conf('[appearance]\ndim_inactive = true\n')
    shot('1294-dim')
    check("the window not in use is dimmed", int(one('1294-dim')[:2], 16) < int(plain[:2], 16) - 8, (one('1294-dim'), plain))
    check("and the one in use is not", pixel('1294-dim', 500, 300) == want[1:], (pixel('1294-dim', 500, 300), want))
    conf('')
    shot('1295-off')
    check("turned off, nothing is dimmed", one('1295-off') == plain, (one('1295-off'), plain))

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic\\|could not be read' | tail -3")
    check("no errors", errs.strip() == '', errs)
finally:
    mods(False)
    vm.move(640, 300)
    sh('rm -f ~/.config/zohara/compositor.toml; ' + ENV + ' wl-copy --clear 2>/dev/null; true')
