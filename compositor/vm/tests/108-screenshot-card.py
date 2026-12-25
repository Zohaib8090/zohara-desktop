# session: start-compositor-shell.sh
# shell: compositor
# After a screenshot (the compositor's own shell, `--shell`): the card with its picture and buttons (the shell logs
# `shot:saved`, `shot:card`, `shot:picture`, `shot:closed`, `shot:copy:done`, `shot:delete:done`, `shot:failed`), its
# place left out of the next picture, the pointer keeping it, Copy, Delete to the trash, the [screenshots] settings, do not
# disturb, Alt+Print for one window, a window kept out of captures, the delayed picture from quick settings and who may
# ask for it, the media buttons on the taskbar's card, and the lock. Where the card is comes from the difference of two
# screenshots, and its buttons are at its bottom; the quick settings choices are at places worked out from the panel
# (look at 1083-choices.png if they miss). A miss fails a check, it cannot pass one.
# Also: a report of a picture from another program is refused, and Delete leaves alone a file that took the name.
# NOT TESTED: Open and Show in folder (no viewer or file manager is assumed), the list's buttons by keyboard, a full
# disk, Super+Shift+S's card (the same path as Print), a real media player, another program's surface named like the card
# (unit test in shots.rs).
import re, subprocess
from drive import HERE, ENV, SHOTS
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
DIR = '$HOME/Pictures/Screenshots'
bus = ENV + ' export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; '
pictures = lambda: [l for l in sh(f'ls -tr {DIR}/*.png 2>/dev/null').split('\n') if l]
journal = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a -i 'screenshot' || true")
locked = lambda: sh('cat /run/user/1000/zohara-locked-wayland-* 2>/dev/null').strip()

def seen(word, mark, seconds=6):
    for _ in range(int(seconds * 4)):
        if any(e.startswith(word) for e in events()[mark:]):
            return True
        nap(0.25)
    return False

def conf(text):
    sh('mkdir -p ~/.config/zohara && cat > ~/.config/zohara/compositor.toml', text.encode()); nap(3)

def latest(name):
    return fetch(f'cat "$(ls -t {DIR}/*.png | head -1)"', name)

def size(path):
    return subprocess.run(['magick', 'identify', '-format', '%wx%h', path], capture_output=True, text=True).stdout

def box(a, b, area='640x452+0+300'):
    # below the test windows' text, whose caret blinks
    left, top = (int(n) for n in area.split('+')[1:])
    r = subprocess.run(['magick', f'{SHOTS}/{a}.png', f'{SHOTS}/{b}.png', '-compose', 'difference', '-composite', '-crop', area, '+repage',
                        '-threshold', '6%', '-format', '%@', 'info:'], capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+)', r.stdout)
    return (int(m.group(3)) + left, int(m.group(4)) + top, int(m.group(1)), int(m.group(2))) if m else (0, 0, 0, 0)

def differ(a, b, b4):
    x, y, w, h = b4
    crop = lambda p, out: subprocess.run(['magick', p, '-crop', f'{w}x{h}+{x}+{y}', '+repage', out])
    crop(a, f'{SHOTS}/1080-a.png'); crop(b, f'{SHOTS}/1080-b.png')
    r = subprocess.run(['magick', 'compare', '-metric', 'AE', '-fuzz', '4%', f'{SHOTS}/1080-a.png', f'{SHOTS}/1080-b.png', 'null:'], capture_output=True, text=True)
    return float((r.stderr.split() or ['1e9'])[0])

def take(*keys):
    """Presses the keys and waits for the shell to hear of the picture; returns the mark in the log."""
    vm.move(900, 300); nap(0.5)
    mark = len(events())
    key(*keys)
    seen('shot:', mark, 8)
    nap(1.5)
    return mark

try:
    sh(f'rm -rf {DIR} ~/shots-test ~/.config/zohara/compositor.toml ~/.local/state/zohara/do-not-disturb; wl-copy --clear 2>/dev/null; true'); nap(2)
    vm.move(900, 300); nap(1); shot('1080-rest')
    mark = take('print')
    check("Print saves one picture", len(pictures()) == 1, (pictures(), journal()[-600:]))
    check("the card comes up with its picture", seen('shot:card', mark, 2) and seen('shot:picture', mark, 4), events()[mark:][-8:])
    shot('1081-card')
    card = box('1080-rest', '1081-card')
    x, y, w, h = card
    check("it stands in the lower left corner", x < 40 and w >= 280 and h >= 220 and y + h <= 752, card)
    first = latest('1081-first.png')
    check("the picture was taken without it", size(first) == '1280x800', size(first))

    mark = take('print')
    # the card is kept by the pointer while the pictures are compared and its buttons used
    vm.move(x + w // 2, y + h // 2)
    check("a second picture is taken while the card is up", len(pictures()) == 2, pictures())
    second = latest('1082-second.png')
    check("and the card is not in it", differ(second, f'{SHOTS}/1080-rest.png', card) < 1500 and differ(second, f'{SHOTS}/1081-card.png', card) > 10000,
          (differ(second, f'{SHOTS}/1080-rest.png', card), differ(second, f'{SHOTS}/1081-card.png', card)))

    # the buttons are the bottom row: Copy first, Delete last
    bottom = y + h - 26
    sh(ENV + ' wl-copy --clear'); nap(1)
    mark = len(events())
    click(x + 34, bottom)
    check("Copy says it worked", seen('shot:copy:done', mark), events()[mark:][-5:])
    same = sh(ENV + f' timeout 5 wl-paste -t image/png | cmp - "$(ls -t {DIR}/*.png | head -1)" && echo same').strip()
    check("and the picture is on the clipboard", same == 'same', same)
    mark = len(events())
    vm.move(x + w // 2, y + h // 2); nap(11)
    check("the card stays while the pointer rests on it", 'shot:closed' not in events()[mark:], events()[mark:][-5:])
    vm.move(900, 300)
    check("and goes some seconds after it left", seen('shot:closed', mark, 12), events()[mark:][-5:])
    same = sh(ENV + ' timeout 5 wl-paste -t image/png | head -c 8 | od -An -c').strip()
    check("the clipboard keeps the picture after the card", 'P   N   G' in same, same)

    mark = take('print')
    seen('shot:picture', mark, 4)
    doomed = pictures()[-1]
    shot('1082-card')
    x, y, w, h = box('1080-rest', '1082-card')
    mark = len(events())
    click(x + w - 40, y + h - 26)
    check("Delete says it worked and the card goes", seen('shot:delete:done', mark) and seen('shot:closed', mark, 3), events()[mark:][-5:])
    name = doomed.rsplit('/', 1)[-1]
    check("the file is gone from the folder and is in the trash",
          doomed not in pictures() and sh(f'test -f ~/.local/share/Trash/files/"{name}" && echo there').strip() == 'there', (doomed, pictures()))

    mark = take('print')
    seen('shot:picture', mark, 4)
    swapped = pictures()[-1]
    shot('1082-swap')
    x, y, w, h = box('1080-rest', '1082-swap')
    sh(f'cp "{swapped}" /tmp/wmtest/swap.png && echo more >> /tmp/wmtest/swap.png && mv /tmp/wmtest/swap.png "{swapped}"')
    mark = len(events())
    click(x + w - 40, y + h - 26)
    check("Delete leaves alone a file that took the picture's name", seen('shot:delete:failed', mark) and swapped in pictures(),
          (events()[mark:][-5:], pictures()))
    vm.move(900, 300); nap(10)

    # another program writes to the shell's socket that it saved a picture: no card, nothing to delete
    code = ("import os,socket; f=os.environ['HOME']+'/Pictures/Screenshots/Screenshot forged.png'; open(f,'w').write('x'); "
            "m=os.stat(f); line=['screenshot','saved','1',f,'','%d %d %d %d'%(m.st_dev,m.st_ino,m.st_size,int(m.st_mtime))]; "
            "socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM).sendto('\\x00'.join(line).encode(), "
            "os.environ['XDG_RUNTIME_DIR']+'/zohara-shell-'+os.environ['WAYLAND_DISPLAY']+'.sock')")
    mark = len(events())
    sh(ENV + f' python3 -c "{code}"'); nap(3)
    check("a report of a picture from another program is refused",
          seen('shot:refused', mark, 1) and not any(e.startswith(('shot:saved', 'shot:card')) for e in events()[mark:]), events()[mark:][-5:])

    sh(f'rm -rf {DIR}')
    conf('[screenshots]\nfolder = "~/shots-test"\ncopy = false\ncard = false\n')
    sh(ENV + ' wl-copy --clear'); nap(1)
    mark = take('print')
    there = sh('ls ~/shots-test/*.png 2>/dev/null | wc -l').strip()
    check("the folder setting is used", there == '1' and pictures() == [], (there, pictures(), sh('ls -la --time-style=full-iso ~/shots-test'), events()[mark:]))
    check("card = false gives no card", seen('shot:saved', mark, 1) and 'shot:card' not in events()[mark:], events()[mark:][-5:])
    clip = sh(ENV + ' timeout 3 wl-paste -l 2>&1').strip()
    check("copy = false leaves the clipboard alone", 'image/png' not in clip, clip)
    conf('[screenshots]\nfolder = "/proc/zohara-no"\n')
    mark = take('print')
    check("a folder that cannot be made falls back to the usual one, and the card comes", len(pictures()) == 1 and seen('shot:card', mark, 2), (pictures(), events()[mark:][-5:]))
    shot('1083-fallback')
    conf('')
    sh(f'chmod 555 {DIR}')
    had = len(pictures())
    mark = take('print')
    check("a folder that cannot be written to is said so", seen('shot:failed', mark, 2) and seen('shot:card', mark, 2) and len(pictures()) == had, events()[mark:][-5:])
    shot('1083-failed')
    sh(f'chmod 755 {DIR}')

    sh('mkdir -p ~/.local/state/zohara && touch ~/.local/state/zohara/do-not-disturb')
    nap(9)
    mark = take('print')
    check("do not disturb: the picture is taken and no card comes", seen('shot:saved', mark, 1) and 'shot:card' not in events()[mark:], events()[mark:][-5:])
    sh('rm -f ~/.local/state/zohara/do-not-disturb')

    sh(f'rm -rf {DIR}')
    mark = take('alt', 'print')
    one = latest('1084-window.png') if pictures() else ''
    w2, h2 = (int(n) for n in size(one).split('x')) if one else (0, 0)
    check("Alt+Print takes the window in use alone", len(pictures()) == 1 and 100 < w2 < 1000 and 50 < h2 < 700, (w2, h2, journal()[-600:]))
    conf('[window_rules]\n"*" = { title = "TWO", hide_from_capture = true }\n')
    had = len(pictures())
    mark = take('alt', 'print')
    check("a window kept out of captures gives no window picture, and that is said", len(pictures()) == had and seen('shot:failed', mark, 2), (pictures(), events()[mark:][-5:]))
    nap(9)
    shot('1085-hidden-screen')
    mark = take('print')
    hidden = latest('1085-hidden.png')
    dark = subprocess.run(['magick', hidden, '-format', '%c', 'histogram:info:'], capture_output=True, text=True).stdout
    count = sum(int(l.split(':')[0]) for l in dark.split('\n') if '#141417' in l.upper())
    check("and is dark in a picture of the screen", count > 50000, count)
    conf('')

    # another program may not ask for a delayed picture
    had = len(pictures())
    code = ("import os,socket; s=socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM); "
            "s.sendto(b'screenshot 0', os.environ['XDG_RUNTIME_DIR']+'/zohara-control-'+os.environ['WAYLAND_DISPLAY'])")
    sh(ENV + f' python3 -c "{code}"'); nap(3)
    check("a request from another program takes nothing", len(pictures()) == had and 'another program' in journal(), (pictures(), journal()[-400:]))

    nap(9)
    key('meta_l', 'a'); nap(4)
    mark = len(events())
    click(1199, 711); nap(2); shot('1086-choices')
    check("the camera button offers the choices", seen('quick:shot-choices', mark, 2), events()[mark:][-5:])
    vm.move(900, 300); nap(0.5); shot('1086-rest')
    had = len(pictures())
    mark = len(events())
    vm.click(1142, 667); nap(1)
    shot('1087-count')
    check("In 3 s counts and has not taken it yet", seen('shot:count 3', mark, 1) and len(pictures()) == had, (events()[mark:][-5:], pictures()))
    nap(5)
    check("then takes it", len(pictures()) == had + 1, (pictures(), events()[mark:][-6:], journal()[-400:]))
    where = box('1086-rest', '1087-count', '400x300+440+200')
    later = latest('1088-later.png')
    check("and the count is not in the picture", where[2] >= 60 and differ(later, f'{SHOTS}/1087-count.png', where) > 2000, (where, differ(later, f'{SHOTS}/1087-count.png', where)))

    # the taskbar's card: a player that is the test windows' own program (they call themselves python3)
    PLAYER = '''import sys
from gi.repository import Gio, GLib
XML = """<node><interface name="org.mpris.MediaPlayer2"><property name="DesktopEntry" type="s" access="read"/></interface>
<interface name="org.mpris.MediaPlayer2.Player"><method name="Play"/><method name="Pause"/><method name="Next"/><method name="Previous"/>
<property name="PlaybackStatus" type="s" access="read"/><property name="CanControl" type="b" access="read"/>
<property name="CanPlay" type="b" access="read"/><property name="CanPause" type="b" access="read"/>
<property name="CanGoNext" type="b" access="read"/><property name="CanGoPrevious" type="b" access="read"/></interface></node>"""
values = {'DesktopEntry': GLib.Variant('s', sys.argv[1]), 'PlaybackStatus': GLib.Variant('s', 'Playing'), 'CanGoPrevious': GLib.Variant('b', False)}
def call(c, sender, path, iface, method, args, inv):
    print(method, flush=True)
    inv.return_value(None)
def get(c, sender, path, iface, name):
    return values.get(name, GLib.Variant('b', True))
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
for i in Gio.DBusNodeInfo.new_for_xml(XML).interfaces:
    bus.register_object('/org/mpris/MediaPlayer2', i, call, get, None)
Gio.bus_own_name_on_connection(bus, 'org.mpris.MediaPlayer2.zoharatest', 0, None, None)
GLib.MainLoop().run()
'''
    sh('cat > /tmp/wmtest/mpris.py', PLAYER.encode())
    def player(entry):
        sh('pkill -f "mpris[.]py"; true'); nap(1)
        sh(bus + f'setsid python3 -u /tmp/wmtest/mpris.py {entry} > /tmp/wmtest/mpris.log 2>&1 < /dev/null &'); nap(2)
    nap(9)
    player('some-other-program')
    vm.move(640, 300); nap(1); shot('1089-rest')
    mark = len(events())
    vm.move(132, 776); nap(4)
    check("another program's player gives the card no buttons", seen('thumbs:opened', mark, 1) and not any(e.startswith('thumbs:media') for e in events()[mark:]), events()[mark:][-6:])
    vm.move(640, 300); nap(2)
    player('python3')
    mark = len(events())
    vm.move(132, 776)
    check("its own player gives pause and next, and no previous", seen('thumbs:media Pause Next', mark, 6), events()[mark:][-6:])
    nap(2); shot('1090-media')
    mx, my, mw, mh = box('1089-rest', '1090-media', '400x452+0+300')
    # two buttons side by side, in the middle of the card's bottom
    vm.move(mx + mw // 2, my + mh // 2); nap(0.5)
    vm.click(mx + mw // 2 + 22, my + mh - 24); nap(2)
    check("Next reaches the player", 'Next' in sh('cat /tmp/wmtest/mpris.log'), ((mx, my, mw, mh), sh('cat /tmp/wmtest/mpris.log')))
    vm.move(640, 300); nap(2)

    mark = take('print')
    check("a card is up before the lock", seen('shot:card', mark, 3), events()[mark:][-5:])
    key('meta_l', 'l'); nap(5)
    check("the screen is locked", locked() == 'on', locked())
    check("the card goes when it locks", seen('shot:closed', mark, 2), events()[mark:][-5:])
    had = len(pictures())
    mark = len(events())
    key('print'); nap(2); key('alt', 'print'); nap(3)
    check("and no picture is taken behind the lock", len(pictures()) == had and not any(e.startswith('shot:') for e in events()[mark:]), (pictures(), events()[mark:][-5:]))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    vm.move(640, 300)
    sh('pkill -f "mpris[.]py"; chmod 755 $HOME/Pictures/Screenshots 2>/dev/null; rm -rf $HOME/Pictures/Screenshots $HOME/shots-test /tmp/wmtest/mpris.py; '
       'rm -f ~/.config/zohara/compositor.toml ~/.local/state/zohara/do-not-disturb')
