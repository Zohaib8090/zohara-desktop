# session: start-zshell.sh
# Zohara's own shell in the Zohara compositor: its bar lists the open windows and switches between them.
events = lambda: sh('cat /tmp/wmtest/events.log').split('\n')
log_tail = lambda: sh('tail -5 /tmp/wmtest/shell.log')
nap(3); shot('300-shell')
check("the shell starts and shows its bar", any(l.startswith('bar:mapped') for l in events()) and sh('pgrep -cf "[z]ohara-shell --config-dir"').strip() == '1', (events()[-5:], log_tail()))
check("its taskbar knows both windows", any(l == 'window:ONE' for l in events()) and any(l == 'window:TWO' for l in events()), events()[-8:])
check("the front window is TWO", state('two').get('active') and not state('one').get('active'), (state('one'), state('two')))
# the buttons stand after the start and Task View buttons, in the order the windows opened
one, two = (132, 776), (212, 776)
def blank(name, x0, x1):
    # whether this stretch of the bar is one flat colour
    r = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-crop', f'{x1 - x0}x28+{x0}+762', '+repage', '-format', '%[fx:standard_deviation]', 'info:'], capture_output=True, text=True)
    return float(r.stdout or 1) < 0.005
check("there are two buttons on the bar", not blank('300-shell', 100, 160) and not blank('300-shell', 176, 240) and blank('300-shell', 282, 600), 'see 300-shell.png')
click(*one); nap(1); check("its button brings ONE to the front", state('one').get('active') and not state('two').get('active'), (one, state('one'), state('two')))
typ('a'); check("with the keyboard", last('one', 'text').endswith('a'), last('one', 'text'))
click(*two); nap(1); check("and the other button TWO", state('two').get('active'), (two, state('two')))
key('meta_l', 'm'); nap(1); check("a minimised window leaves the screen", not state('two').get('active'), state('two'))
click(*two); nap(1.5); check("and its button brings it back", state('two').get('active'), (state('one'), state('two')))
sh("pkill -f 'win.py ONE'"); vm.move(900, 600); nap(2); shot('301-closed')
check("a closed window leaves the taskbar", not blank('301-closed', 100, 160) and blank('301-closed', 176, 240) and sh('pgrep -cf "[z]ohara-shell --config-dir"').strip() == '1', log_tail())
click(25, 776); nap(1.5); check("the start button opens the menu", 'menu:opened' in events(), events()[-5:])
click(900, 300); nap(1)
sh("sed -i 's/size = 48/size = 64/' /tmp/wmtest/conf/desktop.toml"); nap(3)
click(640, 400); key('meta_l', 'up'); nap(1); s = state('two'); check("a changed preset applies while it runs", s.get('h') == 736, (s, log_tail()))
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3; grep -i panic /tmp/wmtest/shell.log"); check("no panic", errs.strip() == '', errs)
