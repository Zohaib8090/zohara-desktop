# session: none
# While something is shared: the taskbar says what, and which program receives it, with Stop; notifications stay quiet
# (critical ones still pop up) unless the setting says otherwise; Stop ends the share at once and sharing works again
# afterwards; over a full-screen window a small sign of its own stands in, and it is not in the shared picture; the picker
# and the sign in light mode. A Plasma session on the VM's other console owns the notification name, so it is stopped
# first. NOT TESTED: a bar at a side or on top, a hiding bar (the same small sign as for a full screen), two screens.
import re
from sharing import *

user = 'export XDG_RUNTIME_DIR=/run/user/1000; '
CONF = '/tmp/wmtest/conf/desktop.toml'

def popups():
    return sum(e.startswith("notifications:popup:") for e in events())

def notify(summary, urgency=1):
    before = popups()
    sh(BUS + f'gdbus call --session --dest org.freedesktop.Notifications --object-path /org/freedesktop/Notifications '
       f'--method org.freedesktop.Notifications.Notify test 0 "" "{summary}" "words" "[]" "{{\'urgency\': <byte {urgency}>}}" 4000')
    nap(2.5)
    return popups() - before

def preset(extra="", mode="dark"):
    text = base.replace('[[bar.part]]\ntype = "clock"', '[[bar.part]]\ntype = "quick-settings"\n\n[[bar.part]]\ntype = "notifications"\n\n[[bar.part]]\ntype = "clock"')
    sh(f'cat > {CONF}', (text.replace('mode = "dark"', f'mode = "{mode}"') + extra).encode())
    nap(5)

try:
    sh(user + 'systemctl --user stop plasma-plasmashell.service'); nap(2)
    session('sh /tmp/wmtest/start-compositor-shell.sh', shell=True, sharing=True)
    base = sh(f'cat {CONF}')
    preset()
    check("before anything is shared there is no sign", not any(e.startswith("sharing:") for e in events()), events()[-8:])
    check("and a notification pops up", notify("Before") == 1, events()[-6:])
    nap(4)
    share(); choose_screen()
    check("the screen is shared", answered(0) and arriving(), (said(), journal()[-600:]))
    check("the taskbar names what and who", wait_for(lambda: any(e.startswith("sharing:Sharing screen · python") for e in events()), 8),
          [e for e in events() if e.startswith("sharing")])
    nap(1); vm.move(640, 500); nap(1); shot("1840-sign-dark")
    check("a notification does not pop up while the screen is shared", notify("Secret") == 0, events()[-8:])
    check("a critical one still does", notify("Battery", 2) == 1, events()[-8:])
    nap(5)
    portal = sh("pgrep -f '^/usr/lib/xdg-desktop-portal-wlr'").split()
    before = frames()[-1]
    click(*stop_place())
    check("Stop ends the share", seen("sharing:stop", 0, 3) and wait_for(lambda: shared_file() == [], 3), (shared_file(), events()[-8:]))
    check("and the sign goes", wait_for(lambda: [e for e in events() if e.startswith("sharing:")][-1] == "sharing:off", 5), [e for e in events() if e.startswith("sharing")][-4:])
    nap(2)
    after = frames()[-1]
    moving(2)
    check("nothing more reaches the program", frames()[-1] == after, (before, after, frames()[-1]))
    print("      the program's last words:", said()[-3:], flush=True)
    check("the sharing program was started again", wait_for(lambda: sh("pgrep -f '^/usr/lib/xdg-desktop-portal-wlr'").split() not in ([], portal), 10), (portal, journal()[-600:]))
    shot("1841-stopped")
    check("after the stop a notification pops up again", notify("After") == 1, events()[-8:])
    stop(); nap(5)

    # a window alone does not show the desktop: nothing is kept quiet
    share(2); choose_window()
    check("after a stop sharing works again", answered(0) and arriving() and wait_for(lambda: shared_file() == ["window"], 5), (said(), shared_file(), journal()[-600:]))
    check("while only a window is shared notifications pop up", notify("Window") == 1, events()[-8:])
    stop(); nap(6)

    # over a full-screen window, which covers the bar
    mark = len(events())
    share(); done, what = choose_screen()
    check("the screen is shared again", done and answered(0) and arriving() and wait_for(lambda: shared_file() == ["screen"], 5),
          (what, said()[-6:], shared_file(), events()[mark:][-12:], journal()[-900:]))
    key("meta_l", "f"); nap(4); vm.move(640, 500); nap(1)
    check("over a full-screen window a sign of its own shows", any(e == "sharing-sign:shown" for e in events()), [e for e in events() if e.startswith("sharing")][-6:])
    shot("1842-fullscreen"); picture("1843-received-fullscreen")
    amber = "B04D00"
    spots = [(x, 45) for x in range(520, 761, 12)]
    check("it is on the screen", any(near(colour("1842-fullscreen", *p), amber) for p in spots), [colour("1842-fullscreen", *p) for p in spots][:6])
    check("and not in what is shared", not any(near(colour("1843-received-fullscreen", *p), amber) for p in spots), [colour("1843-received-fullscreen", *p) for p in spots][:6])
    key("meta_l", "f"); nap(3)
    check("and it goes with the full screen", [e for e in events() if e.startswith("sharing-sign:")][-1:] == ["sharing-sign:hidden"], [e for e in events() if e.startswith("sharing-sign")])
    stop(); nap(5)

    preset("\n[notifications]\nquiet_sharing = false\n")
    share(); choose_screen(); arriving(); nap(2)
    check("with the setting off a notification pops up while shared", notify("Shown") == 1, events()[-8:])
    stop(); nap(5)

    preset(mode="light")
    share(); nap(1); shot("1844-picker-light")
    choose_screen(); arriving(); nap(3); vm.move(640, 500); nap(1); shot("1845-sign-light")
    stop(); nap(2)
finally:
    stop()
    sh(user + 'systemctl --user start plasma-plasmashell.service; true')
check("no panic", "panic" not in journal(), journal()[-600:])
