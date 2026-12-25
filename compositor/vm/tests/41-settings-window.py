# session: start-zshell.sh
# One window changes every size: it opens from the shell, a slider changes the preset file and the bar on screen,
# undo, reset and reset all work, the rest of the file stays, and a broken file is not written over.
import os, re
from drive import HERE
conf = '/tmp/wmtest/conf/desktop.toml'
base = open(os.path.join(HERE, 'guest', 'session.toml')).read()
mine = '# keep me\n' + base + '\n[gpu.apps]\nfirefox = "intel"\n'
events = lambda: sh('cat /tmp/wmtest/events.log').split('\n')
log_tail = lambda: sh('tail -5 /tmp/wmtest/shell.log')
ctl = lambda c: (sh(f'echo "{c}" > /tmp/wmtest/ctl'), nap(1.5))
file = lambda: sh(f'cat {conf}')
def bar():
    # the thickness the shell says the bottom bar has
    sh('rm -f /tmp/wmtest/geo'); ctl('dump-geometry /tmp/wmtest/geo')
    m = re.search(r'bar:bottom-bar:bottom:(\d+)', sh('cat /tmp/wmtest/geo')); return int(m.group(1)) if m else 0
def icons():
    m = re.search(r'(?m)^icon = (\d+)', file()); return int(m.group(1)) if m else None
windows = lambda: sh('pgrep -cf "[z]ohara-shell --settings"').strip()

sh(f'cat > {conf}', mine.encode()); nap(3)
vm.move(1274, 20); nap(1); shot('410-before')
ctl('open'); typ('sizes'); nap(1); shot('411-menu-entry'); key('esc'); nap(0.5)
ctl('settings'); nap(3); shot('412-window')
check("the window opens from the shell", 'settings:opened' in events() and windows() == '1', (events()[-5:], log_tail()))
# the first slider has the keyboard: the bar's thickness, to its largest
key('end'); nap(3); vm.move(1274, 20); shot('413-thick')
check("moving a slider writes the file", re.search(r'(?m)^size = 128$', file()), (file()[:600], events()[-5:]))
check("and the shell's bar is that thick", bar() == 128, (bar(), log_tail()))
check("on the screen too", pixel('410-before', 1274, 700) != pixel('413-thick', 1274, 700), pixel('413-thick', 1274, 700))
check("the rest of the file stays", file().startswith('# keep me') and 'firefox = "intel"' in file(), file())
key('alt', 'u'); nap(3); shot('414-undone')
check("undo puts it back", file() == mine and bar() == 48, (bar(), events()[-5:], file()[:200]))
# from the thickness to the bar's icon size: +, then margin's -, slider, +, then icons' -, slider
for _ in range(6):
    key('tab')
key('end'); nap(2); shot('415-icons')
check("a size that was automatic is written", icons() == 96 and 'settings:saved:bar[bottom-bar].sizes.icon:96' in events(), (icons(), events()[-5:]))
key('alt', 'r'); nap(2); shot('416-reset-all')
check("reset all leaves it automatic again", icons() is None and 'settings:reset-all' in events() and 'firefox = "intel"' in file(), (file(), events()[-5:]))
key('end'); nap(2)
key('tab'); key('tab'); key('spc'); nap(2); shot('417-reset-one')
check("its own reset button does too", icons() is None and 'settings:reset:bar[bottom-bar].sizes.icon' in events(), (icons(), events()[-6:]))
sh(f'cat > {conf}', b'broken ['); nap(2); shot('418-broken')
check("a broken file is reported and left alone", 'settings:broken' in events() and file() == 'broken [' and windows() == '1', (events()[-5:], file()))
sh(f'cat > {conf}', mine.encode()); nap(2); shot('419-mended')
sh("pkill -f '[z]ohara-shell --settings'"); nap(1)
check("the shell is still running", sh('pgrep -cf "[z]ohara-shell --config-dir"').strip() == '1', log_tail())
errs = sh("grep -i -E 'panic|CRITICAL' /tmp/wmtest/shell.log"); check("no panic", errs.strip() == '', errs)
