# session: start-zshell.sh
# env: ZOHARA_LOGIND_BUS=unix:path=/tmp/no-logind-here
# The power menu (Super+X): opens and closes with the key, Escape, a second Super+X and a click outside, and the shell
# logs it. The shell here is not in its test mode, so a chosen entry really acts: Restart is only asked for and
# given up, Terminal is opened. Sign out, Shut down and a confirmed Restart are not tried.
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
since = lambda mark: events()[mark:]

nap(5)
mark = len(events())
key('meta_l', 'x'); nap(3)
new = since(mark)
check("Super+X opens the power menu", 'power-menu:opened' in new, new[-5:])
shot('681-power-menu')
key('esc'); nap(2)
check("Escape closes it", 'power-menu:closed' in since(mark), since(mark)[-5:])

mark = len(events())
key('meta_l', 'x'); nap(3)
key('meta_l', 'x'); nap(3)
new = since(mark)
check("Super+X opens it and Super+X again closes it", 'power-menu:opened' in new and 'power-menu:closed' in new, new[-5:])

mark = len(events())
key('meta_l', 'x'); nap(3)
pointer = (1100, 700)
click(*pointer); nap(2)
check("a click outside the panel closes it", 'power-menu:closed' in since(mark), since(mark)[-5:])

# Restart asks first, and Cancel has the keyboard: Enter gives up and the menu is back
RESTART, TERMINAL = (130, 676), (130, 396)
mark = len(events())
key('meta_l', 'x'); nap(3); click(*RESTART); nap(2); shot('682-restart-asks')
check("Restart only asks", not any(e.startswith('power:') for e in since(mark)), since(mark)[-5:])
check("and the question is on the screen", pixel('682-restart-asks', 60, 396) != pixel('681-power-menu', 60, 396), pixel('682-restart-asks', 60, 396))
key('ret'); nap(2); shot('683-cancelled')
check("Enter is Cancel: nothing happens", not any(e.startswith('power:') for e in since(mark)), since(mark)[-5:])
click(*TERMINAL); nap(4)
check("Terminal closes the menu and opens a terminal", 'terminal:open' in since(mark) and 'power-menu:closed' in since(mark), since(mark)[-5:])

errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("no panic", errs.strip() == '', errs)
