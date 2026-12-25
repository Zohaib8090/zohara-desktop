# session: start3.sh
# Switching the touch screen off (the quick settings tile, the control socket's `touchscreen on|off|toggle`; the
# shortcut has no key by default). touches.py is the counting window: it logs "touch down", "touch motion" and
# "touch cancel" for each touch it is sent. The compositor's state file is zohara-touchscreen-WAYLAND_DISPLAY in the
# runtime directory ("on yes|no" and "present yes|no"). The virtual touch screen is guest/finger.py (uinput, as the other touch tests).
# Checked here: a tap counts while the touch screen is on; with `touchscreen off` a tap counts nothing; `touchscreen on`
# counts again; a finger held when it goes off is cancelled and gets no motion after that; the state file says on, off
# and present;
# [touchscreen] enabled = false at sign-in starts it off.
# NOT checked here: a real touch screen; the refusal card (the VM always has a virtual keyboard and mouse, so off is
# allowed there); tablet mode (off is ignored there, unit test only); the on-screen keyboard not popping up from an
# ignored touch; that a mouse click still reaches a window while the touch screen is off (touches.py logs touches only);
# the tile and its target size (no picture is read); the touchscreen-toggle shortcut; the card text on the screen.
cfg = '~/.config/zohara/compositor.toml'
tlog = lambda: sh('cat /tmp/wmtest/touches.log 2>/dev/null').split('\n')
downs = lambda: tlog().count('touch down')
# of this session alone: an earlier compositor's file may still be there
state_file = lambda: sh(ENV + ' cat $XDG_RUNTIME_DIR/zohara-touchscreen-$WAYLAND_DISPLAY 2>/dev/null; true').strip()
def ask(word):
    code = ("import os,socket; socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM).sendto(b'" + word +
            "', os.environ['XDG_RUNTIME_DIR']+'/zohara-control-'+os.environ['WAYLAND_DISPLAY'])")
    sh(ENV + f' python3 -c "{code}"'); nap(2.5)
def write(text):
    sh(f"mkdir -p ~/.config/zohara && printf '{text}' > {cfg}"); nap(1)
def touches_window():
    sh(ENV + " setsid python3 -u touches.py > touches.log 2>&1 < /dev/null &"); nap(4)

sh('rm -f ' + cfg + '; mkdir -p ~/.config/zohara; pkill -f "[t]ouches.py"; true')
try:
    session('sh /tmp/wmtest/start3.sh')
    touches_window()
    finger('tap 640 400')
    check("a tap counts while the touch screen is on", downs() == 1, tlog())
    check("the state file says on and present", 'on yes' in state_file() and 'present yes' in state_file(), state_file())

    ask('touchscreen off')
    check("the state file says off", 'on no' in state_file(), state_file())
    finger('tap 640 400', 'tap 640 400')
    check("taps while off count nothing", downs() == 1, tlog())

    ask('touchscreen on')
    finger('tap 640 400')
    check("on again, a tap counts again", downs() == 2, tlog())

    # a finger held down when it goes off: nothing after that is followed
    finger('hold 300 300')
    ask('touchscreen off')
    check("a finger held when it goes off is taken back", 'touch cancel' in tlog(), tlog()[-6:])
    mark = len(tlog())
    finger('move 320 320', 'move 360 360', 'up')
    after = tlog()[mark:]
    check("a finger held when it goes off is not followed", 'touch motion' not in after and 'touch down' not in after, after[-6:])
    ask('touchscreen on')

    ask('touchscreen toggle')
    before = downs()
    finger('tap 640 400')
    check("toggle turns it off, and a tap counts nothing", downs() == before and 'on no' in state_file(), (state_file(), tlog()[-3:]))
    ask('touchscreen toggle')
    finger('tap 640 400')
    check("toggle again turns it on", downs() == before + 1 and 'on yes' in state_file(), state_file())

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager 2>/dev/null | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)

    # [touchscreen] enabled = false at sign-in: it starts off, and the file says so
    sh("pkill -f '[t]ouches.py'")
    write('[touchscreen]\\nenabled = false\\n')
    session('sh /tmp/wmtest/start3.sh')
    touches_window()
    check("enabled = false at sign-in starts the touch screen off", 'on no' in state_file(), state_file())
    finger('tap 640 400')
    check("and a tap counts nothing", downs() == 0, tlog())
finally:
    sh(f'rm -f {cfg}; pkill -f "[t]ouches.py"; true')
