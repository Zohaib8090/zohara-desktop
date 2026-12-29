# session: start-zshell.sh
# The smaller parts of the bar: search button, date, window title, what plays, how busy the computer is. They are put on the
# bar while the shell runs. Look at 201*.png too: the words are read by eye, the checks see that each part is there and moves.
# NOT TESTED: a real music player, a side bar, a second screen, a finger.
import os
import re
import subprocess

from drive import ENV, HERE, SHOTS, check, click, nap, sh, shot, vm, wait_for

RT = 'export XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; '
CONF = '/tmp/wmtest/conf/desktop.toml'
BASE = open(os.path.join(HERE, 'guest', 'session.toml')).read()
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()


def bar(*parts):
    """The test's bar with only these between the start button and the clock."""
    head, rest = BASE.split('[[bar.part]]\ntype = "tasks"\n', 1)
    sh(f'cat > {CONF}', (head + ''.join(f'[[bar.part]]\n{p}\n\n' for p in parts) + rest.lstrip('\n')).encode())
    nap(3)


def ink(name, crop):
    """How many points of a piece of the picture are bright: letters and signs on the dark bar."""
    r = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-crop', crop, '+repage', '-colorspace', 'gray', '-threshold', '45%', '-format',
                        '%[fx:mean*w*h]', 'info:'], capture_output=True, text=True)
    return float(r.stdout or 0)


def differ(a, b, crop):
    r = subprocess.run(['magick', f'{SHOTS}/{a}.png', f'{SHOTS}/{b}.png', '-compose', 'difference', '-composite', '-crop', crop, '+repage',
                        '-threshold', '15%', '-format', '%[fx:mean*w*h]', 'info:'], capture_output=True, text=True)
    return float(r.stdout or 0)


# the shell puts its Task View button after the start button by itself: the part begins at about 88
ROOM = '1000x44+88+754'
sh('pkill -f "^python3 /tmp/wmtest/mpris.py"; rm -f /tmp/wmtest/played')
try:
    bar('type = "window-title"'); vm.move(640, 600); nap(1); shot('2010-title')
    check("the title of the window in use is on the bar", ink('2010-title', ROOM) > 40, ink('2010-title', ROOM))
    click(200, 68); nap(1); shot('2011-title-one')
    check("and another one when another window is", differ('2010-title', '2011-title-one', ROOM) > 15, differ('2010-title', '2011-title-one', ROOM))

    bar('type = "search"\nplaceholder = "Find"'); shot('2012-search')
    check("the search button is there", ink('2012-search', '140x44+88+754') > 40, ink('2012-search', '140x44+88+754'))
    before = len(events()); click(125, 776); nap(1.5); shot('2013-search-open')
    check("and opens the start menu", differ('2012-search', '2013-search-open', '900x600+0+150') > 3000, events()[before:])
    vm.press('esc'); vm.move(640, 600); nap(1.5)

    bar('type = "calendar"\nshow_week_numbers = true'); shot('2014-date')
    check("the date is on the bar", ink('2014-date', '240x44+88+754') > 60, ink('2014-date', '240x44+88+754'))
    click(160, 776); nap(0.5); nap(1.5); shot('2015-date-open')
    check("and opens the month", differ('2014-date', '2015-date-open', '1280x740+0+0') > 3000, events()[-4:])
    vm.press('esc'); vm.move(640, 600); nap(1)

    bar('type = "system-monitor"'); nap(3); shot('2016-busy')
    check("the processor and the memory are on the bar", ink('2016-busy', '260x44+88+754') > 100, ink('2016-busy', '260x44+88+754'))
    sh('setsid timeout 9 sh -c "for i in 1 2 3 4; do (while :; do :; done) & done; wait" >/dev/null 2>&1 </dev/null &'); nap(6); shot('2017-busier')
    check("and the numbers follow the work", differ('2016-busy', '2017-busier', '130x44+88+754') > 8, differ('2016-busy', '2017-busier', '130x44+88+754'))

    bar('type = "media"'); nap(3); shot('2018-silent')
    check("nothing is shown while nothing plays", ink('2018-silent', '500x44+88+754') < 5, ink('2018-silent', '500x44+88+754'))
    sh(RT + '(setsid python3 /tmp/wmtest/mpris.py /tmp/wmtest/played >/tmp/wmtest/mpris.out 2>&1 </dev/null &)')
    shown = wait_for(lambda: (nap(1), shot('2019-plays'), ink('2019-plays', '500x44+88+754') > 60)[-1], 15)
    check("a song comes up by itself", shown, sh('cat /tmp/wmtest/mpris.out'))
    # the two buttons are the last bright things of the part
    r = subprocess.run(['magick', f'{SHOTS}/2019-plays.png', '-crop', '600x40+88+756', '+repage', '-colorspace', 'gray', '-threshold', '45%',
                        '-format', '%@', 'info:'], capture_output=True, text=True).stdout
    m = re.match(r'(\d+)x(\d+)\+(\d+)', r)
    end = 88 + int(m[1]) + int(m[3]) if m else 300
    click(end - 6, 776); nap(1.5)
    played = lambda: sh('cat /tmp/wmtest/played 2>/dev/null').split()
    check("Next is told to the player", played()[-1:] == ['Next'], (played(), end))
    click(end - 6 - 34, 776); vm.move(640, 600); nap(1.5); shot('2019b-paused')
    check("and Pause", played()[-1:] == ['PlayPause'], (played(), end))
    sh('pkill -f "^python3 /tmp/wmtest/mpris.py"'); nap(5); shot('2019c-gone')
    check("it goes when the player does", ink('2019c-gone', '500x44+88+754') < 5, ink('2019c-gone', '500x44+88+754'))
    check("no panic", 'panicked' not in sh('cat /tmp/wmtest/shell.log'), sh('tail -5 /tmp/wmtest/shell.log'))
finally:
    sh('pkill -f "^python3 /tmp/wmtest/mpris.py"; rm -f /tmp/wmtest/played')
