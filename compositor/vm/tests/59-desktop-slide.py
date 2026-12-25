# session: start3.sh
# env: ZOHARA_ANIMATION_MS=8000
# Changing desktop: the windows of the desktop left slide off to one side while the new ones slide in from the other.
# Slowed down so it can be caught halfway.
ground = lambda n, x, y: pixel(n, x, y) == '1A1C24'
def differs(a, b):
    points = [(90, 300), (660, 440), (300, 600), (1100, 600)] + [(x, 440) for x in range(60, 1200, 60)]
    return [p for p in points if pixel(a, *p) != pixel(b, *p)]

click(392, 300); vm.move(1100, 700); nap(0.3)
key('meta_l', '1'); nap(10); shot('590-rest')
check("a window is on the first desktop", not ground('590-rest', 660, 440), pixel('590-rest', 660, 440))

# higher desktop: the old windows go to the left, out of the screen
key('meta_l', '2'); shot('591-leaving'); nap(10); shot('592-empty')
check("the first desktop's window is gone at the end", ground('592-empty', 660, 440) and ground('592-empty', 90, 300), (pixel('592-empty', 660, 440), pixel('592-empty', 90, 300)))
check("on the way the window is neither where it was nor gone", differs('591-leaving', '590-rest') and differs('591-leaving', '592-empty'), (differs('591-leaving', '590-rest'), differs('591-leaving', '592-empty')))

# lower desktop again: the window comes back from the left
key('meta_l', '1'); nap(1); shot('593-coming'); nap(10); shot('594-back')
check("back on the first desktop it is where it was", not differs('594-back', '590-rest'), differs('594-back', '590-rest'))
check("coming back passes through the middle", differs('593-coming', '592-empty') and differs('593-coming', '594-back'), (differs('593-coming', '592-empty'), differs('593-coming', '594-back')))

# two quick switches: nothing of the first desktop is left behind on the third
key('meta_l', '2'); nap(1); key('meta_l', '3'); nap(10); shot('595-third')
check("after two quick switches the third desktop is empty", ground('595-third', 660, 440) and ground('595-third', 90, 300), (pixel('595-third', 660, 440), pixel('595-third', 90, 300)))

# the desktops go round: right from the last goes to the first, and the window comes in from the right
key('meta_l', '4'); nap(10); key('meta_l', 'ctrl', 'right'); shot('596-round'); nap(10); shot('597-round-done')
check("Super+Ctrl+Right from the last goes to the first", not ground('597-round-done', 660, 440), pixel('597-round-done', 660, 440))
key('meta_l', 'ctrl', 'left'); shot('598-left'); nap(10); shot('599-left-done')
check("and Super+Ctrl+Left from the first goes to the empty last one", ground('599-left-done', 660, 440) and ground('599-left-done', 90, 300), (pixel('599-left-done', 660, 440), pixel('599-left-done', 90, 300)))

errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("no panics", not errs.strip(), errs)
