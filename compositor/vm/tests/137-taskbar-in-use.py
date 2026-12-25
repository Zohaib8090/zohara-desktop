# session: start-zshell.sh
# The taskbar shows which window is in use, and a click on that window's button minimises it; the next click brings it
# back. The buttons are where tests 29 and 50 click them. NOT RUN yet.
ONE, TWO = (90, 776), (170, 776)
events = lambda: sh('cat /tmp/wmtest/events.log').split('\n')
in_use = lambda n: state(n).get('active') is True
def light(name, x):
    # a spot of the button beside its picture and words, with the pointer away
    vm.move(900, 500); nap(1); shot(name); return pixel(name, x, 764)
nap(3)
check("TWO is in use at the start, and the shell says so", in_use('two') and 'taskbar:in-use:TWO' in events(), events()[-6:])
first = (light('1370-two', 62), pixel('1370-two', 140, 764))
check("its button looks different from ONE's", first[0] != first[1], first)
click(*ONE); nap(1.5)
check("a click on ONE's button shows ONE", in_use('one') and not in_use('two'), (state('one'), state('two')))
second = (light('1371-one', 62), pixel('1371-one', 140, 764))
check("and the mark goes over to it", second == (first[1], first[0]), (first, second))
click(*ONE); nap(1.5); shot('1372-minimised')
check("a second click minimises it", not in_use('one'), state('one'))
click(*ONE); nap(1.5)
check("and a third brings it back", in_use('one'), (state('one'), state('two')))
typ('a'); check("with the keyboard", last('one', 'text').endswith('a'), last('one', 'text'))
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3; grep -i panic /tmp/wmtest/shell.log")
check("no panic", errs.strip() == '', errs)
