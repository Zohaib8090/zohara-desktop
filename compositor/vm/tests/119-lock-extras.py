# session: start3.sh
# env: ZOHARA_WALLPAPER=file:///tmp/wmtest/wall/four%20colours.png
# env: ZOHARA_POWER_SUPPLY_DIR=/tmp/wmtest/power
# The lock screen's extras (zohara-lock, with the test-only password service of test 21): the wallpaper behind it, softened
# and dark; the corner's network and battery line, which follows the (made-up) battery; the keyboard layout button, which a
# click moves to the next layout and Super+Space back; the person's own line; the media buttons of a test player
# (guest/mpris.py), which get Previous, PlayPause and Next, with the title only for `media = "full"` and no buttons for
# "off"; a player that answers nothing does not hold up typing or unlocking; a broken wallpaper gives the plain
# background; a wrong password stays locked and says so. Positions are for a 1280x800 screen at scale 1.
# NOT TESTED: the shake of the field (too short for a picture, its steps are unit tested), Caps Lock (there before), the
# network going down, more than one screen, a huge picture, the shell's own Lock entry, which starts the same program.
import os, subprocess
from drive import HERE, ENV, SHOTS

token = open(os.path.join(HERE, 'guest', 'lock-test-token')).read().strip()
CFG = '~/.config/zohara/compositor.toml'
BUS = ENV + ' export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; '
LOG = '/tmp/wmtest/mpris.log'
running = lambda: sh('pgrep -x zohara-lock').strip()
told = lambda: sh(f'cat {LOG} 2>/dev/null').split()

def near(n, x, y, rgb, slack=8):
    p = pixel(n, x, y)
    return len(p) == 6 and all(abs(int(p[i:i + 2], 16) - c) <= slack for i, c in zip((0, 2, 4), rgb))

def count(name, box, *how):
    out = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-crop', box, '+repage', *how, '-format', '%[fx:int(mean*w*h)]', 'info:'], capture_output=True, text=True).stdout
    return int(out or 0)

# light pixels (text), and pixels of exactly one colour
bright = lambda n, box: count(n, box, '-colorspace', 'Gray', '-threshold', '50%')
colour = lambda n, box, hexes: count(n, box, '-fill', 'black', '+opaque', hexes, '-fill', 'white', '-opaque', hexes)

def differs(a, b, box):
    crop = lambda n: ['(', f'{SHOTS}/{n}.png', '-crop', box, '+repage', ')']
    r = subprocess.run(['magick', 'compare', '-metric', 'AE', *crop(a), *crop(b), 'null:'], capture_output=True, text=True)
    return float((r.stderr.split() or ['0'])[0])

CORNER, LAYOUT, MESSAGE = '410x34+640+16', '200x36+1064+16', '700x30+290+142'
BUTTONS, TITLE, FIELD = '268x48+506+736', '600x24+340+710', '340x52+470+475'
BUTTON = '#2C3654'
PREVIOUS, PLAY, NEXT = (548, 760), (640, 760), (732, 760)

def settings(text):
    sh(f'mkdir -p ~/.config/zohara && cat > {CFG}', text.encode()); nap(3.5)

def battery(percent, status):
    sh(f'mkdir -p /tmp/wmtest/power/BAT0 && cd /tmp/wmtest/power/BAT0 && echo Battery > type && echo {percent} > capacity && echo {status} > status')

def player(mode=''):
    sh('pkill -f "mpris[.]py"'); nap(0.5)
    sh(BUS + f'rm -f {LOG}; setsid python3 mpris.py {LOG} {mode} > mpris.out 2>&1 < /dev/null &'); nap(1)

def lock(shotname, wait=4):
    key('meta_l', 'l'); nap(wait); vm.move(300, 650); shot(shotname)

def unlock():
    typ(token); key('ret'); nap(3)

WITH = '[keyboard]\nlayout = "us,de"\n[lock]\nmessage = "If found please ring 0300 1234567"\nmedia = "full"\n'

try:
    sh('sudo sh /tmp/wmtest/lock-test-pam.sh on')
    battery(80, 'Charging'); settings(WITH); player()
    lock('1190-locked')
    check("Super+L shows our lock screen", running() != '', sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | tail -5'))
    corners = (((40, 200), (86, 14, 14)), ((1240, 200), (14, 72, 29)), ((40, 600), (14, 29, 86)), ((1240, 600), (94, 86, 14)))
    check("the desktop's wallpaper is behind it, darkened", all(near('1190-locked', x, y, c) for (x, y), c in corners), [pixel('1190-locked', *p) for p, _ in corners])
    check("the corner says the network and the battery", bright('1190-locked', CORNER) > 150, bright('1190-locked', CORNER))
    check("the person's own line is above the clock", bright('1190-locked', MESSAGE) > 200, bright('1190-locked', MESSAGE))
    check("the player's three buttons are there", colour('1190-locked', BUTTONS, BUTTON) > 8000, colour('1190-locked', BUTTONS, BUTTON))
    check("with its title, as the settings ask", bright('1190-locked', TITLE) > 100, bright('1190-locked', TITLE))

    battery(7, 'Discharging'); nap(7); shot('1191-battery')
    check("the battery line follows the battery", differs('1190-locked', '1191-battery', CORNER) > 30, differs('1190-locked', '1191-battery', CORNER))

    check("two layouts give a layout button", colour('1191-battery', LAYOUT, BUTTON) > 4000, colour('1191-battery', LAYOUT, BUTTON))
    click(1164, 34); vm.move(300, 650); nap(1); shot('1192-german')
    check("a click on it takes the next layout", differs('1191-battery', '1192-german', LAYOUT) > 30, differs('1191-battery', '1192-german', LAYOUT))
    key('meta_l', 'spc'); nap(1); shot('1193-english')
    check("and Super+Space takes it back, also on the lock screen", differs('1191-battery', '1193-english', LAYOUT) < 10, differs('1191-battery', '1193-english', LAYOUT))

    finger(f'tap {PLAY[0]} {PLAY[1]}'); nap(2); shot('1194-paused')
    check("play or pause reaches the player", told() == ['PlayPause'], told())
    check("and the button then says Play", differs('1193-english', '1194-paused', '84x48+598+736') > 30, differs('1193-english', '1194-paused', '84x48+598+736'))
    finger(f'tap {NEXT[0]} {NEXT[1]}'); nap(1); finger(f'tap {PREVIOUS[0]} {PREVIOUS[1]}'); nap(1)
    check("next and previous reach it too", told() == ['PlayPause', 'Next', 'Previous'], told())

    typ('wrong'); key('ret'); nap(5); shot('1195-wrong')
    check("a wrong password stays locked and says so", running() != '' and colour('1195-wrong', '800x60+240+545', '#FF968C') > 30, (running(), colour('1195-wrong', '800x60+240+545', '#FF968C')))
    unlock(); shot('1196-open')
    check("the right password unlocks", running() == '', running())

    settings(WITH.replace('"full"', '"controls"')); lock('1197-controls')
    check("`controls` shows the buttons and no title", colour('1197-controls', BUTTONS, BUTTON) > 8000 and bright('1197-controls', TITLE) < 20, (colour('1197-controls', BUTTONS, BUTTON), bright('1197-controls', TITLE)))
    unlock()
    settings(WITH.replace('"full"', '"off"')); lock('1198-off')
    check("`off` shows no buttons", running() != '' and colour('1198-off', BUTTONS, BUTTON) < 500, colour('1198-off', BUTTONS, BUTTON))
    unlock()

    player('hang'); settings('[lock]\nmedia = "full"\n'); lock('1199-hang')
    typ('abc'); shot('1199b-dots')
    check("a player that answers nothing does not hold up typing", colour('1199b-dots', FIELD, '#FFFFFF') > 90, colour('1199b-dots', FIELD, '#FFFFFF'))
    check("and gets no buttons", colour('1199b-dots', BUTTONS, BUTTON) < 500, colour('1199b-dots', BUTTONS, BUTTON))
    key('esc'); unlock()
    check("nor the unlock", running() == '', running())

    settings('[appearance]\nwallpaper = "/tmp/wmtest/wall/broken.png"\n'); lock('1199c-broken')
    check("a broken wallpaper gives the plain background", running() != '' and near('1199c-broken', 3, 3, (26, 34, 58), 5) and near('1199c-broken', 3, 796, (8, 10, 16), 5), (pixel('1199c-broken', 3, 3), pixel('1199c-broken', 3, 796)))
    unlock()
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3"); check("no panic", errs.strip() == '', errs)
finally:
    sh('sudo sh /tmp/wmtest/lock-test-pam.sh off; pkill -9 -x zohara-lock; pkill -f "mpris[.]py"')
    sh(f'rm -rf {CFG} /tmp/wmtest/power {LOG}')
    nap(0.3)
