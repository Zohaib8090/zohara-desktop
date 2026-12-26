# session: start-compositor-shell.sh
# shell: compositor
# sharing: on
# Nobody gets the screen without the picker: an ordinary program is offered no capture (as in test 102) and cannot answer
# the picker; one that calls xdg-desktop-portal-wlr directly, with a screen it names itself (its "restore data", which
# skips the chooser), gets no picture and does not stop sharing for others; the lock closes the picker as a no.
# Needs in the VM what test 161 needs. NOT RUN YET (25 Dec 2026).
import re
BUS = ENV + " export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; "
events = lambda: sh("cat /tmp/wmtest/events.log").splitlines()
said = lambda: sh("cat /tmp/wmtest/sharer.out").splitlines()
journal = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | tail -60")
def seen(word, mark, seconds=10):
    return wait_for(lambda: any(e.startswith(word) for e in events()[mark:]), seconds, 0.25)
def share(types=3):
    """Starts a program that asks to share; true once the picker is up and Share may be pressed."""
    mark = len(events())
    sh(BUS + f"setsid python3 -u sharer.py {types} > sharer.out 2>&1 < /dev/null &")
    up = seen("share:asked", mark); nap(1)
    return up
def pick(*keys):
    """Cancel has the focus. Tab: the first tile; Shift+Tab: the last. Space takes it, and Share is then beside it."""
    mark = len(events())
    for k in keys:
        key(*k)
    return seen("share:", mark), events()[mark:]
frames = lambda: [int(l.split()[1]) for l in said() if l.startswith("frames")]
sizes = lambda: [l.split()[2] for l in said() if l.startswith("frames")]
def moving(seconds=4):
    """Pictures come in while the pointer moves (it is in the picture)."""
    before = (frames() or [0])[-1]
    for i in range(seconds * 4):
        vm.move(300 + 10 * i, 200); nap(0.25)
    nap(1.2)
    return (frames() or [0])[-1] - before
stop = lambda: sh("pkill -f \"[s]harer.py\"; true")

DIRECT = r'''
import sys
from gi.repository import Gio, GLib
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
def call(method, args):
    return bus.call_sync('org.freedesktop.impl.portal.desktop.wlr', '/org/freedesktop/portal/desktop', 'org.freedesktop.impl.portal.ScreenCast', method, args, None, 0, 15000, None).unpack()
at, sess = '/org/freedesktop/portal/desktop/request/x/%s', '/org/freedesktop/portal/desktop/session/x/direct'
try:
    print('create', call('CreateSession', GLib.Variant('(oosa{sv})', (at % 'a', sess, '', {}))))
    restore = GLib.Variant('(suv)', ('wlroots', 1, GLib.Variant('a{sv}', {'output_name': GLib.Variant('s', sys.argv[1])})))
    print('select', call('SelectSources', GLib.Variant('(oosa{sv})', (at % 'b', sess, '', {'types': GLib.Variant('u', 1), 'restore_data': restore}))))
    print('start', call('Start', GLib.Variant('(oossa{sv})', (at % 'c', sess, '', '', {}))))
except GLib.Error as e:
    print('error', e.message)
'''
try:
    check("the shell has a bar", wait_for(lambda: any(e.startswith("bar:mapped") for e in events()), 20), events()[-5:])
    screen = sh("for d in /sys/class/drm/card*-*; do grep -qx connected $d/status && basename $d | cut -d- -f2-; done | head -1").strip()
    mark = len(events())
    sh("cat > /tmp/wmtest/direct.py", DIRECT.encode())
    out = sh(BUS + f"timeout 30 python3 -I direct.py {screen} 2>&1"); nap(3)
    check("a screen named by a program itself brings no picker", not any(e.startswith("share:asked") for e in events()[mark:]), events()[mark:])
    # a stream may be made; the compositor lets no picture into it
    check("and the compositor refuses it", "nobody chose to share" in journal(), (out, journal()[-600:]))
    nap(3)
    check("asking properly still brings the picker", share(), (said(), journal()[-600:]))
    mark = len(events())
    for serial in range(1, 6):
        sh(ENV + f" python3 -I -c \"import os, socket; s = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM); s.sendto(b'share-answer {serial} screen {screen}', '/run/user/1000/zohara-control-' + os.environ['WAYLAND_DISPLAY'])\"")
    nap(2)
    check("another program's answer is not taken", "answer 0" not in said() and "nobody waits for" in journal(), (said(), journal()[-600:]))
    key("meta_l", "l"); nap(3)
    check("the lock closes the picker", seen("share:closed", mark), events()[mark:])
    check("and that is a no", wait_for(lambda: any(l.startswith("answer") for l in said()), 10) and "answer 0" not in said(), said())
finally:
    stop()
    sh("pkill -x zohara-lock; rm -f /tmp/wmtest/direct.py; true")
check("no panic", "panic" not in journal(), journal()[-600:])
