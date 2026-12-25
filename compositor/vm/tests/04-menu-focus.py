# session: start.sh
env = ENV
alive = lambda: sh("pgrep -fc 'win.py (ONE|TWO)'").strip()
mv = lambda n: last(n, 'menu visible')
# ONE at (80,104), TWO at (112,136) and active
click(158, 159); check("menu open", mv('two').endswith('True'), mv('two'))
key('alt', 'tab'); check("Alt+Tab with a menu open closes it", mv('two').endswith('False'), mv('two'))
typ('q'); check("...and typing goes to the other window", state('one').get('active') and last('one', 'text').endswith('q'), (state('one'), last('one', 'text'), last('two', 'text')))
key('alt', 'tab'); click(158, 159); key('meta_l', 'm'); typ('r')
check("minimising with a menu open: the other window gets the keyboard", last('one', 'text').endswith('r'), (last('one', 'text'), last('two', 'text')))
key('alt', 'tab')
click(158, 159); click(85, 450); typ('s'); shot('40-click-other')
check("click on another window closes the menu", mv('two').endswith('False'), mv('two'))
check("...and that window is raised and gets the keyboard", state('one').get('active') and 's' in last('one', 'text'), (state('one'), last('one', 'text')))
click(360, 232); typ('t'); check("typing in it works", 't' in last('one', 'text'), last('one', 'text'))
click(660, 480); click(158, 159); check("menu open on TWO again", mv('two').endswith('True'), mv('two')); click(500, 400)
check("click on the menu's own window closes it", mv('two').endswith('False'), mv('two'))
click(392, 264); typ('u'); check("...and typing works there", 'u' in last('two', 'text'), last('two', 'text'))
# touch
finger('tap 158 159'); finger('tap 85 450'); shot('41a'); check("finger on another window closes the menu and raises it", mv('two').endswith('False') and state('one').get('active'), (mv('two'), state('one')))
finger('tap 126 127'); shot('41-touch-menus')
check("finger: that window's menu opens", mv('one').endswith('True'), (mv('one'), mv('two')))
check("both programs still alive", alive() == '2', alive())
finger('tap 900 600'); check("and closes", mv('one').endswith('False'), mv('one'))
# a menu item that opens a dialog: the dialog gets the keyboard
click(85, 450); click(126, 127); shot('42-dlgmenu'); click(126, 291); nap(2); typ('v'); shot('43-dialog')
check("a dialog opened from a menu gets the keyboard", 'v' in last('one', 'dialog text'), (log('one')[-5:],))
key('alt', 'f4'); nap(1)
# a frozen program with an open menu, then another program's menu
click(660, 480); finger('tap 158 159'); check("TWO menu open again", mv('two').endswith('True'), mv('two'))
sh("pkill -STOP -f 'win.py TWO'"); finger('tap 85 450'); finger('tap 126 127'); shot('44-frozen')
check("another menu works while the first program is frozen", mv('one').endswith('True') and alive() == '2', (mv('one'), alive()))
sh("pkill -CONT -f 'win.py TWO'"); nap(2); finger('tap 900 600'); check("frozen program survives waking up", alive() == '2', alive())
# shortcuts with a menu open
click(660, 480); click(158, 159); key('meta_l', 'up'); check("Super+Up with a menu open maximises its window", state('two').get('max'), state('two'))
key('meta_l', 'down'); click(158, 159); key('alt', 'f4'); nap(1); check("Alt+F4 with a menu open closes its window", last('two', 'closed') != '', log('two')[-3:])
# a broken client
out = sh(env + " timeout 20 python3 selfpopup.py"); check("a popup that is its own parent is refused", 'error' in out or 'disconnected' in out, out)
click(85, 450); click(360, 232); typ('w'); check("the session still answers after it", sh('systemctl is-active zt').strip() == 'active' and 'w' in last('one', 'text'), (out, last('one', 'text')))
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3"); check("no panic", errs.strip() == '', errs)
