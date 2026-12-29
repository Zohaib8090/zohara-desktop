# session: start-zshell.sh
# What a person can choose for the taskbar, the clock, the volume card and the pop-ups: `[taskbar]`, `[clock]`, `[osd]` and
# `[notifications]` of desktop.toml, changed while the shell runs, as the Settings app does it.
# Places as in test 143: ONE's button at (132, 776), TWO's next to it, TWO in use at the start. The clock is the last part.
# NOT TESTED: a button that stands for several windows, bars at the side, two screens, a finger.
import os
import re
import subprocess

from drive import ENV, HERE, SHOTS, check, click, nap, session, sh, shot, state, vm

RT = 'export XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; '
ONE, TWO = (132, 776), (200, 776)
CLOCK = (1225, 776)
CONF = '/tmp/wmtest/conf/desktop.toml'
BASE = open(os.path.join(HERE, 'guest', 'session.toml')).read()
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
in_use = lambda n: state(n).get('active') is True
running = lambda n: int(sh(f"pgrep -fc 'win[.]py {n}' || true").strip() or 0)
volume = lambda: sh(RT + 'wpctl get-volume @DEFAULT_AUDIO_SINK@ 2>/dev/null').strip()


def choose(extra='', base=BASE):
    sh(f'cat > {CONF}', (base + '\n' + extra + '\n').encode())
    nap(2)


def press(at, which, times=1):
    # the guest drops a place it already has, and a bar made anew would not know of the pointer
    vm.move(640, 500); nap(0.3); vm.move(*at); nap(0.7)
    for _ in range(times):
        for down in (True, False):
            vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': which, 'down': down}}]}); nap(0.15)
    nap(1.5)


def box(a, b, crop='1280x740+0+0'):
    """Where two pictures differ: width, height, left, top."""
    r = subprocess.run(['magick', f'{SHOTS}/{a}.png', f'{SHOTS}/{b}.png', '-compose', 'difference', '-composite', '-crop', crop,
                        '+repage', '-threshold', '8%', '-format', '%@', 'info:'], capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+)', r.stdout)
    return tuple(map(int, m.groups())) if m else (0, 0, 0, 0)


def notify(text):
    sh(RT + f"gdbus call --session --dest org.freedesktop.Notifications --object-path /org/freedesktop/Notifications "
            f"--method org.freedesktop.Notifications.Notify test 0 '' '{text}' 'body' '[]' '{{}}' 0 2>&1")


# a Plasma session on another console answers for notifications: it is stopped for this
sh(RT + "systemctl --user stop plasma-plasmashell.service"); nap(2); session("sh /tmp/wmtest/start-zshell.sh")
try:
    nap(3)
    check('TWO is in use at the start', in_use('two') and not in_use('one'), (state('one'), state('two')))

    # the click on the window in use
    choose('[taskbar]\nactive_click = "keep"')
    check('the new part of the file is taken', any(e.startswith('preset:reloaded') for e in events()), events()[-4:])
    click(*TWO); nap(1.5)
    check('a click on the window in use leaves it when told to', in_use('two') and not state('two').get('minimized'), state('two'))

    # the words
    vm.move(600, 300); nap(1); shot('1950-titles')
    choose('[taskbar]\nlabels = "none"'); vm.move(600, 310); nap(1); shot('1951-icons')
    changed = box('1950-titles', '1951-icons', '500x46+90+753')
    check('without words the buttons are narrower', changed[0] > 60, changed)
    choose(); vm.move(600, 300); nap(1); shot('1952-back')
    changed = box('1950-titles', '1952-back', '500x46+90+753')
    check('and the words come back', changed[0] < 4, changed)

    # the wheel
    choose('[taskbar]\nwheel = "nothing"')
    press(ONE, 'wheel-down')
    check('the wheel can be off', in_use('two'), (state('one'), state('two')))
    sh(RT + 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0; wpctl set-volume @DEFAULT_AUDIO_SINK@ 40%')
    choose('[taskbar]\nwheel = "volume"')
    press(ONE, 'wheel-up', 2)
    louder = volume()
    check('or change the volume over a button', in_use('two') and louder != 'Volume: 0.40' and float(louder.split()[1]) > 0.40, louder)
    press(CLOCK, 'wheel-down', 2)
    check('and over the clock', float(volume().split()[1]) < float(louder.split()[1]), (louder, volume()))
    choose()
    before = volume(); press(CLOCK, 'wheel-up', 2)
    check('by itself the wheel over the clock does nothing', volume() == before, (before, volume()))

    # the clock
    vm.move(600, 300); nap(1); shot('1953-clock')
    choose('[clock]\nformat = "%H:%M"\nsecond_line = "%d/%m/%Y"'); vm.move(600, 310); nap(1); shot('1954-date')
    check('the clock takes a second line', box('1953-clock', '1954-date', '200x46+1080+753')[1] > 14, box('1953-clock', '1954-date', '200x46+1080+753'))
    choose('[clock]\nformat = "%"'); vm.move(600, 300); nap(2); shot('1955-odd')
    check('a format that means nothing leaves a clock', box('1954-date', '1955-odd', '200x46+1080+753')[0] > 0, 'see 1955-odd.png')

    # the pop-ups: their corner and how many
    vm.move(640, 500); choose('[notifications]\ncorner = "top-left"\nmost = 2'); nap(1); shot('1956-none')
    for n in range(4):
        notify(f'card {n}')
    nap(2); shot('1957-corner')
    where = box('1956-none', '1957-corner')
    check('the pop-ups stand in the corner chosen', where[2] < 40 and where[3] < 40 and where[2] + where[0] < 700, where)
    two_high = where[1]
    choose('[notifications]\ncorner = "top-right"\nmost = 4'); nap(1); shot('1958-right')
    where = box('1956-none', '1958-right')
    check('and move while they are up', where[2] > 600 and where[3] < 40, where)
    check('with more of them when told to', where[1] > two_high * 1.3, (two_high, where))

    # the middle button, last: it closes ONE
    choose('[taskbar]\nmiddle_click = "nothing"')
    press(ONE, 'middle')
    check('the middle button can do nothing', running('ONE') == 1, running('ONE'))
    choose('[taskbar]\nmiddle_click = "close"')
    press(ONE, 'middle'); nap(1)
    check('or close the window', running('ONE') == 0 and running('TWO') == 1, (running('ONE'), running('TWO')))

    # a value nobody knows: the last good settings stay, and the shell with them
    choose('[taskbar]\nwheel = "sideways"')
    check('a wrong value does not stop the shell', sh('pgrep -fc "[z]ohara-shell --config-dir" || true').strip() not in ('', '0'))
finally:
    choose()
    sh(RT + 'wpctl set-volume @DEFAULT_AUDIO_SINK@ 40%; systemctl --user start plasma-plasmashell.service')
errs = sh('grep -i panic /tmp/wmtest/shell.log')
check('no panic', errs.strip() == '', errs)
