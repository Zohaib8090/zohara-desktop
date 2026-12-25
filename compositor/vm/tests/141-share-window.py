# session: start-compositor-shell.sh
# shell: compositor
# sharing: on
# Sharing one window: it is shared alone, also when it is covered or minimised, the pictures take a new size after the
# window did, and closing it ends the share. The window is ONE or TWO, the last tile of the picker.
# Needs in the VM what test 140 needs. NOT RUN YET (25 Dec 2026).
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

try:
    check("the picker comes up", share(2), said()); nap(2); shot("1410-picker")
    done, what = pick(["shift", "tab"], ["ret"])
    # from Cancel, Shift+Tab is the last tile; Enter takes it. Tab goes on to Cancel, and again to Share
    done, what = pick(["tab"], ["tab"], ["ret"])
    check("a window is chosen", done and what[-1] == "share:window", what)
    check("the program is told yes and gets a picture", wait_for(lambda: (frames() or [0])[-1] > 0, 20), (said(), journal()[-600:]))
    first = sizes()[-1]
    check("smaller than the screen", first != sh("cat /sys/class/drm/card*-*/modes | head -1").strip(), first)
    # the last window of the list is the one at the back: the windows are listed from the front
    key("alt", "tab"); nap(1)
    key("meta_l", "up"); nap(3)
    check("the pictures take the window's new size", wait_for(lambda: sizes()[-1] != first, 10), (first, sizes()[-3:]))
    key("meta_l", "down"); key("meta_l", "down"); nap(2)
    check("a minimised window's share is not over", "closed" not in said(), said()[-3:])
    for name in ("ONE", "TWO"):
        sh(f"pkill -f 'win[.]py {name}'"); nap(2)
    check("closing the window ends the share", wait_for(lambda: "closed" in said(), 10), said()[-3:])
finally:
    stop()
check("no panic", "panic" not in journal(), journal()[-600:])
