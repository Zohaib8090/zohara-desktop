# session: start-compositor-shell.sh
# shell: compositor
# sharing: on
# Sharing a part of the screen: the picker offers it beside the screen, the person draws the area (the screenshot
# chooser with two buttons of its own), the program receives a picture of that size and content and nothing outside it, an
# amber frame on the screen (not in the picture) shows what is shared, and Escape while drawing is a no.
# NOT TESTED: drawing with a finger, a second screen, a turned or scaled screen, a real call.
from sharing import *

try:
    check("the shell has a bar", wait_for(lambda: any(e.startswith("bar:mapped") for e in events()), 20), events()[-5:])
    check("the picker comes up", share(1), (said(), journal()[-900:])); shot("1830-picker")
    done, what = choose_part()
    check("a part of the screen is chosen", done and "share:area" in what, what)
    nap(1.5); shot("1831-chooser")
    check("nothing is answered yet", not any(l.startswith("answer") for l in said()), said())
    key("esc"); nap(1)
    check("Escape while drawing is a no", answered(1) and shared_file() == [], (said(), shared_file()))
    stop()
    share(1); choose_part(); nap(1)
    drag(200, 150, 600, 450); nap(1); shot("1832-drawn")
    key("ret")
    check("the program is told yes and gets a picture", answered(0) and arriving(), (said(), journal()[-900:]))
    check("the compositor says a part is shared", wait_for(lambda: shared_file() == ["area"], 5), shared_file())
    check("the picture has the size of the part", wait_for(lambda: sizes()[-1] == "400x300", 10), sizes()[-3:])
    vm.move(900, 600); nap(3); shot("1833-sharing-part"); picture("1834-received-part")
    spots = ((10, 10), (200, 150), (390, 290), (100, 250))
    check("what arrives is that part of the screen",
          all(near(colour("1833-sharing-part", 200 + x, 150 + y), colour("1834-received-part", x, y)) for x, y in spots),
          [(colour("1833-sharing-part", 200 + x, 150 + y), colour("1834-received-part", x, y)) for x, y in spots])
    amber = "F27A0D"
    check("an amber frame on the screen shows what is shared",
          all(near(colour("1833-sharing-part", x, y), amber) for x, y in ((198, 300), (601, 300), (400, 148), (400, 451))),
          [colour("1833-sharing-part", x, y) for x, y in ((198, 300), (601, 300), (400, 148), (400, 451))])
    check("the frame is not in the picture", not any(near(colour("1834-received-part", x, y), amber) for x, y in ((0, 150), (399, 150), (200, 0), (200, 299))),
          [colour("1834-received-part", x, y) for x, y in ((0, 150), (399, 150), (200, 0), (200, 299))])
    stop()
    check("the frame goes with the share", wait_for(lambda: shared_file() == [], 10), shared_file())
    nap(1); shot("1835-after")
    check("and is not left on the screen", not near(colour("1835-after", 198, 300), amber), colour("1835-after", 198, 300))
finally:
    stop()
check("no panic", "panic" not in journal(), journal()[-600:])
