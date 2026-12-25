# session: start.sh
# window ONE at (80,104) 560x360, TWO at (112,136), TWO active
click(150, 22); shot('10-barmenu'); check("bar menu opens", last('bar', 'menu visible').endswith('True'), last('bar', 'menu visible'))
click(900, 600); check("click outside closes the bar menu", last('bar', 'menu visible').endswith('False'), last('bar', 'menu visible'))
click(150, 22); vm.shot(f"{SHOTS}/11-barmenu-again.png")
click(150, 80); check("bar menu item can be chosen", 'First item' in last('bar', 'menu item'), (last('bar', 'menu item'), last('bar', 'menu visible')))
key('esc')
click(158, 159); shot('12-winmenu'); check("window menu opens", last('two', 'menu visible').endswith('True'), last('two', 'menu visible'))
click(900, 600); check("click outside closes the window menu", last('two', 'menu visible').endswith('False'), last('two', 'menu visible'))
click(392, 264); typ('d'); check("keyboard back in the window after a menu", last('two', 'text').endswith('d'), last('two', 'text'))
finger('tap 158 159'); check("finger opens the window menu", last('two', 'menu visible').endswith('True'), last('two', 'menu visible'))
finger('tap 900 600'); check("finger outside closes it", last('two', 'menu visible').endswith('False'), last('two', 'menu visible'))
finger('tap 392 264'); typ('e'); check("finger then typing reaches the window", last('two', 'text').endswith('e'), last('two', 'text'))
finger('tap 150 22'); check("finger opens the bar menu", last('bar', 'menu visible').endswith('True'), last('bar', 'menu visible'))
finger('tap 900 600'); check("finger outside closes the bar menu", last('bar', 'menu visible').endswith('False'), last('bar', 'menu visible'))
finger('tap 392 264'); typ('g'); check("typing works after that", last('two', 'text').endswith('g'), last('two', 'text'))
# dragging: title bar of TWO up over the bar
drag(470, 159, 470, 2); shot('13-dragtop')
check("a window dropped under the bar is pushed below it", pixel('13-dragtop', 600, 20) == '2D6CDF' and pixel('13-dragtop', 600, 80) != '1A1C24', (pixel('13-dragtop', 600, 20), pixel('13-dragtop', 600, 80)))
click(604, 67); s = state('two'); check("maximise after dragging", s.get('max') and s['h'] == 756, s)
drag(600, 67, 700, 300); shot('14-pull'); s = state('two')
check("dragging a maximised title bar pulls the window out at its old size", not s.get('max') and (s['w'], s['h']) == (560, 360), s)
# where is it now: pointer was 600/1280 along the title bar -> left edge = 600-0.47*560 = 337, top = 44+233
check("it follows the pointer", pixel('14-pull', 337+280, 277+200) in ('F6F5F4', 'FAFAFB', 'FAFAFA') and pixel('14-pull', 200, 600) == '1A1C24', (pixel('14-pull', 617, 477), pixel('14-pull', 200, 600)))
# resize by mouse: bottom right corner (just outside the corner, in the shadow)
x2, y2 = 438+560+2, 277+360+2
drag(x2, y2, x2+100, y2+60); s = state('two'); shot('15-resize')
check("resize with the mouse", abs(s['w'] - 660) <= 6 and abs(s['h'] - 420) <= 6, s)
# resize by finger
x2, y2 = 438+s['w']+2, 277+s['h']+2
finger(f'drag {x2} {y2} {x2-120} {y2-80} 15'); s2 = state('two'); shot('16-touchresize')
check("resize with a finger", s2['w'] < s['w'] - 80 and s2['h'] < s['h'] - 40, (s, s2))
# move by finger
finger('drag 600 300 400 200 15'); shot('17-touchmove'); check("move with a finger", pixel('17-touchmove', 400-263+10, 200+200) != '1A1C24', pixel('17-touchmove', 147, 400))
key('meta_l', 'up'); finger('drag 640 67 640 400 15'); s = state('two'); shot('18-touchpull')
check("finger pulls a maximised window out", not s.get('max') and s['w'] < 1280, s)
# launcher (exclusive keyboard)
env = ENV
sh(env + " LD_PRELOAD=/usr/lib/libgtk4-layer-shell.so setsid python3 -u bar.py launcher > launcher.log 2>&1 < /dev/null &"); nap(5); shot('19-launcher')
typ('foo'); check("launcher gets the keyboard at once", last('launcher', 'text').endswith('foo'), (log('launcher'),))
click(900, 700); typ('x'); check("launcher keeps the keyboard after a click elsewhere", last('launcher', 'text').endswith('foox'), last('launcher', 'text'))
before = last('two', 'text') + '|' + last('one', 'text')
key('esc'); nap(1.5); typ('z'); after = last('two', 'text') + '|' + last('one', 'text')
check("after the launcher closes, a window has the keyboard again", last('launcher', 'escape') != '' and after != before and (after.split('|')[0].endswith('z') or after.split('|')[1].endswith('z')), (before, after))
# start maximised / full screen
sh(env + " setsid python3 -u win.py THREE maximized > three.log 2>&1 < /dev/null &"); nap(5); s = state('three'); shot('20-startmax')
check("a program that starts maximised", s.get('max') and (s['w'], s['h']) == (1280, 756), s)
key('meta_l', 'down'); s = state('three'); shot('21-startmax-restore')
check("and can be restored to a normal size", not s.get('max') and 300 < s['w'] < 1280, s)
key('alt', 'f4'); nap(1); check("Alt+F4 closes the focused window", last('three', 'closed') != '', log('three')[-3:])
check("another window is active after closing", state('two').get('active') or state('one').get('active'), (state('one'), state('two')))
sh(env + " setsid python3 -u win.py FOUR fullscreen > four.log 2>&1 < /dev/null &"); nap(5); s = state('four'); shot('22-startfull')
check("a program that starts full screen", s.get('full') and (s['w'], s['h']) == (1280, 800), s)
key('meta_l', 'q'); nap(1); check("Super+Q closes the window, not the session", last('four', 'closed') != '' and 'active' in sh('systemctl is-active zt'), (log('four')[-2:], sh('systemctl is-active zt')))
# the bar goes away while a window is maximised
click(*(900, 760)); key('alt', 'tab'); key('meta_l', 'up')
who = 'two' if state('two').get('max') else 'one'
check("maximised under the bar", state(who).get('h') == 756, (state('one'), state('two')))
sh("pkill -f 'bar.py bar'"); nap(2); s = state(who); shot('23-nobar')
check("window grows when the bar goes", s.get('max') and s['h'] == 800, s)
check("session still running", sh('systemctl is-active zt').strip() == 'active')
errs = sh("sudo journalctl -b --no-pager | grep -a 'zohara-session\\[' | grep -i -E 'panic|protocol error|error' | grep -v -e 'event processing lagging' -e 'Errors from xkbcomp are not fatal' | tail -5")
check("no panics or errors in the session log", errs.strip() == '', errs)
