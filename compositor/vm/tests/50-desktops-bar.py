# session: start-zshell.sh
# With the shell: the bar lists the windows of every desktop, choosing one goes to its desktop, and a notice names it.
events = lambda: sh('cat /tmp/wmtest/events.log').split('\n')
nap(3)
one, two = (132, 776), (212, 776)
vm.move(900, 600); nap(0.3)   # the last run left the pointer on the button: a move to the same spot is no move
click(*one); nap(1); click(*two); nap(1)   # TWO is in use at the start, and a click on its button would minimise it
key('meta_l', 'shift', '2'); nap(1); check("TWO is sent away", state('one').get('active') and not state('two').get('active'), (state('one'), state('two')))
typ('a'); check("and ONE has the keys", last('one', 'text').endswith('a'), last('one', 'text'))
click(*two); nap(1.5); shot('500-there')
check("its button on the bar goes to its desktop", state('two').get('active') and not state('one').get('active'), (state('one'), state('two')))
typ('b'); check("with the keyboard", last('two', 'text').endswith('b'), last('two', 'text'))
check("a notice names the desktop", any(e.startswith('notice desktop Desktop 2') for e in events()), events()[-6:])
vm.press('meta_l', '1'); nap(0.6); shot('501-notice'); nap(0.3); shot('502-notice'); check("and shows it on the screen", any(pixel(n, 640, y) != '1A1C24' for n in ('501-notice', '502-notice') for y in (600, 620, 640, 660, 680)), [pixel('501-notice', 640, y) for y in (600, 620, 640, 660, 680)]); check("and the next one", any(e.startswith('notice desktop Desktop 1') for e in events()), events()[-6:])
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3; grep -i panic /tmp/wmtest/shell.log"); check("no panic", errs.strip() == '', errs)
