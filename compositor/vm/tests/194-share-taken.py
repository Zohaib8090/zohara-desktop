# session: start-compositor-shell.sh
# shell: compositor
# sharing: on
# The share a person allows goes to the program that asked for it and to no other (guest/taker.py): not to a program that
# calls xdg-desktop-portal-wlr itself while the picker is up, with a screen it names, and not to one that asks to start the
# other program's own session.
from sharing import *

def taker(*args):
    sh("rm -f /tmp/wmtest/go /tmp/wmtest/taker.out")
    sh(BUS + f"setsid python3 -u taker.py {screen} /tmp/wmtest/go {' '.join(args)} > taker.out 2>&1 < /dev/null &")
    wait_for(lambda: "ready" in took(), 15)

def took():
    return sh("cat /tmp/wmtest/taker.out 2>/dev/null").splitlines()

def taken():
    """The colours the other program has in the middle of its pictures: black, or none, is nothing."""
    return {l.split()[1] for l in took() if l.startswith("middle")} - {"000000", "?"}

def go():
    sh("touch /tmp/wmtest/go")
    wait_for(lambda: "queued" in took(), 10)
    nap(1)

def over():
    sh('pkill -f "[t]aker.py"; true')
    stop()

try:
    check("the shell has a bar", wait_for(lambda: any(e.startswith("bar:mapped") for e in events()), 20), events()[-5:])
    screen = sh("for d in /sys/class/drm/card*-*; do grep -qx connected $d/status && basename $d | cut -d- -f2-; done | head -1").strip()

    # its own session, started while the person looks at the other program's picker
    taker()
    check("the program that shares asks and the picker is up", share(), (said(), journal()[-600:]))
    go()
    done, what = choose_screen()
    check("the person chooses the screen", done and answered(0), (what, said()[-6:], journal()[-900:]))
    nap(5); vm.move(300, 200); nap(3)
    check("the program they chose it for gets the screen", arriving() and middle() not in ("000000", "?"), (middle(), said()[-6:], journal()[-900:]))
    check("the other program's own share was made", any(l.startswith("started 0 ") for l in took()), took()[-8:])
    check("and gets none of it", not taken(), (took()[-8:], journal()[-900:]))
    shot("1940-taker")
    press(["esc"]); nap(1)
    over(); nap(5)

    # the other program's own session
    mark = len(events())
    session = "/org/freedesktop/portal/desktop/session/%s/zohara"
    sh("rm -f /tmp/wmtest/go")
    check("asked again, the picker is up", share(), (said(), journal()[-600:]))
    name = sh(BUS + "busctl --user list --no-legend | awk '$1 ~ /^:/ && $3 == \"python3\" {print $1}' | tail -1").strip()
    taker(session % name[1:].replace(".", "_"))
    go()
    done, what = choose_screen()
    nap(5); vm.move(320, 220); nap(3)
    check("a program cannot start another's session and take its share", not taken() and not any(l.startswith("started 0 ") for l in took()),
          (name, what, took()[-8:], said()[-8:], journal()[-900:]))
    check("its call was not passed on", "was not passed on (Start)" in journal(), journal()[-900:])
    check("and the program that asked gets the screen", answered(0) and arriving() and middle() not in ("000000", "?"), (middle(), said()[-6:]))
    press(["esc"]); nap(1)
    over(); nap(3)
finally:
    over()
check("no panic", "panic" not in journal(), journal()[-600:])
