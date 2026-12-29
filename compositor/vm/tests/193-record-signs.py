# session: none
# Starting a recording from quick settings, instant replay switched there, the signs' buttons (the taskbar's Stop, and
# over a full-screen window the sign of its own, which is not in the recording), the card's Delete (to the trash), and
# everything again in light mode for the pictures. At 125 % as well (the test taskbar), where the signs must not be cut.
# Look at 193*.png. NOT TESTED: Open and Show in folder (no viewer or file manager is assumed), a bar at a side.
import time
from recording import *

CONF_SHELL = '/tmp/wmtest/conf/desktop.toml'
DESK = '[recording]\ncountdown = 0\ncomputer_sound = false\n'
# the camera button, and the rows it opens (the panel is at the right, above the taskbar)
CAMERA, AREA_ROW, RECORD_ROW = (1199, 711), 625, 667

def panel():
    """Opens quick settings and the camera button's rows."""
    key('meta_l', 'a'); nap(3)
    mark = len(events())
    click(*CAMERA); nap(2)
    check("the camera button offers the rows", seen('quick:shot-choices', mark, 2), events()[mark:][-5:])

def bar_at(word):
    at = [e for e in events() if e.startswith(f"recording:{word} ")]
    x, y, w, h = map(int, at[-1].split()[1].split(","))
    return x + w // 2, 800 - 48 + y + h // 2

def over_at(word):
    """A button of the sign over everything: its window is in the middle of the top, 34 points down."""
    at = [e for e in events() if e.startswith(f"recording-sign:{word} ")]
    place, width = at[-1].split()[1], int(at[-1].split()[2])
    x, y, w, h = map(int, place.split(","))
    return (1280 - width) // 2 + x + w // 2, 34 + y + h // 2

def press(at):
    vm.move(*at); nap(0.3); vm.click(*at); nap(1)

try:
    session('sh /tmp/wmtest/start-compositor-shell.sh', shell=True)
    base = sh(f'cat {CONF_SHELL}')
    with_quick = base.replace('[[bar.part]]\ntype = "clock"', '[[bar.part]]\ntype = "quick-settings"\n\n[[bar.part]]\ntype = "clock"')
    for mode in ('dark', 'light'):
        tag = '1930' if mode == 'dark' else '1940'
        clear(); settings(DESK)
        sh(f'cat > {CONF_SHELL}', with_quick.replace('mode = "dark"', f'mode = "{mode}"').encode()); nap(5)
        colours_window('maximized'); vm.move(300, 300)

        panel(); shot(f'{tag}-rows')
        press((983, RECORD_ROW)); nap(1); shot(f'{tag}-toolbar')
        check(f"{mode}: Record opens the toolbar, for a video", colour(f'{tag}-toolbar', 650, 52) == CHOSEN, colour(f'{tag}-toolbar', 650, 52))
        tool('screen'); tool('record')
        check(f"{mode}: and it records", recording(10), (status(), journal()))
        nap(3); shot(f'{tag}-sign')
        press(bar_at('stop-at'))
        check(f"{mode}: the taskbar sign's Stop stops it", idle() and len(files()) == 1, (status(), files(), events()[-6:]))
        check(f"{mode}: and the card comes", seen('recorded:picture', 0, 10), said('recorded'))
        nap(1); shot(f'{tag}-card')
        # the card's buttons are at its foot: Delete is the last one
        mark = len(events())
        gone = files()[0].rsplit('/', 1)[-1]
        press((270, 716))
        check(f"{mode}: Delete on the card puts it in the trash",
              seen('recorded:delete:done', mark, 5) and files() == [] and sh(f'test -f ~/.local/share/Trash/files/"{gone}" && echo there').strip() == 'there',
              (said('recorded', mark), files()))
        nap(2)

        panel(); press((1167, RECORD_ROW)); nap(3)
        check(f"{mode}: Replay: off switches it on", wait_for(lambda: any(l.startswith('replay on 30') for l in status()), 8), (status(), events()[-6:]))
        nap(3); shot(f'{tag}-replay-rows')
        press((1198, RECORD_ROW))
        check(f"{mode}: Save 30 s saves", wait_for(lambda: any('/Replay ' in f for f in files()), 20), (files(), status()))
        nap(10)

        # over a full-screen window, which covers the taskbar
        key('meta_l', 'f'); nap(3); vm.move(900, 500)
        mark = len(events())
        before = files()
        key('meta_l', 'alt', 'r')
        check(f"{mode}: it records over a full screen", recording(10), status())
        check(f"{mode}: with a sign of its own over the window", seen('recording-sign:shown', mark, 5) or said('recording-sign:shown'), said('recording-sign'))
        nap(4); shot(f'{tag}-full')
        press(over_at('stop-at'))
        check(f"{mode}: whose Stop stops it", wait_for(lambda: len(files()) > len(before) and not any(l.startswith('record ') for l in status()), 30),
              (status(), said('recording-sign')[-5:]))
        nap(3)
        new = [f for f in files() if f not in before]
        path = new[-1] if new else ''
        frame(path, 2.0, f'{tag}-full-file')
        spots = [colour(f'{tag}-full-file', x, 46) for x in range(440, 841, 20)]
        check(f"{mode}: and the sign is not in the recording", all(which(s) is not None for s in spots), [s for s in spots if which(s) is None])
        press(over_at('save-at'))
        check(f"{mode}: the sign's Save saves the replay", wait_for(lambda: len([f for f in files() if '/Replay ' in f]) >= 2, 20), files())
        key('meta_l', 'f'); nap(3)
        check(f"{mode}: the sign goes with the full screen", said('recording-sign:')[-1].startswith('recording-sign:hidden')
              or [e for e in said('recording-sign:') if e.endswith(('shown', 'hidden'))][-1] == 'recording-sign:hidden', said('recording-sign')[-6:])
        panel(); press((1075, RECORD_ROW)); nap(2)
        check(f"{mode}: and Replay: on switches it off", wait_for(lambda: status() == [] and recorders() == 0, 10), (status(), recorders()))
        key('esc'); nap(1)
        close_programs(); nap(1)

    # everything a quarter larger: the signs are whole and inside the screen
    clear(); settings('[display]\nscale = 1.25\n' + DESK + 'microphone = true\nreplay = true\n')
    sh(f'cat > {CONF_SHELL}', base.encode()); nap(6)
    key('meta_l', 'alt', 'r')
    check("at 125 % it records, with the replay", recording(12) and any(l.startswith('replay on') for l in status()), status())
    nap(4); shot('1950-scaled')
    key('meta_l', 'alt', 'r'); nap(8)
finally:
    close_programs()
    settings('')
check("no panic", "panicked" not in journal(), journal())
