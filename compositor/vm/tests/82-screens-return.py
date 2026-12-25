# session: start3.sh
# env: ZOHARA_ALLOW_SCREEN_CONFIG=1
# A screen is known by its make, model and serial as well as by its connector; the connector wins when both are in the
# settings file. A maximised window on a screen that goes away is on the other one, and goes back to the screen when it
# is plugged again, unless the person has moved it since. The names are checked with one screen, the return with two
# (`ZVM_GPUS=2 vm.sh start`).
import re
cfg = '~/.config/zohara/compositor.toml'
randr = lambda *a: sh(ENV + " timeout 20 python3 randr.py " + ' '.join(f"'{x}'" for x in a) + " 2>&1").strip()
def screens():
    return {n: (int(e), m, p, float(s)) for n, e, m, p, s in re.findall(r'head (\S+) enabled=(\d) mode=(\S+) pos=(\S+) scale=(\S+)', randr('list'))}
journal = lambda: sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager')
def ident_of(n):
    found = re.search(r'zohara-session: screen ' + re.escape(n) + r' is "([^"]+)"', journal())
    return found.group(1) if found else None
def write(text):
    sh(f'mkdir -p ~/.config/zohara && printf \'{text}\' > {cfg}'); nap(3)
ground = lambda n, x, y: pixel(n, x, y) == '1A1C24'
if not SECOND_CARD:
    # one screen: named by make, model and serial alone it gets a scale of its own
    sh(f'rm -f {cfg}'); nap(1.5)
    try:
        a = list(screens())[0]; ident = ident_of(a)
        check("the screen says who it is", ident is not None and len(ident.split(' ')) >= 3, ident)
        write(f'[screens."{ident}"]\\nscale = 1.25\\n')
        s = screens(); check("a screen named by make, model and serial has the scale asked for", s[a][3] == 1.25, s)
        write(f'[screens."{ident}"]\\nscale = 1.25\\n[screens."{a}"]\\nscale = 1.5\\n')
        s = screens(); check("the connector name wins when both are there", s[a][3] == 1.5, s)
    finally:
        sh(f'rm -f {cfg}')
else:
    sh(f'rm -f {cfg}'); nap(1.5)
    try:
        s = screens()
        names = sorted(s, key=lambda n: int(s[n][2].split(',')[0])) if len(s) == 2 else []
        check("two screens are lit side by side", len(names) == 2, (s, randr('list')))
        a, b = names
        # the second one gives its identity only until it is first unplugged (the VM's card loses it), so it is not checked
        check("the first screen says who it is", ident_of(a) is not None, ident_of(a))
        sh(f'rm -f {cfg}'); nap(3)
        s = screens()
        check("without the file the screens stand side by side again", len(s) == 2 and all(s[n][0] == 1 for n in s), s)

        # a maximised window goes to the other screen when its screen is unplugged, and back when it is plugged again
        key('meta_l', 'up'); w = state('two'); check("the window is maximised on the first screen", w.get('max') and w.get('w') == 1280, w)
        key('meta_l', 'shift', 'right'); w = state('two')
        check("Super+Shift+Right takes it, still maximised, to the second screen", w.get('max') and (w['w'], w['h']) == (1024, 768), w)
        card = sh(f"basename /sys/class/drm/card*-{b} | cut -d- -f1").strip()
        plug = lambda how: (sh(f"echo {how} | sudo tee /sys/class/drm/{card}-{b}/status >/dev/null; sudo udevadm trigger --action=change /sys/class/drm/{card}"), nap(3))
        plug('off'); w = state('two'); s = screens()
        check("unplugged, it is on the first screen", list(s) == [a] and w.get('max') and (w['w'], w['h']) == (1280, 800), (w, s, journal()[-600:]))
        plug('detect'); w = state('two'); s = screens()
        check("plugged again, it goes back to the second screen", b in s and w.get('max') and (w['w'], w['h']) == (1024, 768), (w, s, journal()[-600:]))
        shot_card('370-back', 'gpu2')
        check("and it is drawn on the second screen", not ground('370-back', 512, 384), pixel('370-back', 512, 384))

        # moved by the person while its screen was away: it stays where it was moved to
        plug('off'); key('meta_l', 'left'); w = state('two')
        check("moved on the first screen, it is a half now", w.get('w') == 640, w)
        plug('detect'); w = state('two'); s = screens()
        check("plugged again, a moved window stays on the first screen", b in s and w.get('w') == 640, (w, s, journal()[-600:]))
        shot_card('371-stays', 'gpu2')
        check("and nothing is drawn on the second screen", ground('371-stays', 512, 384), pixel('371-stays', 512, 384))
        check("no panic", 'panic' not in journal(), [l for l in journal().splitlines() if 'panic' in l])
    finally:
        sh(f'rm -f {cfg}')
