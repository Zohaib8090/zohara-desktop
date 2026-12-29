# session: start-zshell.sh
# The desktop menu's entries for the overview, the wallpaper window and the list of the shortcuts (the menu itself is
# test 136's). A failed check may be a wrong position: see 160-*.png.
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
journal = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a 'overview:' || true").splitlines()
FILES, TERMINAL, RUN, OVERVIEW, WALLPAPER, DISPLAYS, SHORTCUTS = range(7)
AT = (420, 200)
row = lambda i: (AT[0] + 101, AT[1] + 7 + 32 * i + 16)
def choose(i):
    vm.click(*AT, button='right'); nap(1.2); shot(f'160-menu-{i}'); click(*row(i)); nap(2.5)

# the desktop is empty from here on
sh('pkill -f "[w]in.py"'); nap(2)
mark = len(events()); choose(SHORTCUTS)
check("Keyboard shortcuts opens the list", 'shortcuts:opened' in events()[mark:], events()[mark:][-5:]); key('esc'); nap(1)
mark = len(journal()); choose(OVERVIEW); shot('160-overview')
check("Overview opens the overview", any('opened with' in l for l in journal()[mark:]), journal()[mark:][-3:]); key('esc'); nap(1)
choose(WALLPAPER)
check("Change wallpaper opens its window", sh('pgrep -fc "[z]ohara-shell --wallpaper"').strip() == '1', sh('pgrep -af "[z]ohara-shell"'))
sh('pkill -f "[z]ohara-shell --wallpaper"'); nap(1)
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3"); check("no panic", errs.strip() == '', errs)
