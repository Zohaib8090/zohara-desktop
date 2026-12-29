# session: start-compositor-shell.sh
# shell: compositor
# sharing: on
# Sharing one window: a program that asks for windows only is offered no screen, the window is shared alone, also when it
# is covered or minimised. The stream keeps the size it began with: a window that grows is shown smaller and one that
# shrinks stands in the middle, and pictures keep coming after both. When the window closes the share is over: one black
# picture, then nothing, and the sharing program (which crashes when told a share ended) goes on. The window is ONE or
# TWO, the last tile of the picker.
from sharing import *

try:
    check("the picker comes up", share(2), (said(), journal()[-900:])); nap(2); shot("1810-picker")
    done, what = press(["shift", "tab"], ["spc"], ["tab"], ["tab"], ["ret"])
    check("a window is chosen", done and "share:window" in what, what)
    check("the program is told yes and gets a picture", answered(0) and arriving(), (said(), journal()[-600:]))
    check("the compositor says a window is shared", wait_for(lambda: shared_file() == ["window"], 5), shared_file())
    first = (sizes() or ["?"])[-1]
    check("smaller than the screen", first != screen_mode(), first)
    picture("1811-window")
    # both test windows are one colour; whichever was chosen, its middle is not the bare ground
    check("the picture is the window", not near(middle(), "1A1C24"), middle())
    # the shared window is the one at the back (ONE): it is brought forward, and typed into to see that pictures follow
    key("alt", "tab"); nap(1.5)
    def follows(what):
        before = frames()[-1]
        typ("abc"); nap(2)
        check(f"pictures keep coming {what}", frames()[-1] - before > 2 and sizes()[-1] == first, (before, frames()[-1], sizes()[-1], first))
    follows("as typed")
    key("meta_l", "up"); nap(3); follows("after the window grew")
    picture("1812-grown")
    check("the grown window is shown whole, smaller, with black beside it", colour("1812-grown", 280, 2) == "000000" and not near(colour("1812-grown", 280, 180), "000000"),
          (colour("1812-grown", 280, 2), colour("1812-grown", 280, 180)))
    key("meta_l", "down"); nap(3); follows("after it shrank again")
    key("meta_l", "m"); nap(2)
    check("a minimised window's share is not over", "closed" not in said() and shared_file() == ["window"], (said()[-3:], shared_file()))
    for name in ("ONE", "TWO"):
        sh(f"pkill -f 'win[.]py {name}'"); nap(2)
    check("closing the window ends the share", wait_for(lambda: shared_file() == [], 10), (said()[-3:], shared_file()))
    check("the program gets one black picture", wait_for(lambda: middle() == "000000", 10), (middle(), said()[-3:]))
    before = frames()[-1]
    moving(2)
    check("and nothing after it", frames()[-1] - before < 3, (before, frames()[-1]))
    check("the sharing program did not stop", "screen sharing program stopped" not in journal(), journal()[-600:])
finally:
    stop()
check("no panic", "panic" not in journal(), journal()[-600:])
