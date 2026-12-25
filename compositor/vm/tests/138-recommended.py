# session: start-zshell.sh
# "Recommended" follows what is started: a program started from the menu is counted in the state folder and stands first
# in the row; with `recommended = false` in the preset nothing is counted.
# NOT RUN yet. RESULT (the only tile of the search) and FIRST (the first tile under "Recommended", with nothing pinned)
# were worked out from the menu's sizes, not measured: if a click misses, read them from the shots.
RESULT = (90, 330)
FIRST = (90, 370)
USED = '~/.local/state/zohara/used-programs.txt'
events = lambda: sh('cat /tmp/wmtest/events.log').split()
used = lambda: [l.split(' ', 2)[2] for l in sh(f'cat {USED} 2>/dev/null').splitlines()]
def start(words):
    click(25, 776); nap(2); typ(words); nap(1.5); click(*RESULT); nap(2)
try:
    nap(3)
    check("nothing is counted at the start", used() == [], used())
    start('testapp3'); shot('1380-started')
    check("a program started from the menu is counted", used() == ['zohara-test-app3'], (used(), events()[-5:]))
    check("in a file for the person alone", sh(f'stat -c %a {USED}').strip() == '600', sh(f'stat -c %a {USED}'))
    mark = len(events())
    click(25, 776); nap(2); shot('1381-recommended'); click(*FIRST); nap(2)
    check("and stands first under Recommended", 'launched:zohara-test-app3' in events()[mark:], events()[mark:])
    sh("sed -i 's/^recommended = true/recommended = false/' /tmp/wmtest/conf/desktop.toml"); nap(3)
    start('testapp2'); shot('1382-off')
    check("with Recommended off nothing is counted", used() == ['zohara-test-app3'], used())
finally:
    key('esc'); nap(1)
    sh(f'rm -f {USED}')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3; grep -i panic /tmp/wmtest/shell.log")
check("no panic", errs.strip() == '', errs)
