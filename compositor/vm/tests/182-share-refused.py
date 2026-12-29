# session: start-compositor-shell.sh
# shell: compositor
# sharing: on
# Nobody gets the screen without the picker. A program that calls xdg-desktop-portal-wlr directly, with a screen it names
# itself (its "restore data", which skips the chooser), gets the picker all the same and, at a no, nothing; another program cannot bring the picker up, answer
# it or stop a share; the lock closes the picker as a no; and behind the lock a share shows plain black, neither the lock
# screen nor what is behind it, and goes on after the unlock (a password service of the test's own in the VM).
from sharing import *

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

def send(line):
    """A request on the control socket from a program that is not the shell."""
    sh(ENV + f" python3 -I -c \"import os, socket; s = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM); s.sendto(b'{line}', '/run/user/1000/zohara-control-' + os.environ['WAYLAND_DISPLAY'])\"")

try:
    check("the shell has a bar", wait_for(lambda: any(e.startswith("bar:mapped") for e in events()), 20), events()[-5:])
    screen = sh("for d in /sys/class/drm/card*-*; do grep -qx connected $d/status && basename $d | cut -d- -f2-; done | head -1").strip()
    mark = len(events())
    sh("cat > /tmp/wmtest/direct.py", DIRECT.encode())
    out = sh(BUS + f"timeout 30 python3 -I direct.py {screen} 2>&1"); nap(3)
    # the chooser is skipped, but the person is still asked before anything is sent
    check("a screen named by a program itself brings the picker all the same", seen("share:asked", mark), (out, events()[mark:], journal()[-600:]))
    check("and nothing is shared meanwhile", shared_file() == [], shared_file())
    nap(1); done, what = press(["esc"])
    check("and Escape leaves it with nothing", done and "share:none" in what and shared_file() == [], (what, shared_file()))
    nap(2)
    mark = len(events())
    send("share-pick screen window"); nap(3)
    check("another program cannot bring up the picker", not any(e.startswith("share:asked") for e in events()[mark:]) and "asked for the picker" in journal(), (events()[mark:], journal()[-600:]))
    check("asking properly still brings the picker", share(), (said(), journal()[-600:]))
    for serial in range(1, 8):
        send(f"share-answer {serial} screen {screen}")
    nap(2)
    check("another program's answer is not taken", not any(l.startswith("answer") for l in said()) and "nobody waits for" in journal(), (said(), journal()[-600:]))
    mark = len(events())
    key("meta_l", "l"); nap(3)
    check("the lock closes the picker", seen("share:closed", mark), events()[mark:])
    check("and that is a no", answered(1), said())
    stop()
    # the unlock: a password service that knows one made-up password, in this VM only
    sh("sudo sh /tmp/wmtest/lock-test-pam.sh on")
    token = sh("cat /tmp/wmtest/lock-test-token").strip()
    typ(token); key("ret"); nap(3)
    share(); choose_screen()
    check("after the unlock sharing works", answered(0) and arriving(), (said(), journal()[-600:]))
    send("share-stop"); nap(2)
    check("another program cannot stop a share", shared_file() == ["screen"] and "only the shell may stop" in journal(), (shared_file(), journal()[-600:]))
    vm.move(20, 300); nap(2)
    check("the picture is not black before the lock", middle() != "000000", middle())
    key("meta_l", "l"); nap(5); shot("1820-locked")
    check("behind the lock the share shows black", middle() == "000000", (middle(), said()[-4:]))
    picture("1821-received-locked")
    check("all of it", len({colour("1821-received-locked", x, y) for x in range(5, 1280, 91) for y in range(5, 800, 61)}) == 1
          and colour("1821-received-locked", 640, 400) == "000000", colour("1821-received-locked", 640, 400))
    before = frames()[-1]
    typ("abc"); nap(3)
    check("nothing of the lock screen is sent while a password is typed", frames()[-1] - before < 3, (before, frames()[-1]))
    key("ctrl", "a"); key("backspace"); typ(""); key("esc"); nap(1)
    typ(token); key("ret"); nap(4)
    vm.move(300, 200); nap(3)
    check("and the share goes on after the unlock", middle() != "000000" and "closed" not in said(), (middle(), said()[-4:]))
finally:
    stop()
    sh("sudo sh /tmp/wmtest/lock-test-pam.sh off; sudo pkill -x zohara-lock; rm -f /tmp/wmtest/direct.py; true")
check("no panic", "panic" not in journal(), journal()[-600:])
