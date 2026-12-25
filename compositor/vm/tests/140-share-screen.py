# session: start-compositor-shell.sh
# shell: compositor
# sharing: on
# Sharing a screen, as a call does it (guest/sharer.py): the portal offers screens and windows, the picker comes up, Escape
# is a no, a chosen screen's pictures arrive through PipeWire, and the share waits while another console is in front and
# goes on afterwards.
# Needs in the VM: xdg-desktop-portal, xdg-desktop-portal-wlr, pipewire, wireplumber, gst-plugin-pipewire, gst-python.
# NOT RUN YET: written on a machine without this VM (25 Dec 2026). NOT TESTED: a real call or OBS, two screens, 4K.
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
    check("the sharing program runs, started by the compositor", sh("ps -o ppid= -C xdg-desktop-portal-wlr").split() == sh("pgrep -nx zohara-session").split(), journal()[-600:])
    check("the shell has a bar", wait_for(lambda: any(e.startswith("bar:mapped") for e in events()), 20), events()[-5:])
    check("a program's ask brings the picker", share(), said()); shot("1400-picker")
    check("the portal offers screens and windows", "sources 3" in said(), said())
    done, what = pick(["esc"])
    check("Escape is a no", done and what[-1] == "share:none" and wait_for(lambda: "answer 0" not in said() and any(l.startswith("answer") for l in said()), 10), (what, said()))
    stop()
    share()
    # Tab goes from Cancel round to the first tile, the screen; Shift+Tab goes back round to Share
    done, what = pick(["tab"], ["spc"], ["shift", "tab"], ["ret"])
    check("the screen is chosen with the keyboard", done and what[-1] == "share:screen", what)
    check("and the program is told yes", wait_for(lambda: "answer 0" in said(), 10), (said(), journal()[-600:]))
    check("pictures arrive", wait_for(lambda: (frames() or [0])[-1] > 0, 15), said()[-4:])
    got = moving()
    check("and go on while something moves, at most 30 a second", 10 < got < 200, got)
    mode = sh("cat /sys/class/drm/card*-*/modes | head -1").strip()
    check("they have the screen's size", (sizes() or ["?"])[-1] == mode, (sizes()[-1:], mode))
    before = frames()[-1]
    sh("sudo chvt 1"); nap(4)
    dark = frames()[-1]
    sh("sudo chvt 3"); nap(3)
    check("with another console in front nothing is sent", dark - before < 10, (before, dark))
    check("the share is not over", "closed" not in said(), said()[-3:])
    check("and goes on afterwards", moving() > 10, said()[-3:])
finally:
    stop()
check("no panic", "panic" not in journal(), journal()[-600:])
