# session: start-zshell.sh
# A click on the button of the window in use minimises it, and the next click brings it back with the keyboard. The mark
# of the window in use is test 138-bar-marks-view-menu's. The buttons are where tests 29 and 50 click them.
ONE, TWO = (132, 776), (212, 776)
in_use = lambda n: state(n).get('active') is True
nap(3)
check("TWO is in use at the start", in_use('two') and not in_use('one'), (state('one'), state('two')))
click(*ONE); nap(1.5)
check("a click on ONE's button shows ONE", in_use('one') and not in_use('two'), (state('one'), state('two')))
click(*ONE); nap(1.5); shot('1580-minimised')
check("a second click minimises it", not in_use('one'), state('one'))
click(*ONE); nap(1.5)
check("and a third brings it back", in_use('one'), (state('one'), state('two')))
typ('a'); check("with the keyboard", last('one', 'text').endswith('a'), last('one', 'text'))
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3; grep -i panic /tmp/wmtest/shell.log")
check("no panic", errs.strip() == '', errs)
