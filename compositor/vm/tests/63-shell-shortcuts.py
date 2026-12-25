# session: start-zshell.sh
# The keys that open the shell's parts: Super pressed alone opens the start menu (not when another key came with it),
# Super+A opens quick settings, Super+Shift+N the notification list. Caps Lock and Num Lock are named on the screen when
# they change, and with two keyboard layouts the layout is named too. Nothing is named on the lock screen.
# What the notices look like is only seen on a real screen; here the shell's event log is read.
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
conf = '/home/tester/.config/zohara/compositor.toml'
since = lambda mark: events()[mark:]

nap(5)
mark = len(events())
key('meta_l'); nap(3)
new = since(mark)
check("Super alone opens the start menu", any(e.startswith('menu:open') for e in new), new[-6:])
mark = len(events())
key('meta_l'); nap(3)
new = since(mark)
check("and Super alone again closes it", any(e.startswith('menu:clos') for e in new), new[-6:])

mark = len(events())
key('meta_l', 'e'); nap(3)
new = since(mark)
check("Super with another key does not open the start menu", not any(e.startswith('menu:open') for e in new), new[-6:])
key('esc'); nap(2)

mark = len(events())
key('meta_l', 'a'); nap(3)
new = since(mark)
check("Super+A opens quick settings", 'quick:drawn' in new, new[-6:])
key('meta_l', 'a'); nap(3)
check("and closes them again", 'quick:closed' in since(mark), since(mark)[-6:])

mark = len(events())
key('meta_l', 'shift', 'n'); nap(3)
new = since(mark)
check("Super+Shift+N opens the notification list", any(e.startswith('notifications:') for e in new), new[-6:])
key('meta_l', 'shift', 'n'); nap(2)
mark = len(events())
key('meta_l', 'n'); nap(2)
check("Super+N does not open the notification list", not any(e.startswith('notifications:') for e in since(mark)), since(mark)[-6:])

mark = len(events())
key('caps_lock'); nap(2)
check("Caps Lock is named when it comes on", 'notice caps 1' in since(mark), since(mark)[-4:])
key('caps_lock'); nap(2)
check("and when it goes off", 'notice caps 0' in since(mark), since(mark)[-4:])
mark = len(events())
key('num_lock'); nap(2)
check("Num Lock is named", 'notice num 0' in since(mark) or 'notice num 1' in since(mark), since(mark)[-4:])
key('num_lock'); nap(2)

sh(f'mkdir -p /home/tester/.config/zohara; printf "[keyboard]\\nlayout = \\"us,pk\\"\\noptions = \\"grp:alt_shift_toggle\\"\\n" > {conf}')
nap(4)
mark = len(events())
key('alt', 'shift'); nap(2)
check("with two layouts, a change names the layout", any(e.startswith('notice layout ') for e in since(mark)), since(mark)[-4:])
key('alt', 'shift'); nap(2)
sh(f'rm -f {conf}'); nap(4)

errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -iE 'panic|cannot show|cannot toggle' | tail -3")
check("no panics, nothing refused", not errs.strip(), errs)

mark = len(events())
key('meta_l', 'l'); nap(4)
key('caps_lock'); nap(2)
check("nothing is named on the lock screen", 'notice caps 1' not in since(mark) and 'notice caps 0' not in since(mark), since(mark)[-4:])
