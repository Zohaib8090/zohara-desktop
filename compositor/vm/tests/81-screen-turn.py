# session: start3.sh
# env: ZOHARA_ALLOW_SCREEN_CONFIG=1
# Turning and mirroring a screen, from the settings file: `rotate = 90` (and 180, 270), `flipped = true`, and
# `mirror = "NAME"`. The log says what was applied (`screen NAME turn _90`, `mirrors NAME`). A maximised window on a turned
# screen is as wide as the screen is tall. A mirror shows the same picture as its screen, at the same place. Needs
# `ZVM_GPUS=2 vm.sh start`. Not covered: a touch screen on a turned panel
# (needs the uinput rig in ~/zohara-vm/touch-test), a tablet (not wired up), and a turned screen's own pictures.
import re
cfg = '~/.config/zohara/compositor.toml'
randr = lambda *a: sh(ENV + " timeout 20 python3 randr.py " + ' '.join(f"'{x}'" for x in a) + " 2>&1").strip()
def screens():
    return {n: (int(e), m, p, float(s)) for n, e, m, p, s in re.findall(r'head (\S+) enabled=(\d) mode=(\S+) pos=(\S+) scale=(\S+)', randr('list'))}
journal = lambda: sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager')
def write(text):
    sh(f'mkdir -p ~/.config/zohara && printf \'{text}\' > {cfg}'); nap(3)
if not SECOND_CARD:
    print('   (skipped: the VM has one graphics card; ZVM_GPUS=2 vm.sh start)')
else:
    sh(f'rm -f {cfg}'); nap(1.5)
    try:
        s = screens()
        names = sorted(s, key=lambda n: int(s[n][2].split(',')[0])) if len(s) == 2 else []
        check("two screens are lit side by side", len(names) == 2, (s, randr('list')))
        a, b = names
        # a turned screen: the log says so, it stays lit, and a maximised window on it is as wide as the screen is tall
        for rotate, turn in [(90, '_90'), (180, '_180'), (270, '_270')]:
            write(f'[screens."{a}"]\\nrotate = {rotate}\\n')
            # the log alone says only what was asked: the screen to the right also moves to where the turned one ends
            s = screens(); beside = '1280,0' if rotate == 180 else '800,0'
            check(f"rotate = {rotate} is applied", f'screen {a} turn {turn}' in journal() and s[a][0] == 1 and s[b][2] == beside, (journal()[-400:], s))
        write(f'[screens."{a}"]\\nrotate = 90\\nflipped = true\\n')
        check("flipped with a turn is applied", f'screen {a} turn Flipped90' in journal() and screens()[b][2] == '800,0', (screens(), journal()[-400:]))
        write(f'[screens."{a}"]\\nrotate = 90\\n')
        key('meta_l', 'up'); w = state('two')
        check("a maximised window on a turned screen is as wide as the screen is tall", w.get('max') and w.get('w') == 800, w)
        key('meta_l', 'down')
        # a mirror: the same mode as its screen (both 1024x768 here: test 36 shows the first can take that mode), it takes no
        # place of its own, and it is turned as its screen is
        write(f'[screens."{a}"]\\nmode = "1024x768"\\nrotate = 90\\n[screens."{b}"]\\nmirror = "{a}"\\n')
        s = screens(); check("a mirror is lit at its screen's mode and place", s[b][0] == 1 and s[b][1] == '1024x768' and s[b][2] == s[a][2], (s, journal()[-400:]))
        check("the log says it mirrors its screen, turned as that one", f'screen {b} turn _90 mirrors {a}' in journal(), journal()[-400:])
        shot('81-mirror'); shot_card('81-mirror2', 'gpu2')
        points = [(x, y) for x in (20, 116, 400, 700, 1000) for y in (20, 150, 400, 600, 750)]
        differ = [p for p in points if pixel('81-mirror', *p) != pixel('81-mirror2', *p)]
        check("and both panels show the same picture", not differ, differ)
        refused = journal().count('the screens stay as they are')
        before = screens(); write(f'[screens."{a}"]\\nmode = "1024x768"\\nrotate = 90\\n[screens."{b}"]\\nmirror = "NOPE"\\n')
        check("a mirror of a screen that is not there is refused, and the screens stay", screens() == before and journal().count('the screens stay as they are') > refused, (screens(), journal()[-400:]))
        check("no panic", 'panic' not in journal(), [l for l in journal().splitlines() if 'panic' in l])
        # back to the usual arrangement
        sh(f'rm -f {cfg}'); nap(3)
        s = screens(); check("without the file the screens stand side by side again", len(s) == 2 and all(s[n][0] == 1 for n in s) and s[a][2] != s[b][2], s)
    finally:
        sh(f'rm -f {cfg}')
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("the session still runs, with no panic", errs.strip() == '' and sh('pgrep -nx zohara-session').strip() != '', errs)
