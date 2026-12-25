# session: start-zshell.sh
# Taskbar menu and new instances: a right click on a window's button on the bar opens its menu (the shell logs
# `taskmenu:opened`); a middle click and a Shift+click start a new instance of the program, open no menu and do not bring
# the window forward. The new instance is seen by a stand-in `.desktop` file for win.py, which writes a line to a file
# each time it is started (win.py calls itself python3). The menu's place on the screen and its look are kept as screenshots only; its items are not
# clicked here.
# ONE's button is where tests 29 and 53 click it; TWO is in use when the test starts.
BUTTON = (132, 776)
events = lambda: sh('cat /tmp/wmtest/events.log').split()
started = lambda: sh('cat /tmp/wmtest/newinst 2>/dev/null').split()
in_use = lambda n: state(n).get('active') is True
def press(x, y, which):
    # the harness's button() sends the left button only; this sends the one named (right, middle)
    vm.move(x, y); nap(0.5)
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': which, 'down': True}}]}); nap(0.2)
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': which, 'down': False}}]}); nap(1)
def shift(down):
    vm.qmp('input-send-event', {'events': [{'type': 'key', 'data': {'down': down, 'key': {'type': 'qcode', 'data': 'shift'}}}]}); nap(0.3)
try:
    sh("rm -f /tmp/wmtest/newinst; printf '#!/bin/sh\\necho new >> /tmp/wmtest/newinst\\n' > /tmp/wmtest/newinst.sh; chmod +x /tmp/wmtest/newinst.sh")
    sh("printf '[Desktop Entry]\\nType=Application\\nName=Win\\nExec=/tmp/wmtest/newinst.sh\\n' > /tmp/wmtest/apps/python3.desktop")
    check("TWO is in use at the start", in_use('two') and not in_use('one'), (state('one'), state('two')))
    mark = len(events())
    press(*BUTTON, 'right'); shot('780-menu')
    check("a right click opens the menu", 'taskmenu:opened' in events()[mark:], events()[mark:][-5:])
    check("and does not bring the window forward", not in_use('one'), state('one'))
    key('esc'); nap(1)
    mark = len(events())
    press(*BUTTON, 'middle'); nap(2); shot('781-new-instance')
    check("a middle click starts a new instance", len(started()) == 1, started())
    check("and opens no menu", 'taskmenu:opened' not in events()[mark:], events()[mark:][-5:])
    shift(True)
    try:
        press(*BUTTON, 'left'); nap(2)
    finally:
        shift(False)
    check("Shift+click starts a new instance", len(started()) == 2, started())
    check("and does not bring the window forward", not in_use('one'), state('one'))
finally:
    sh('rm -f /tmp/wmtest/apps/python3.desktop /tmp/wmtest/newinst /tmp/wmtest/newinst.sh')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3")
check("no panic", errs.strip() == '', errs)
