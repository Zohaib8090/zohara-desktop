# session: none
# Step 2, tablet mode and the notices. A pretend lid switch (uinput SW_TABLET_MODE, as test 95 does for the lid) folds
# the computer: a window opened then is maximised and the taskbar is taller; folded flat
# again, the new window goes back. The control socket does the same without the switch. A finger held on a task button
# opens its menu. With the German layout the on-screen keyboard has AltGr (AltGr and q type @) and its floating shape is
# dragged by its handle, the place kept. A media key shows the title of a pretend player, not when [notices] media is off,
# and without the title when the screen is locked. A change of desktop says its name unless switched off.
# The VM's own keyboard may count as built in, and libinput then ignores it while folded: no key is pressed while folded.
# NOT TESTED: that the built-in keyboard and touchpad are ignored when folded (libinput does that for built-in devices),
# the quick settings tile and the sizes of its targets (no picture is read), dialogs not maximised (unit test), a finger
# held on a start menu entry, the touchpad and keyboard light keys (the VM has neither), Caps and Num Lock, microphone,
# larger title bars (the test windows draw their own; unit test), and a notice on a second screen.
from drive import HERE, ENV

events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
facts = lambda: sh('cat /run/user/1000/zohara-tablet-wayland-* 2>/dev/null; true')
locked = lambda: sh('cat /run/user/1000/zohara-locked-wayland-* 2>/dev/null; true').strip()
bus = ENV + ' export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; '
place = lambda: sh('cat ~/.local/state/zohara/keyboard-place.txt 2>/dev/null; true').split()

def conf(text):
    sh('mkdir -p ~/.config/zohara && cat > ~/.config/zohara/compositor.toml', text.encode()); nap(3)

def fold(word):
    sh(f'echo {word} > /tmp/zt122/switch'); nap(4)

def ask(word):
    code = ("import os,socket; socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM).sendto(b'tablet " + word +
            "', os.environ['XDG_RUNTIME_DIR']+'/zohara-control-'+os.environ['WAYLAND_DISPLAY'])")
    sh(ENV + f' python3 -c "{code}"'); nap(3)

# the VM's own keyboard has no media keys
press = lambda name: sh(f'sudo python3 /tmp/wmtest/hotkey.py {name}')

def said(mark, word):
    return [e for e in events()[mark:] if e.startswith(word)]

PLAYER = '''from gi.repository import Gio, GLib
XML = """<node><interface name="org.mpris.MediaPlayer2.Player"><method name="PlayPause"/><method name="Next"/>
<property name="PlaybackStatus" type="s" access="read"/><property name="Metadata" type="a{sv}" access="read"/>
</interface></node>"""
def call(c, sender, path, iface, method, args, inv):
    inv.return_value(None)
def get(c, sender, path, iface, name):
    if name == 'Metadata':
        return GLib.Variant('a{sv}', {'xesam:title': GLib.Variant('s', 'Zebra Crossing')})
    return GLib.Variant('s', 'Playing')
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
for i in Gio.DBusNodeInfo.new_for_xml(XML).interfaces:
    bus.register_object('/org/mpris/MediaPlayer2', i, call, get, None)
Gio.bus_own_name_on_connection(bus, 'org.mpris.MediaPlayer2.zoharatest', 0, None, None)
GLib.MainLoop().run()
'''

try:
    sh('rm -f ~/.config/zohara/compositor.toml ~/.local/state/zohara/keyboard-shape.txt ~/.local/state/zohara/keyboard-place.txt')
    conf('[keyboard]\nlayout = "de"\n')
    session('sh /tmp/wmtest/start-compositor-shell.sh', shell=True); nap(4)
    check("the compositor says there is a touchscreen and no tablet mode", facts() == 'tablet off\ntouch yes\n', facts())
    check("no notice at the start of the session", not said(0, 'notice') and not said(0, 'osd'), events()[-10:])

    # AltGr on the German layout: a tap in the field of TWO brings the keyboard
    finger('tap 396 224'); nap(3); shot('1220-keyboard')
    finger('tap 763 660'); finger('tap 61 486'); nap(2); shot('1221-altgr')
    check("AltGr and q type @", last('two', 'text').endswith('@'), (log('two')[-3:], 'see 1220-keyboard.png'))
    # the Shape key makes it float, then the handle is dragged up and to the left
    finger('tap 324 718'); nap(3); shot('1222-floating')
    finger('drag 1024 438 624 238 20'); nap(3); shot('1223-dragged')
    now = place()
    check("the floating keyboard is dragged and its place kept", len(now) == 2 and 360 <= int(now[0]) <= 440 and 170 <= int(now[1]) <= 230,
          (now, 'see 1222-floating.png'))
    key('meta_l', 'ctrl', 'o'); nap(3)

    # a finger held on a task button
    mark = len(events())
    finger('hold 132 776'); nap(1.5); finger('up'); nap(2)
    check("a finger held on a task button opens its menu", len(said(mark, 'taskmenu:opened')) == 1, events()[mark:][-6:])
    finger('tap 900 300'); nap(2)

    # TWO takes the keyboard again, by the mouse so that the on-screen keyboard stays away
    click(396, 224); nap(2)
    key('meta_l', 'up'); nap(3)
    before = state('two')
    check("TWO is maximised", before.get('max') is True, before)

    sh('sudo pkill -f "^python3 /tmp/wmtest/tabletsw[.]py"; sudo rm -rf /tmp/zt122; mkdir -p /tmp/zt122')
    sh('sudo sh -c "setsid python3 /tmp/wmtest/tabletsw.py /tmp/zt122/switch >/tmp/zt122/err 2>&1 </dev/null &"'); nap(4)
    fold('fold')
    check("the folded switch turns tablet mode on", facts().startswith('tablet on'), (facts(), sh('cat /tmp/zt122/err')))
    check("the taskbar grows, so a maximised window has less room", 0 < state('two').get('h', 0) < before.get('h', 0),
          (before, state('two')))
    sh(ENV + ' setsid python3 -u win.py THREE > three.log 2>&1 < /dev/null &'); nap(6); shot('1224-tablet')
    check("a new window opens maximised", state('three').get('max') is True, state('three'))
    fold('flat')
    check("flat again, tablet mode is off", facts().startswith('tablet off'), facts())
    three = state('three')
    check("the new window goes back to a size of its own", three.get('max') is False and three.get('w', 9999) < 800, three)
    check("a window maximised by hand stays maximised", state('two').get('max') is True and state('two').get('h') == before.get('h'),
          (before, state('two')))
    ask('on')
    check("a request on the control socket turns it on", facts().startswith('tablet on'), facts())
    ask('auto')
    check("and auto gives it back to the switch", facts().startswith('tablet off'), facts())

    # notices
    mark = len(events())
    key('meta_l', 'ctrl', 'right'); nap(3)
    check("a change of desktop says its name", len(said(mark, 'notice desktop')) == 1, events()[mark:][-6:])
    key('meta_l', 'ctrl', 'left'); nap(3)
    sh('cat > /tmp/wmtest/player.py', PLAYER.encode())
    sh(bus + 'setsid python3 -u player.py > player.log 2>&1 < /dev/null &'); nap(3)
    mark = len(events())
    press('playpause'); nap(4); shot('1225-media')
    check("a media key shows the title and the state", said(mark, 'notice media') == ['notice media playing Zebra Crossing'],
          (events()[mark:][-6:], sh('cat /tmp/wmtest/player.log')))
    conf('[notices]\nmedia = false\ndesktop = false\n')
    mark = len(events())
    press('playpause'); nap(4); key('meta_l', 'ctrl', 'right'); nap(3); key('meta_l', 'ctrl', 'left'); nap(3)
    check("a notice switched off is not shown", not said(mark, 'notice media') and not said(mark, 'notice desktop'), events()[mark:][-6:])
    conf('')
    key('meta_l', 'l'); nap(5)
    check("the screen is locked", locked() == 'on', locked())
    mark = len(events())
    press('playpause'); nap(4)
    lines = said(mark, 'notice media')
    check("no title is told while locked", lines == ['notice media playing'], (lines, events()[mark:][-6:]))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3; true")
    check("no panic", errs.strip() == '', errs)
finally:
    finger('up')
    sh('sudo pkill -f "^python3 /tmp/wmtest/tabletsw[.]py"; pkill -f "player[.]py"; pkill -f "win[.]py THREE"; true')
    sh('rm -rf /tmp/zt122; rm -f ~/.config/zohara/compositor.toml ~/.local/state/zohara/keyboard-shape.txt '
       '~/.local/state/zohara/keyboard-place.txt')
