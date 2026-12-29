# session: start-zshell.sh
# "Recommended" follows what is started from the menu: a program started there stands first in the row, by the record
# that also orders the search (`app-use.tsv`, test 142); with `recommended = false` in the preset there is no row.
# RESULT is the only tile of the search, FIRST the first tile under "Recommended" with nothing pinned: if a click
# misses, read them from the shots.
RESULT = (90, 330)
FIRST = (86, 430)
USED = '~/.local/state/zohara/app-use.tsv'
events = lambda: sh('cat /tmp/wmtest/events.log').split()
used = lambda: [l.split('\t')[0] for l in sh(f'cat {USED} 2>/dev/null').splitlines()]
def start(words):
    click(25, 776); nap(2); typ(words); nap(1.5); click(*RESULT); nap(2)
try:
    sh(f'rm -f {USED}'); nap(3)
    start('testapp3'); shot('1590-started')
    check("a program started from the menu is recorded", used() == ['zohara-test-app3'], (used(), events()[-5:]))
    mark = len(events())
    click(25, 776); nap(2); shot('1591-recommended'); click(*FIRST); nap(2)
    check("and stands first under Recommended", 'launched:zohara-test-app3' in events()[mark:], events()[mark:])
    sh("sed -i 's/^recommended = true/recommended = false/' /tmp/wmtest/conf/desktop.toml"); nap(3)
    mark = len(events())
    click(25, 776); nap(2); shot('1592-off'); click(*FIRST); nap(2)
    check("with Recommended off nothing stands there to start", 'launched:zohara-test-app3' not in events()[mark:], events()[mark:])
finally:
    key('esc'); nap(1)
    sh(f'rm -f {USED}')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3; grep -i panic /tmp/wmtest/shell.log")
check("no panic", errs.strip() == '', errs)
