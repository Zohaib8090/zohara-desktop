# session: start-zshell.sh
# Pin and Unpin in the menu of a taskbar button. The two windows are one program, python3, which gets a stand-in
# `.desktop` file. Pinning writes the preset's list and nothing else in the file, the bar is not made again for it, and
# the button stays when the windows are gone; Unpin takes it away.
# NOT RUN yet. The menu stands over its button with its foot at about y 750; PIN and PIN_ALONE are worked out from the
# height of its items, not measured: if a click misses, read them from the shots.
BUTTON = (132, 776)
PIN = (132, 700)          # New window, Pin, Close window
PIN_ALONE = (117, 735)    # New window, Unpin: no window to close
CONF = '/tmp/wmtest/conf/desktop.toml'
events = lambda: sh('cat /tmp/wmtest/events.log').split()
def right(x, y):
    vm.move(x, y); nap(0.5)
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': 'right', 'down': True}}]}); nap(0.2)
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': 'right', 'down': False}}]}); nap(1.5)
def blank(name, x0, x1):
    # whether this stretch of the bar is one flat colour
    r = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-crop', f'{x1 - x0}x28+{x0}+762', '+repage', '-format', '%[fx:standard_deviation]', 'info:'], capture_output=True, text=True)
    return float(r.stdout or 1) < 0.005
try:
    sh("printf '[Desktop Entry]\\nType=Application\\nName=Win\\nExec=true\\n' > /tmp/wmtest/apps/python3.desktop")
    nap(3)
    before = sh(f'cat {CONF}')
    bars = len([e for e in events() if e.startswith('bar:mapped')])
    right(*BUTTON); shot('1580-menu'); click(*PIN); nap(1.5); shot('1581-pinned')
    check("Pin is told", 'taskbar:pinned:python3' in events(), events()[-5:])
    after = sh(f'cat {CONF}')
    check("the preset file has it, and the rest as it was", after.replace('pinned = ["python3"]\n', '') == before, after)
    check("the bar was not made again", len([e for e in events() if e.startswith('bar:mapped')]) == bars, events()[-5:])
    vm.move(900, 500); sh("pkill -f '[w]in.py'"); nap(3); shot('1582-alone')
    check("with its windows gone the pin stays on the bar", not blank('1582-alone', 97, 132), 'see 1582-alone.png')
    right(117, 776); shot('1583-menu'); click(*PIN_ALONE); nap(1.5); vm.move(900, 500); nap(1); shot('1584-unpinned')
    check("Unpin is told", 'taskbar:unpinned:python3' in events(), events()[-5:])
    check("and the bar is empty there", blank('1584-unpinned', 97, 242), 'see 1584-unpinned.png')
    check("and the list in the file too", 'python3' not in sh(f'cat {CONF}'), sh(f'cat {CONF}'))
finally:
    sh('rm -f /tmp/wmtest/apps/python3.desktop')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3; grep -i panic /tmp/wmtest/shell.log")
check("no panic", errs.strip() == '', errs)
