# session: start3.sh
# env: ZOHARA_ALLOW_SCREEN_CONFIG=1
# Screens arranged by a screen program and by the settings file, each with a size of its own, unplugged and plugged.
# Needs `ZVM_GPUS=2 vm.sh start`.
import re
cfg = '~/.config/zohara/compositor.toml'
randr = lambda *a: sh(ENV + " timeout 20 python3 randr.py " + ' '.join(f"'{x}'" for x in a) + " 2>&1").strip()
def screens():
    return {n: (int(e), m, p, float(s)) for n, e, m, p, s in re.findall(r'head (\S+) enabled=(\d) mode=(\S+) pos=(\S+) scale=(\S+)', randr('list'))}
journal = lambda: sh('sudo journalctl _PID=$(pgrep -nx zohara-session) --no-pager')
if not SECOND_CARD:
    print('   (skipped: the VM has one graphics card; ZVM_GPUS=2 vm.sh start)')
else:
    sh(f'rm -f {cfg}'); nap(1.5)
    try:
        s = screens()
        names = sorted(s, key=lambda n: int(s[n][2].split(',')[0])) if len(s) == 2 else []
        check("a screen program sees both screens side by side", len(names) == 2 and s[names[0]][1:3] == ('1280x800', '0,0') and s[names[1]][1:3] == ('1024x768', '1280,0'), (s, randr('list')))
        a, b = names
        start = screens()
        same = lambda: screens() == start
        r = randr('test', f'{a}:pos=1024;0', f'{b}:pos=0;0'); check("a test succeeds and changes nothing", r == 'succeeded' and same(), (r, screens()))
        r = randr('apply', f'{a}:pos=1024;0', f'{b}:pos=0;0'); s = screens()
        check("the screens change places", r == 'succeeded' and s[a][2] == '1024,0' and s[b][2] == '0,0', (r, s))
        r = randr('apply', f'{a}:pos=0;0', f'{b}:pos=1280;0'); check("and back", r == 'succeeded' and same(), (r, screens()))
        for what, args in [('overlapping screens', (f'{b}:pos=100;0',)), ('a gap between them', (f'{b}:pos=3000;0',)),
                           ('every screen off', (f'{a}:off', f'{b}:off')), ('a mode the screen has not', (f'{a}:custom=1234x567',)),
                           ('turning a screen', (f'{a}:transform=1',)), ('an odd scale', (f'{a}:scale=1.1',))]:
            r = randr('apply', *args); check(f"{what} is refused and nothing changes", r == 'failed' and same(), (r, screens()))
        r = randr('stale'); check("an old serial is cancelled", r == 'cancelled' and same(), r)
        r = randr('apply', f'{a}:scale=2'); s = screens()
        check("one screen gets a size of its own, the other closes up", r == 'succeeded' and s[a][3] == 2 and s[b][3] == 1 and s[b][2] == '640,0', (r, s))
        key('meta_l', 'up'); w = state('two'); check("a window maximised there has the smaller desktop", w.get('max') and (w['w'], w['h']) == (640, 400), w)
        key('meta_l', 'down')
        r = randr('apply', f'{a}:scale=1'); check("and back to the usual size", r == 'succeeded' and same(), (r, screens()))
        r = randr('apply', f'{b}:off'); s = screens(); check("a screen goes off", r == 'succeeded' and s[b][0] == 0 and s[a][0] == 1 and f'screen {b} removed' in journal(), (r, s))
        r = randr('apply', f'{b}:pos=1280;0'); nap(2); shot_card('360-second-again', 'gpu2')
        check("and on again", r == 'succeeded' and same() and pixel('360-second-again', 900, 700) == '1A1C24', (r, screens(), pixel('360-second-again', 900, 700)))
        r = randr('apply', f'{a}:mode=1024x768'); shot('361-mode'); s = screens()
        size = subprocess.run(['magick', 'identify', '-format', '%wx%h', f'{SHOTS}/361-mode.png'], capture_output=True, text=True).stdout
        check("another mode is shown", r == 'succeeded' and s[a][1] == '1024x768' and size == '1024x768' and s[b][2] == '1024,0', (r, s, size))
        r = randr('apply', f'{a}:mode=1280x800'); shot('362-mode-back'); check("and back", r == 'succeeded' and same(), (r, screens()))

        # unplugged and plugged, as the kernel sees it
        card = sh(f"basename /sys/class/drm/card*-{b} | cut -d- -f1").strip()
        plug = lambda how: (sh(f"echo {how} | sudo tee /sys/class/drm/{card}-{b}/status >/dev/null; sudo udevadm trigger --action=change /sys/class/drm/{card}"), nap(3))
        plug('off'); s = screens(); check("unplugged, the screen is gone", list(s) == [a], (s, card, journal()[-600:]))
        w = state('two'); check("the programs are still there", w.get('w', 0) > 0, w)
        plug('detect'); s = screens(); check("plugged again, it is lit again", b in s and s[b][0] == 1, (s, journal()[-600:]))

        # the settings file
        start = screens()
        sh(f'mkdir -p ~/.config/zohara && printf \'[screens."{a}"]\\nposition = [683, 0]\\n[screens."{b}"]\\nposition = [0, 0]\\nscale = 1.5\\n\' > {cfg}'); nap(3)
        s = screens()
        check("the settings file arranges them", s[a][2] == '683,0' and s[b][2] == '0,0' and s[b][3] == 1.5, (s, journal()[-600:]))
        start = s
        sh(f'printf \'[screens."{a}"]\\nposition = [0, 0]\\n[screens."{b}"]\\nposition = [10, 0]\\n\' > {cfg}'); nap(3)
        check("an impossible arrangement in the file leaves the screens", same() and 'the screens stay as they are' in journal(), (screens(), journal()[-600:]))
        check("no panic", 'panic' not in journal(), [l for l in journal().splitlines() if 'panic' in l])

        sh(f'rm -f {cfg}'); session('sh /tmp/wmtest/start3.sh')
        r = randr('list'); check("without permission no program is offered the screens", r == 'no manager', r)
    finally:
        sh(f'rm -f {cfg}')
