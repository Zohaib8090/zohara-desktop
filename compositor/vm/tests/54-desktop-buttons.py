# session: start-zshell.sh
# env: DESKTOP_BUTTONS=1
# The numbered desktop buttons on the bar (ext-workspace-v1): they show the desktop and go to it when clicked.
nap(3)
vm.move(900, 600); nap(0.3); shot('540-first')
# the accent colour, sampled beside the digit
marked = lambda n: [i for i, x in enumerate((97, 122, 147, 172), 1) if pixel(n, x, 776) == '3584E4']
check("the first desktop is marked", marked('540-first') == [1], [pixel('540-first', x, 776) for x in range(92, 187, 5)])
click(152, 776); nap(1); shot('541-third')
check("a click on 3 goes to the third desktop", marked('541-third') == [3], marked('541-third'))
check("whose windows are none", not state('one').get('active') and not state('two').get('active'), (state('one'), state('two')))
typ('q'); check("and the keys reach nothing", not last('one', 'text').endswith('q') and not last('two', 'text').endswith('q'), (last('one', 'text'), last('two', 'text')))
key('meta_l', '2'); nap(1); shot('542-second'); check("the mark follows the keys", marked('542-second') == [2], marked('542-second'))
click(102, 776); nap(1.5); shot('543-back'); check("and 1 brings the windows back", marked('543-back') == [1] and (state('one').get('active') or state('two').get('active')), (marked('543-back'), state('one'), state('two')))
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3; grep -i panic /tmp/wmtest/shell.log"); check("no panic", errs.strip() == '', errs)
