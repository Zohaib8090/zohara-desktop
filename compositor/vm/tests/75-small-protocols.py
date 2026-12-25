# session: start-zshell.sh
# Small protocols: keyboard-shortcuts-inhibit. guest/inhibit-client.py asks for the shortcuts to be left alone and writes
# what it is told and which keys it gets (evdev codes: A is 30, N is 49). While it is in use it gets Super+A; Super+Escape
# gives the shortcuts back, and they stay even though the client asks again at once; after going to another program and
# back it has them again. The other small protocols and pointer gestures are not exercised. NOT RUN in a VM (the client
# and the focus changes were tried against the nested compositor, where no keys can be pressed).
client = lambda: sh('cat /tmp/wmtest/inhibit.log 2>/dev/null').splitlines()
ready = lambda: client().count('inhibit:ready')
got = lambda code: client().count(f'key {code}')
try:
    nap(3)
    sh(ENV + " setsid python3 -u inhibit-client.py /tmp/wmtest/inhibit.log again > inhibit.err 2>&1 < /dev/null &")
    check("the program in use gets the shortcuts off", wait_for(lambda: ready() == 1, 20), (client(), sh('cat /tmp/wmtest/inhibit.err')))
    nap(1)
    key('meta_l', 'a'); nap(1)
    check("Super+A goes to the program", got(30) == 1, client())
    key('meta_l', 'esc'); nap(1.5)
    check("Super+Escape gives the shortcuts back", 'inhibit:off' in client(), client())
    check("asking again at once does not take them again", ready() == 1, client())
    key('meta_l', 'n'); nap(1); key('meta_l', 'n'); nap(1)
    check("a shortcut no longer reaches the program", got(49) == 0, client())
    key('alt', 'tab'); nap(1.5); key('alt', 'tab'); nap(1.5)
    check("after going to another program and back they are off again", ready() == 2, client())
finally:
    sh('pkill -f "inhibit-client.py"')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("the session still runs, with no panic", errs.strip() == '' and sh('pgrep -nx zohara-session').strip() != '', errs)
