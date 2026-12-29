# session: start-compositor-shell.sh
# shell: compositor
# sharing: on
# A real browser, as in a call on the web (guest/share.html in Chromium): it goes through the portal to our picker, the
# taskbar names it, pictures keep coming while the shared window grows and shrinks, and the taskbar's Stop ends it with a
# black picture. Needs chromium in the VM; without it the test says so and checks nothing. Chromium asks twice: once for
# its own preview and once more after its "Share" button, and the portal program keeps no window between the two, so the
# person chooses again.
# The browser's buttons are clicked by their places in a 900 x 700 window. NOT TESTED: a real call service, sound.
from sharing import *

CHROMIUM = ("chromium --ozone-platform=wayland --no-first-run --no-default-browser-check --password-store=basic "
            "--use-mock-keychain --disable-gpu --user-data-dir=/tmp/wmtest/chromium --enable-logging=stderr --v=0 "
            "--window-size=900,700 --app=file:///tmp/wmtest/share.html")

def page():
    """What the page said last: `frames N WxH RRGGBB` (its middle), `ended`, ..."""
    return sh("grep -a -o 'SHARE [^\"]*' /tmp/wmtest/chromium.log | tail -1").strip()

def count():
    words = page().split()
    return int(words[2]) if words[1:2] == ["frames"] else 0

def follows(what):
    before = count()
    typ("abc"); nap(3)
    check(f"the browser keeps getting pictures {what}", count() - before > 2, (before, page()))

def browser():
    check("the shell has a bar", wait_for(lambda: any(e.startswith("bar:mapped") for e in events()), 20), events()[-5:])
    sh(BUS + "rm -rf chromium; export XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=Zohara; "
       f"setsid {CHROMIUM} > chromium.log 2>&1 < /dev/null &")
    nap(14)
    click(640, 400); nap(4)         # the page's Share button
    mark = len(events())
    click(598, 143)                 # the browser's "Window" list, which asks the portal
    check("the browser's ask brings our picker", seen("share:asked", mark, 20), events()[mark:])
    nap(1.5); shot("1850-picker")
    choose_window(); nap(5); shot("1851-preview")
    mark = len(events())
    click(839, 545)                 # the browser's own "Share"
    if seen("share:asked", mark, 8):
        nap(1.5); choose_window()
    check("the browser gets pictures", wait_for(lambda: count() > 0, 25), (page(), journal()[-600:]))
    check("the taskbar names the browser", wait_for(lambda: any(e.startswith("sharing:Sharing a window · chrom") for e in events()), 10),
          [e for e in events() if e.startswith("sharing")][-4:])
    size = page().split()[-2]
    click(141, 775); nap(2)         # the shared window (ONE) from the taskbar
    follows("as typed")
    key("meta_l", "up"); nap(3); follows("after the window grew")
    key("meta_l", "down"); nap(3); follows("after it shrank again")
    check("the stream keeps its size", page().split()[-2] == size, (size, page()))
    check("and shows the window, not black", page().split()[-1] != "000000", page())
    shot("1852-sharing")
    click(*stop_place()); nap(3)
    check("Stop ends it", shared_file() == [], shared_file())
    # the portal program cannot tell a program that its share was ended: it is left with a black picture
    check("and those who watch are left with black", wait_for(lambda: page().split()[-1] == "000000", 8), page())
    before = count()
    moving(2)
    check("with nothing more after it", count() - before < 2, (before, page()))
try:
    if "Chromium" in sh("chromium --version 2>&1"):
        browser()
    else:
        print("      chromium is not in the VM: nothing checked", flush=True)
finally:
    sh('pkill -f "[u]ser-data-dir=/tmp/wmtest/chromium"; true')
check("no panic", "panic" not in journal(), journal()[-600:])
