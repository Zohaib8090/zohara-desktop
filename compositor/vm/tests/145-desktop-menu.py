# session: start-zshell.sh
# The menu of the empty desktop: the right button and a held finger, its entries, and where it does not open.
# NOT RUN YET (written without a virtual machine at hand): a failed check may be a wrong position, see 145-*.png first.
ACTIVE = '26283A'
MARK = 'ground menu:'
journal = lambda: [l.split(MARK)[1].strip() for l in sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager').splitlines() if MARK in l]
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
TERMINAL, FILES, DRIVES, OVERVIEW, WALLPAPER, DISPLAYS, SHORTCUTS = range(7)
AT = (420, 200)
row = lambda i, at=AT: (at[0] + 101, at[1] + 7 + 32 * i + 16)
def right(at=AT):
    vm.click(*at, button='right'); nap(1.2)
def is_open(name, at=AT):
    shot(name); return pixel(name, at[0] + 180, at[1] + 7 + 4) == ACTIVE
def choose(i):
    """Opens the menu, presses an entry; what the compositor and the shell said of it."""
    said, heard = len(journal()), len(events())
    right(); click(*row(i)); nap(2.5)
    return journal()[said:], events()[heard:]

x, y = 640, 300
before = len(journal()); vm.click(x, y, button='right'); nap(1.2)
check("the right button on a window does not open it", len(journal()) == before, journal()[before:])
# from here on the desktop is empty
sh('pkill -f "[w]in.py"'); nap(2)
right(); check("the right button on the empty desktop opens a menu", is_open('145-menu') and journal()[-1:] == ['opened'], (journal()[-2:], pixel('145-menu', AT[0] + 180, AT[1] + 11)))
key('esc'); check("Escape closes it", not is_open('145-escaped'))
right(); click(1100, 600); check("a click elsewhere closes it", not is_open('145-outside'))
finger('hold %d %d' % AT); nap(1); finger('up'); check("a held finger opens it", is_open('145-held'), journal()[-2:])
finger('tap 1100 600'); check("and a tap elsewhere closes it", not is_open('145-tapped'))
before = len(journal()); finger('tap %d %d' % AT); nap(1); check("a short tap does not open it", len(journal()) == before, journal()[before:])
said, heard = choose(SHORTCUTS)
check("Keyboard shortcuts opens the list", 'shortcuts' in said and 'shortcuts:opened' in heard, (said, heard[-5:])); key('esc')
said, heard = choose(DRIVES)
check("USB drives opens their panel", 'drives' in said and 'drives:opened' in heard, (said, heard[-5:])); key('esc')
said, _ = choose(OVERVIEW); shot('145-overview'); check("Overview is asked for", 'overview' in said, said); key('esc'); nap(1)
said, _ = choose(WALLPAPER)
check("Change wallpaper opens its window", 'wallpaper' in said and sh('pgrep -fc "[z]ohara-shell --wallpaper"').strip() != '0', said)
sh('pkill -f "[z]ohara-shell --wallpaper"'); nap(1)
right(); key('down'); key('ret'); nap(3)
check("the arrows and Enter choose too", journal()[-1:] == ['terminal'] and sh('pgrep -c foot').strip() != '0', journal()[-3:]); sh('pkill foot')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3"); check("no panic", errs.strip() == '', errs)
