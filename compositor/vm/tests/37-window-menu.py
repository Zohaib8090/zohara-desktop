# session: start3.sh
# The window menu (right button, held finger, Alt+Space) on a framed terminal, and window rules.
import re
cfg = '~/.config/zohara/compositor.toml'
ACTIVE = '#26283A'
def bar(name):
    # the box of the framed terminal's title bar: (x, y, width, height), or None
    vm.move(1275, 795); nap(0.9); shot(name)
    r = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-fill', 'black', '+opaque', ACTIVE, '-fill', 'white', '-opaque', ACTIVE, '-bordercolor', 'black', '-border', '1', '-format', '%@', 'info:'], capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+)', r.stdout)
    if not m or int(m.group(1)) == 0 or int(m.group(1)) >= 1282: return None
    w, h, x, y = (int(v) for v in m.groups()); return (x - 1, y - 1, w, h)
feet = lambda: sh('pgrep -cx foot').strip()
def open_foot():
    sh(ENV + " rm -f /tmp/wmtest/typed; setsid foot --title=FRAMED -- sh -c 'cat >> /tmp/wmtest/typed' > foot.log 2>&1 < /dev/null &"); nap(4)
typed = lambda: sh('cat /tmp/wmtest/typed')
# the menu opens just below and right of the point; entries are 32 high under an edge of 6
MIN, MAX, FULL, LEFT, RIGHT, MOVE, RESIZE, ABOVE, BELOW, ALL, SMALL, CLOSE = range(12)
row = lambda at, i: (at[0] + 101, at[1] + 7 + 32 * i + 16)
def is_open(at, name):
    shot(name); return pixel(name, at[0] + 180, at[1] + 7 + 32 * CLOSE + 4) == ACTIVE[1:]
def right(at):
    vm.click(*at, button='right'); nap(1.2)
def grip(b):
    return (b[0] + 60, b[1] + 16)
def choose(b, i):
    right(grip(b)); click(*row(grip(b), i)); nap(0.5)
def alt_space(downs):
    key('alt', 'spc')
    for _ in range(downs): key('down')
    key('ret'); nap(0.5)
sh(f'rm -f {cfg}')
try:
    # only the terminal is left, so that it is the one that comes back after minimising
    sh('pkill -f "[w]in.py"'); nap(1.5); open_foot()
    home = bar('370-framed'); check("a framed window", home is not None, home)
    at = grip(home); right(at); check("the right button on the title bar opens a menu", is_open(at, '371-menu'), pixel('371-menu', at[0] + 180, at[1] + 203))
    typ('abc'); check("keys do not reach the window meanwhile", 'abc' not in typed() and is_open(at, '372-still'), typed())
    key('esc'); check("Escape closes it", not is_open(at, '373-escaped'), at)
    typ('xy'); key('ret'); check("and typing works again", typed().strip() == 'xy', typed())
    right(at); click(1100, 700); check("a click elsewhere closes it", not is_open(at, '374-outside'), at)
    vm.move(*grip(home)); click(*grip(home)); typ('z'); key('ret'); check("nothing is left held", typed().strip().endswith('z'), typed())
    choose(home, MAX); full = bar('375-max'); check("maximise", full is not None and full[:3] == (0, 0, 1280), full)
    choose(full, MAX); back = bar('376-restore'); check("restore", back == home, (back, home))
    choose(home, LEFT); l = bar('377-left'); check("snap left", l is not None and (l[0], l[2]) == (0, 640), l)
    choose(l, RIGHT); r = bar('378-right'); check("snap right", r is not None and (r[0], r[2]) == (640, 640), r)
    choose(r, RIGHT); check("and unsnap", bar('379-unsnapped') == home, bar('379-unsnapped'))
    choose(home, MIN); check("minimise", bar('380-min') is None, bar('380-min'))
    key('alt', 'tab'); back = bar('381-back'); check("and it comes back", back == home, back)
    alt_space(FULL); check("Alt+Space, arrows and Enter: full screen", bar('382-full') is None, bar('382-full'))
    key('alt', 'spc'); check("the menu shows over a full-screen window", is_open((0, 0), '383-over-full'), pixel('383-over-full', 180, 7 + 32 * CLOSE + 4)); key('esc')
    alt_space(FULL); check("and back from it", bar('384-unfull') == home, bar('384-unfull'))
    at = grip(home); finger(f'hold {at[0]} {at[1]}'); nap(1); finger('up')
    check("a held finger opens the menu", is_open(at, '385-held'), at)
    finger('tap %d %d' % (1100, 700)); check("a tap elsewhere closes it", not is_open(at, '386-tapped'), at)
    at = grip(home); finger(f'hold {at[0]} {at[1]}'); nap(1); finger('up'); finger('tap %d %d' % row(at, CLOSE)); nap(1.5)
    check("a tap on Close closes the window", feet() == '0', feet())

    rule = lambda how: (sh(f'mkdir -p ~/.config/zohara && printf \'[window_rules]\\nfoot = "{how}"\\n\' > {cfg}'), nap(2.5))
    close_foot = lambda: (sh('pkill -x foot'), nap(1.5))
    rule('maximised'); open_foot(); b = bar('387-rule-max'); check("a rule: starts maximised", b is not None and b[:3] == (0, 0, 1280), b); close_foot()
    rule('left'); open_foot(); b = bar('388-rule-left'); check("a rule: starts on the left half", b is not None and (b[0], b[2]) == (0, 640), b); close_foot()
    rule('run me'); open_foot(); b = bar('389-rule-bad'); check("a wrong rule is left out: the window starts as usual", b is not None and b[0] > 0 and b[2] not in (640, 1280), b); close_foot()
    said = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep 'window_rules' | tail -2"); check("and the log says why", 'left out' in said and 'run me' in said, said)
    sh(f'printf \'[window_rules]\\n"nobody" = "run me"\\nfoot = "left"\\n\' > {cfg}'); nap(2.5); open_foot(); b = bar('390-rule-beside'); check("a good rule beside a wrong one still works", b is not None and (b[0], b[2]) == (0, 640), b); close_foot()
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3"); check("no panic", errs.strip() == '', errs)
finally:
    sh(f'rm -f {cfg}; pkill -x foot')
