# session: start.sh
# Window rules: a table rule gives a window its size and place, and `hide_from_capture` shows it to the person but not
# to a screenshot: the Print Screen picture has a plain dark area (#141417) there. A rule with `desktop = 2` opens a
# window away from the desktop shown. A bad rule is named in the log and the others still apply. SEC and FAR have app ids
# of their own ("alone"). The bar is 44 points high, so SEC is at (100,144), 600 by 420.
SETTINGS = '~/.config/zohara/compositor.toml'
RULES = ('[window_rules]\\n'
         '"SEC" = { size = [600, 420], position = [100, 100], hide_from_capture = true }\\n'
         '"FAR" = { desktop = 2 }\\n'
         '"BAD" = { opacity = 7 }\\n')
def window(name, log):
    sh(ENV + f" setsid python3 -u win.py {name} alone > /tmp/wmtest/{log}.log 2>&1 < /dev/null &")
    nap(3)
journal = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a 'window_rules' || true")
def picture(n):
    sh('rm -rf ~/Pictures/Screenshots'); key('print'); nap(3)
    fetch('cat ~/Pictures/Screenshots/*.png', f'{n}.png')
try:
    sh('pkill -f "win[.]py ONE"; pkill -f "win[.]py TWO"'); nap(1.5)
    sh(f"mkdir -p ~/.config/zohara; printf '{RULES}' > {SETTINGS}"); nap(3)
    check("a bad rule is named in the log", 'window_rules."BAD" left out' in journal(), journal()[-300:])
    window('SEC', 'sec')
    s = state('sec')
    check("the rule gives the window its size", s.get('w') == 600 and s.get('h') == 420, s)
    vm.move(1200, 750); nap(0.5)
    shot('960-screen'); picture('961-capture')
    # inside the window, at its corners and middle: dark in the capture, not on the screen
    spots = [(110, 154), (400, 354), (690, 554)]
    check("the capture has a dark area where the window is", all(pixel('961-capture', x, y) == '141417' for x, y in spots), [pixel('961-capture', x, y) for x, y in spots])
    check("the person still sees the window", all(pixel('960-screen', x, y) != '141417' for x, y in spots), [pixel('960-screen', x, y) for x, y in spots])
    # so is the overview's picture of it (one window: centred in the grid)
    key('meta_l', 'w'); nap(1.5)
    shot('962-overview'); picture('963-overview-capture')
    check("the overview shows it to the person", pixel('962-overview', 640, 470) != '141417', pixel('962-overview', 640, 470))
    check("and not to a capture", pixel('963-overview-capture', 640, 470) == '141417', pixel('963-overview-capture', 640, 470))
    key('esc'); nap(1)
    window('FAR', 'far')
    s = state('far')
    check("a rule's desktop opens the window away from the one shown", s.get('active') is not True and state('sec').get('active') is True, (s, state('sec')))
    key('meta_l', '2'); nap(1.5)
    check("and it is there on that desktop", state('far').get('active') is True, state('far'))
    key('meta_l', '1'); nap(1.5)
finally:
    sh('pkill -f "win[.]py SEC"; pkill -f "win[.]py FAR"; rm -f ~/.config/zohara/compositor.toml; rm -rf ~/Pictures/Screenshots')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("the session still runs, with no panic", errs.strip() == '' and sh('pgrep -nx zohara-session').strip() != '', errs)
