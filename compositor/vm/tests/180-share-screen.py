# session: start-compositor-shell.sh
# shell: compositor
# sharing: on
# Sharing a screen, as a call does it (guest/sharer.py): the portal offers screens and windows, the picker comes up, Escape
# is a no, a chosen screen's pictures arrive through PipeWire with the screen's size and content, the compositor says it is
# shared, and the share waits while another console is in front and goes on afterwards. It asks again every time, also
# for a program that brings back the token the portal gave it to remember the choice: nothing is sent until the yes.
# NOT TESTED: a real call, a browser or OBS, two screens, a turned or scaled screen, 4K.
from sharing import *

try:
    check("the sharing program runs, started by the compositor", sh("ps -o ppid= -p $(pgrep -f '^/usr/lib/xdg-desktop-portal-wlr')").split() == sh("pgrep -nf '[z]ohara-session --drm'").split(), journal()[-600:])
    check("the shell has a bar", wait_for(lambda: any(e.startswith("bar:mapped") for e in events()), 20), events()[-5:])
    check("a program's ask brings the picker", share(), (said(), journal()[-900:])); shot("1800-picker")
    check("the portal offers screens and windows", "sources 3" in said(), said())
    done, what = press(["esc"])
    check("Escape is a no", done and "share:none" in what and answered(1), (what, said()))
    check("and nothing is shared", shared_file() == [], shared_file())
    stop()
    share()
    done, what = choose_screen()
    check("the screen is chosen with the keyboard", done and "share:screen" in what, what)
    check("and the program is told yes", answered(0), (said(), journal()[-600:]))
    check("pictures arrive", arriving(), said()[-6:])
    check("the compositor says a screen is shared", wait_for(lambda: shared_file() == ["screen"], 5), shared_file())
    got = moving()
    check("and go on while something moves, at most 30 a second", 10 < got < 200, got)
    check("they have the screen's size", (sizes() or ["?"])[-1] == screen_mode(), (sizes()[-1:], screen_mode()))
    vm.move(20, 300); nap(3); shot("1801-sharing"); picture("1802-received")
    check("what arrives is the screen: the same bare ground, window and bar",
          all(near(colour("1801-sharing", x, y), colour("1802-received", x, y)) for x, y in ((640, 560), (392, 300), (640, 776), (60, 100))),
          [(colour("1801-sharing", x, y), colour("1802-received", x, y)) for x, y in ((640, 560), (392, 300), (640, 776), (60, 100))])
    before = frames()[-1]
    sh("sudo chvt 1"); nap(4)
    dark = frames()[-1]
    sh("sudo chvt 3"); nap(3)
    check("with another console in front nothing is sent", dark - before < 40, (before, dark))
    check("the share is not over", "closed" not in said(), said()[-3:])
    check("and goes on afterwards", moving() > 10, said()[-3:])
    stop()
    check("the program ending ends the share", wait_for(lambda: shared_file() == [], 10), shared_file())
    token = [l.split()[1] for l in said() if l.startswith("token")]
    check("the portal gave a token to remember the choice", bool(token), said()[:6])
    check("a program that brings it back is asked about all the same", share(3, token[0] if token else ""), (said(), journal()[-600:]))
    shot("1803-asked-again"); nap(2)
    check("and gets plain black and nothing else before the yes", middle() in ("000000", "?") and shared_file() == [], (said(), shared_file()))
    done, what = choose_screen()
    check("after the yes it gets the screen", done and "share:screen" in what and wait_for(lambda: middle() not in ("000000", "?"), 15) and shared_file() == ["screen"], (what, said()[-6:], journal()[-600:]))
    check("and the sharing program is still the same one", "screen sharing program stopped" not in journal(), journal()[-600:])
    stop(); nap(2)
    check("asked again, a no leaves it with nothing", share(3, token[0] if token else "") and press(["esc"])[0] and "share:none" in events()[-3:] and shared_file() == [] and middle() in ("000000", "?"),
          (said(), shared_file(), events()[-4:]))
    stop()
finally:
    stop()
check("no panic", "panic" not in journal(), journal()[-600:])
