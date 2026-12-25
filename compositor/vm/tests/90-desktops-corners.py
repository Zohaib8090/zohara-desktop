# session: start-zshell.sh
# env: ZOHARA_LOCK=/tmp/wmtest/pretend-lock.sh
# Desktops and corners. The settings file names the desktops Work and Home: Super+2 shows "Home" in the notice, and
# Super+BackSpace goes back to the desktop shown before (and again to Home). Outer corners of the screens do their action
# from `[corners]`: top left shows the desktop (a second visit brings the windows back), top right opens quick settings,
# bottom left opens the start menu. Each acts once per visit: the pointer must leave the corner before it counts again.
# The corner is reached by pushing the pointer against the screen's edge (1279, 0) and (0, 0), (0, 799).
# The lock corner starts a stand-in for the lock program. Not checked here: corners on a second screen, and the names on the taskbar's tooltips (only the buttons' numbers are read, not their tooltips).
events = lambda: sh('cat /tmp/wmtest/events.log').split('\n')
SETTINGS = (b'[desktops]\nnames = ["Work", "Home"]\n\n[corners]\ntop_left = "show-desktop"\n'
            b'top_right = "quick-settings"\nbottom_left = "start-menu"\nbottom_right = "lock"\n')
middle = lambda a, b: [p for p in [(x, y) for x in range(300, 900, 40) for y in range(200, 600, 40)] if pixel(a, *p) != pixel(b, *p)]
def count(word):
    return sum(1 for e in events() if e == word or e.startswith(word + ' '))
sh('mkdir -p ~/.config/zohara && cat > ~/.config/zohara/compositor.toml', SETTINGS)
nap(3)
sh("rm -f /tmp/wmtest/locked; printf '#!/bin/sh\\necho locked >> /tmp/wmtest/locked\\n' > /tmp/wmtest/pretend-lock.sh; chmod +x /tmp/wmtest/pretend-lock.sh")
locks = lambda: sh('cat /tmp/wmtest/locked 2>/dev/null').count('locked')
# both test windows are on the first desktop, so on the second one neither is active
active = lambda: [n for n in ('one', 'two') if state(n).get('active')]
try:
    vm.move(900, 600); nap(0.5)
    # the names: Super+2 says Home, and Super+BackSpace goes back to Work
    key('meta_l', '2'); nap(1)
    check("the desktop's name is in the notice", 'notice desktop Home' in events(), events()[-5:])
    check("and Home is shown", active() == [], active())
    key('meta_l', 'backspace'); nap(1.5)
    check("Super+BackSpace goes back to the desktop shown before", active() == ['two'], active())
    check("and says its name", 'notice desktop Work' in events(), events()[-5:])
    key('meta_l', 'backspace'); nap(1.5)
    check("and the next Super+BackSpace goes back again", active() == [], active())
    key('meta_l', '1'); nap(1.5)
    # top left: the desktop is shown and hidden by visits to the corner
    vm.move(640, 400); nap(0.5); shot('900-before')
    vm.move(0, 0); nap(1.5); shot('901-corner')
    check("the top left corner shows the desktop", len(middle('900-before', '901-corner')) > 0, len(middle('900-before', '901-corner')))
    vm.move(640, 400); nap(1); vm.move(0, 0); nap(1.5); shot('902-again')
    check("a second visit brings the windows back", middle('900-before', '902-again') == [], middle('900-before', '902-again'))
    vm.move(640, 400); nap(1)
    # with a button held the corner does nothing
    vm.move(900, 600); nap(0.3); button(True); nap(0.2); vm.move(400, 100); nap(0.2); vm.move(0, 0); nap(1.5); shot('903-held')
    check("a corner reached with a button held does nothing", middle('900-before', '903-held') == [], middle('900-before', '903-held'))
    button(False); nap(0.5); vm.move(640, 400); nap(1)
    # bottom right: the lock program, once
    vm.move(1279, 799); nap(1.5)
    check("the bottom right corner starts the lock program once", locks() == 1, locks())
    vm.move(640, 400); nap(1)
    # top right: quick settings open, once per visit
    quick = count('quick:drawn')
    vm.move(1279, 0); nap(2)
    check("the top right corner opens quick settings", count('quick:drawn') > quick, events()[-5:])
    key('meta_l', 'a'); nap(1.5)
    vm.move(640, 400); nap(1)
    # bottom left: the start menu; while the pointer stays in the corner it does not open again
    menus = count('menu:opened')
    vm.move(0, 799); nap(2)
    check("the bottom left corner opens the start menu", count('menu:opened') > menus, events()[-5:])
    key('esc'); nap(1.5)
    menus = count('menu:opened')
    # another position inside the same corner: the pointer moves and has not left it
    vm.move(0.4, 798.6); nap(2)
    check("a pointer that stays in the corner does not open it again", count('menu:opened') == menus, events()[-5:])
    vm.move(640, 400); nap(1)
    vm.move(0, 799); nap(2)
    check("a new visit opens it again", count('menu:opened') > menus, events()[-5:])
    key('esc'); nap(1)
    vm.move(640, 400); nap(1)
finally:
    # the settings file this test wrote is removed; a shell still open on quick settings or the menu is closed by hand
    sh('rm -f ~/.config/zohara/compositor.toml')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3"); check("no panic", errs.strip() == '', errs)
