# session: start3.sh
# Virtual desktops: Super+number and Super+Ctrl+arrows change them, windows stay on their own, and can be sent across.
ground = lambda n, x, y: pixel(n, x, y) == '1A1C24'
seen = lambda n: (shot(n), (not ground(n, 90, 300), not ground(n, 660, 440)))[1]
click(392, 300); vm.move(1100, 700); nap(0.3)
key('meta_l', '2'); nap(0.6); check("Super+2 shows an empty desktop", seen('490-two') == (False, False), seen('490-two'))
before = last('two', 'text'); typ('x'); check("and the keys reach nothing there", last('two', 'text') == before, (before, last('two', 'text')))
key('meta_l', '1'); nap(0.6); check("Super+1 brings both windows back", seen('491-one') == (True, True), seen('491-one'))
typ('a'); check("with the same one active", last('two', 'text').endswith('a'), (last('one', 'text'), last('two', 'text')))
key('meta_l', 'ctrl', 'right'); nap(0.6); check("Super+Ctrl+Right goes to the next", seen('492-next') == (False, False), seen('492-next'))
key('meta_l', 'ctrl', 'left'); nap(0.6); check("and Super+Ctrl+Left comes back", seen('493-back') == (True, True), seen('493-back'))
key('meta_l', 'shift', '3'); nap(0.6); shot('494-sent')
check("Super+Shift+3 sends the window away and stays", ground('494-sent', 660, 440) and not ground('494-sent', 90, 300), (pixel('494-sent', 660, 440), pixel('494-sent', 90, 300)))
typ('b'); check("the other window takes the keys", last('one', 'text').endswith('b'), (last('one', 'text'), last('two', 'text')))
key('meta_l', '3'); nap(0.6); shot('495-there'); check("it is on the third desktop", not ground('495-there', 660, 440), pixel('495-there', 660, 440))
typ('c'); check("and active there", last('two', 'text').endswith('c'), last('two', 'text'))
key('meta_l', 'ctrl', 'shift', 'right'); nap(0.6); shot('496-carried'); check("Super+Ctrl+Shift+Right takes it along", not ground('496-carried', 660, 440), pixel('496-carried', 660, 440))
key('meta_l', '3'); nap(0.6); shot('497-left'); check("leaving the third empty", ground('497-left', 660, 440), pixel('497-left', 660, 440))
key('meta_l', 'ctrl', 'right'); key('meta_l', 'ctrl', 'right'); key('meta_l', 'ctrl', 'right'); nap(0.6); shot('498-round')
check("the desktops go round: three on from the third is the second", ground('498-round', 660, 440), pixel('498-round', 660, 440))
key('alt', 'tab'); nap(0.6); shot('499-tab'); check("Alt+Tab stays on its desktop", ground('499-tab', 660, 440), pixel('499-tab', 660, 440))
key('meta_l', '4'); key('meta_l', 'd'); key('meta_l', 'd'); nap(0.6); shot('4910-shown')
check("show desktop keeps to its own desktop", not ground('4910-shown', 660, 440), pixel('4910-shown', 660, 440))
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3"); check("no errors", errs.strip() == '', errs)
