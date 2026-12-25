# session: start.sh
# The window list for taskbars.
sh(ENV + " setsid python3 -u taskbar.py /tmp/wmtest/tb.fifo > tb.log 2>&1 < /dev/null &"); nap(3)
tb = lambda: sh('cat /tmp/wmtest/tb.log').splitlines()
def window(t):
    l = [x for x in tb() if x.startswith(f'tb window {t} ')]
    return l[-1].split('states=')[1] if l else None
def do(c): sh(f"echo '{c}' > /tmp/wmtest/tb.fifo"); nap(1.5)
check("both windows are listed, the front one active", window('TWO') == 'activated' and window('ONE') == '', tb())
check("the standard list names them too", 'ext window ONE' in tb() and 'ext window TWO' in tb(), tb())
do('activate ONE'); check("a taskbar can bring a window forward", state('one').get('active') and window('ONE') == 'activated' and window('TWO') == '', (tb()[-4:], state('one')))
typ('a'); check("and it gets the keyboard", last('one', 'text').endswith('a'), last('one', 'text'))
do('min ONE'); shot('90-tbmin'); check("minimise from the taskbar", 'minimized' in window('ONE') and window('TWO') == 'activated', tb()[-4:])
do('activate ONE'); check("activating a minimised window brings it back", window('ONE') == 'activated' and state('one').get('active'), tb()[-4:])
do('min ONE'); do('unmin ONE'); check("unminimise brings it back", window('ONE') == 'activated', tb()[-4:])
do('max ONE'); check("maximise from the taskbar", state('one').get('max') and 'maximized' in window('ONE'), (state('one'), tb()[-3:]))
do('unmax ONE'); check("and back", not state('one').get('max') and 'maximized' not in window('ONE'), (state('one'), tb()[-3:]))
do('full ONE'); check("full screen from the taskbar", state('one').get('full') and 'fullscreen' in window('ONE'), (state('one'), tb()[-3:]))
do('unfull ONE'); check("and back", not state('one').get('full'), state('one'))
key('meta_l', 'up'); check("a change made with the keyboard is reported", 'maximized' in window('ONE'), tb()[-3:])
key('meta_l', 'down')
do('close ONE'); check("close from the taskbar", last('one', 'closed') != '' and 'tb closed ONE' in tb() and 'ext closed ONE' in tb(), (log('one')[-3:], tb()[-5:]))
sh(ENV + " setsid python3 -u win.py FIVE > five.log 2>&1 < /dev/null &"); nap(4)
check("a new window appears in the list", window('FIVE') == 'activated', tb()[-5:])
# a second taskbar sees the same, and one leaving changes nothing for the other
sh(ENV + " setsid python3 -u taskbar.py /tmp/wmtest/tb2.fifo > tb2.log 2>&1 < /dev/null &"); nap(3)
two = sh('cat /tmp/wmtest/tb2.log')
check("a taskbar started later gets the whole list", 'tb window TWO ' in two and 'tb window FIVE ' in two, two)
sh("pkill -f 'taskbar.py /tmp/wmtest/tb2.fifo'"); nap(1); do('activate TWO')
check("the first taskbar still works after the second left", window('TWO') == 'activated' and sh('systemctl is-active zt').strip() == 'active', tb()[-4:])
# a bar that takes the keyboard does not make the windows inactive; maximising a minimised window keeps its place
do('activate TWO'); shot('91-before'); do('min TWO'); do('max TWO'); do('activate TWO'); check("maximised while minimised", state('two').get('max'), state('two'))
key('meta_l', 'down'); shot('92-after'); check("and goes back where it was", pixel('91-before', 120, 300) == pixel('92-after', 120, 300) and pixel('91-before', 660, 480) == pixel('92-after', 660, 480), (pixel('91-before', 660, 480), pixel('92-after', 660, 480)))
do('stop'); check("stop is answered", 'tb finished' in tb(), tb()[-4:])
do('activate FIVE'); check("windows already listed keep being reported after stop", window('FIVE') == 'activated', tb()[-5:])
do('close FIVE'); check("and their closing is reported", 'tb closed FIVE' in tb(), tb()[-5:])
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3"); check("no panic", errs.strip() == '', errs)
