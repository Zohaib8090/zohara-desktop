# session: start-zshell.sh
# env: ZOHARA_ANIMATION_MS=8000
# A window that closes fades out where it was. Slowed down so it can be caught halfway.
def channel(name, x, y):
    return int(pixel(name, x, y)[:2], 16)
def between(a, mid, b):
    lo, hi = sorted((a, b))
    return lo + 12 < mid < hi - 12
# inside window TWO and outside ONE, as in test 44
AT = (660, 440)

nap(10); vm.move(1000, 200); shot('550-rest')
solid = channel('550-rest', *AT)
key('alt', 'f4'); shot('551-closing')
half = channel('551-closing', *AT)
nap(9); shot('552-gone')
gone = channel('552-gone', *AT)
check("the window was there and is gone", solid > 200 and gone < 60, (solid, gone))
check("a closed window fades out", between(gone, half, solid), (solid, half, gone))
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("no panics", not errs.strip(), errs)

# a window with the compositor's own title bar: foot, which leaves the frame to us
key('alt', 'f4'); nap(10)
sh(ENV + " setsid foot --title=FRAMED --window-size-pixels=500x300 -- sleep 600 > foot.log 2>&1 < /dev/null &"); nap(12)
vm.move(1000, 200); shot('553-framed')
dark = channel('553-framed', 300, 250)
key('alt', 'f4'); shot('554-framed-closing')
nap(9); shot('555-framed-gone')
half, gone = channel('554-framed-closing', 300, 250), channel('555-framed-gone', 300, 250)
check("a window with our title bar fades out too", gone < half < dark, (dark, half, gone))
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("and its title bar with it", pixel('554-framed-closing', 150, 45) != pixel('555-framed-gone', 150, 45), (pixel('553-framed', 150, 45), pixel('554-framed-closing', 150, 45), pixel('555-framed-gone', 150, 45)))
check("closing a framed window is safe", not errs.strip() and sh('pgrep -x foot || true').strip() == '', errs)
