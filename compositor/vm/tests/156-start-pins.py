# session: start-zshell.sh
# Start menu pins outlast the shell: a program found with the search is pinned with a right click, the shell is stopped
# and started again, and the pin is still in its file and on the menu, where a click starts the program.
# RESULT is the only tile of the search, PINNED the first tile under "Pinned". A screen on a second card widens the
# desktop the test machine's pointer is spread over: run this without ZVM_GPUS, or every click lands beside its place.
RESULT = (90, 330)
PINNED = (90, 330)
PINS = '~/.local/state/zohara/start-pins.txt'
events = lambda: sh('cat /tmp/wmtest/events.log').split()
pins = lambda: sh(f'cat {PINS} 2>/dev/null').split()
def right(x, y):
    vm.move(x, y); nap(0.5)
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': 'right', 'down': True}}]}); nap(0.2)
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': 'right', 'down': False}}]}); nap(1)
def start_again():
    # the running shell's own command line, so that it is the same program with the same folders
    sh('''cd /tmp/wmtest; p=$(pgrep -nf "[z]ohara-shell --config-dir"); tr '\\0' '\\n' < /proc/$p/cmdline > shell.args; '''
       '''readlink /proc/$p/exe > shell.exe; kill $p; sleep 2''')
    sh(ENV + ''' cd /tmp/wmtest; export GSK_RENDERER=cairo GDK_BACKEND=wayland NO_AT_BRIDGE=1; '''
       '''mapfile -t a < shell.args; setsid "$(cat shell.exe)" "${a[@]:1}" >> shell.log 2>&1 < /dev/null &'''); nap(4)
try:
    nap(3)
    check("nothing is pinned at the start", pins() == [], pins())
    click(25, 776); nap(2); typ('testapp1'); nap(1.5); shot('1560-search')
    right(*RESULT); shot('1561-pinned')
    check("a right click pins the program", 'pinned:zohara-test-app1' in events(), events()[-5:])
    check("and the file has it", pins() == ['zohara-test-app1'], pins())
    key('esc'); nap(1)
    start_again()
    check("the shell runs again", sh('pgrep -cf "[z]ohara-shell --config-dir"').strip() == '1', sh('tail -5 /tmp/wmtest/shell.log'))
    check("the pin is still in the file", pins() == ['zohara-test-app1'], pins())
    sh('rm -f /tmp/wmtest/launched.txt')
    click(25, 776); nap(2); shot('1562-after')
    click(*PINNED); nap(2)
    check("and on the menu, where a click starts it", 'app1' in sh('cat /tmp/wmtest/launched.txt 2>/dev/null'), events()[-5:])
    # unpinned again
    click(25, 776); nap(2); typ('testapp1'); nap(1.5); right(*RESULT)
    check("a second right click unpins it", pins() == [], pins())
finally:
    key('esc'); nap(1)
    sh(f'rm -f {PINS}')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3; grep -i panic /tmp/wmtest/shell.log")
check("no panic", errs.strip() == '', errs)
