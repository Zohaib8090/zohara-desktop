# session: start-zshell.sh
# env: ZOHARA_ANIMATION_MS=8000
# Minimise and restore towards the taskbar button. First with the place the shell itself reports: TWO's button is on the bar
# below, so TWO crosses the empty area under it. Then guest/rect.py says it is up in the top right corner.
# TWO starts near the top left and does not reach past x 700; on its way to and from that corner it crosses the area
# looked at here, which stays untouched when the window only fades where it is.
def differs(a, b):
    points = [(x, y) for x in range(720, 1180, 20) for y in range(20, 260, 20)]
    return [p for p in points if pixel(a, *p) != pixel(b, *p)]
def tell(line):
    sh(f"echo '{line}' > /tmp/wmtest/rect.fifo"); nap(1)
in_use = lambda n: state(n).get('active') is True
sh(ENV + " setsid python3 -u rect.py TWO rect.fifo > /dev/null 2>&1 < /dev/null &")
try:
    check("the helper sees the window", wait_for(lambda: 'rect found' in sh('cat /tmp/wmtest/rect.log'), 20), sh('cat /tmp/wmtest/rect.log'))
    below = lambda a, b: [p for p in [(x, y) for x in range(60, 400, 20) for y in range(500, 740, 20)] if pixel(a, *p) != pixel(b, *p)]
    vm.move(20, 600); nap(9)
    check("TWO is in use", in_use('two'), state('two'))
    key('meta_l', 'm'); nap(1.5); shot('710-to-bar'); nap(10); shot('710-minimised')
    check("minimising goes down to the button on the shell's bar", below('710-to-bar', '710-minimised'), len(below('710-to-bar', '710-minimised')))
    tell('activate'); shot('710-from-bar'); nap(10)
    check("and it comes back out of it", below('710-from-bar', '710-minimised'), len(below('710-from-bar', '710-minimised')))
    tell('rect 1200 0 60 30')
    shot('71-shown')
    key('meta_l', 'm'); shot('71-going'); nap(10); shot('71-minimised')
    check("minimising goes through the way to the button", differs('71-going', '71-minimised'), len(differs('71-going', '71-minimised')))
    check("nothing of it is left up there at the end", differs('71-minimised', '71-shown') == [], differs('71-minimised', '71-shown'))
    tell('activate'); shot('71-coming'); nap(10); shot('71-back')
    check("coming back grows out of the button", differs('71-coming', '71-minimised'), len(differs('71-coming', '71-minimised')))
    check("and it is in use again", in_use('two'), state('two'))
    # without a rectangle the window fades where it is: nothing crosses that area
    tell('rect 0 0 0 0'); key('meta_l', 'm'); shot('71-fading')
    check("with the rectangle taken away it only fades", differs('71-fading', '71-minimised') == [], differs('71-fading', '71-minimised'))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    sh('pkill -f "rect.py TWO"; rm -f /tmp/wmtest/rect.fifo')
