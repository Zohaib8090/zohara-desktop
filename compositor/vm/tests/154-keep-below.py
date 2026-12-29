# session: start3.sh
# A window kept below: by the window menu it stays behind the one it overlaps, also when it is clicked, and takes the
# keyboard all the same; full screen it covers the screen; switched off it comes forward again. A rule with
# `below = true` does the same from the start.
import re
cfg = '~/.config/zohara/compositor.toml'
ACTIVE = '#26283A'
def bar(name):
    # the box of the framed terminal's title bar while it has the keyboard: (x, y, width, height), or None
    vm.move(1275, 795); nap(0.9); shot(name)
    r = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-fill', 'black', '+opaque', ACTIVE, '-fill', 'white', '-opaque', ACTIVE, '-bordercolor', 'black', '-border', '1', '-format', '%@', 'info:'], capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+)', r.stdout)
    if not m or int(m.group(1)) == 0 or int(m.group(1)) >= 1282: return None
    w, h, x, y = (int(v) for v in m.groups()); return (x - 1, y - 1, w, h)
def foot(title, file, app='foot'):
    sh(ENV + f" rm -f /tmp/wmtest/{file}; setsid foot --app-id={app} --title={title} -- sh -c 'cat >> /tmp/wmtest/{file}' > foot.log 2>&1 < /dev/null &"); nap(4)
typed = lambda file: sh(f'cat /tmp/wmtest/{file} 2>/dev/null').split()
MOVE, BELOW = 5, 8
def alt_space(downs):
    key('alt', 'spc')
    for _ in range(downs): key('down')
    key('ret'); nap(0.5)
sh(f'rm -f {cfg}')
try:
    sh('pkill -f "[w]in.py"'); nap(1.5); foot('LOW', 'low')
    alt_space(MOVE); [key('left') for _ in range(4)]; key('ret'); nap(0.5)
    low = bar('1540-low'); check("a framed window", low is not None, low)
    foot('HIGH', 'high'); high = bar('1541-high'); check("a second one over it, lower and further right", high is not None and high[0] > low[0], (low, high))
    free = (low[0] + 20, low[1] + 200)                 # only LOW is there
    both = (high[0] + 200, high[1] + 200)              # both are there
    click(*free); click(*both); typ('aa'); key('ret'); nap(0.5)
    check("a click raises a usual window", typed('low')[-1:] == ['aa'], (typed('low'), typed('high')))
    alt_space(BELOW); typ('bb'); key('ret'); nap(0.5)
    check("kept below it still has the keyboard", typed('low')[-1:] == ['bb'], (typed('low'), typed('high')))
    click(*both); typ('cc'); key('ret'); nap(0.5)
    check("the other window is over it now", typed('high')[-1:] == ['cc'], (typed('low'), typed('high')))
    click(*free); typ('dd'); key('ret'); nap(0.5); click(*both); typ('ee'); key('ret'); nap(0.5)
    check("a click gives it the keyboard and does not raise it", typed('low')[-1:] == ['dd'] and typed('high')[-1:] == ['ee'], (typed('low'), typed('high')))
    click(*free); key('meta_l', 'f'); nap(1.5); click(*both); typ('ff'); key('ret'); nap(0.5)
    check("full screen it covers the other", typed('low')[-1:] == ['ff'], (typed('low'), typed('high')))
    key('meta_l', 'f'); nap(1.5); click(*both); typ('gg'); key('ret'); nap(0.5)
    check("and is behind it again afterwards", typed('high')[-1:] == ['gg'], (typed('low'), typed('high')))
    click(*free); alt_space(BELOW); click(*both); typ('hh'); key('ret'); nap(0.5)
    check("no longer kept below, it is in front", typed('low')[-1:] == ['hh'], (typed('low'), typed('high')))
    # the rule: the new window is on top of nothing. It names an app id, since foot sets its title only after its first
    # commit, when the rules have been looked at
    sh('pkill -x foot'); nap(1.5)
    sh(f'mkdir -p ~/.config/zohara; printf \'[window_rules]\\n"zd-low" = {{ below = true }}\\n\' > {cfg}'); nap(2.5)
    foot('HIGH', 'high'); high = bar('1542-high'); foot('LOW', 'low', 'zd-low'); low = bar('1543-low')
    # the new one has the keyboard and is behind: of its title bar only what reaches out beside HIGH shows
    both = (high[0] + 200, high[1] + 200) if high else (640, 400)     # LOW opens 32 further on, so it is there too
    click(*both); typ('ii'); key('ret'); nap(0.5)
    check("a rule keeps a new window below", low is not None and high is not None and low[2] < high[2] // 2 and typed('high')[-1:] == ['ii'] and typed('low') == [], (low, high, typed('low'), typed('high')))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3"); check("no panic", errs.strip() == '', errs)
finally:
    sh(f'rm -f {cfg}; pkill -x foot')
