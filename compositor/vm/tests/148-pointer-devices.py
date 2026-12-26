# session: start3.sh
# D122: the touchpad's, mouse's and pointing stick's choices, felt through libinput on uinput devices (guest/pads.py,
# guest/stick.py) and read in a logging window (guest/pointerlog.py) under the pointer at 640,400. 272 is the left
# button, 273 the right, 274 the middle.
# NOT TESTED: how drag and drag lock feel on a real pad, a real trackpoint and its speed, disable-while-trackpointing
# (libinput pairs only devices it takes for one laptop's), edge scrolling, three-finger drag on a real pad.
SETTINGS = '~/.config/zohara/compositor.toml'
journal = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -aE 'gesture|settings|panic' || true").splitlines()
said = lambda: sh('cat /tmp/wmtest/ptr.log 2>/dev/null').splitlines()

def conf(text):
    sh('mkdir -p ~/.config/zohara && cat > ' + SETTINGS, text.encode()); nap(3)

def device(fifo, lines, wait=1.5):
    """Writes the lines to the device at once, and returns what the window was sent for them."""
    vm.move(640, 400); nap(0.5)
    mark = len(said())
    sh(f'cat > /tmp/{fifo}.fifo', ''.join(line + '\n' for line in lines).encode()); nap(wait)
    return said()[mark:]

pad = lambda *lines, **kw: device('pad', lines, **kw)
stick = lambda *lines, **kw: device('stick', lines, **kw)
buttons = lambda lines: [l for l in lines if l.startswith('button')]
LEFT = ['button 272 down', 'button 272 up']

try:
    sh(f'rm -f {SETTINGS}; sudo rm -f /tmp/pad.fifo /tmp/stick.fifo'); nap(1.5)
    for script, fifo in (('pads.py', 'pad'), ('stick.py', 'stick')):
        sh(f'sudo sh -c "setsid python3 /tmp/wmtest/{script} /tmp/{fifo}.fifo >/tmp/wmtest/{fifo}.dev 2>&1 </dev/null &"')
        check(f"the virtual {fifo} started", wait_for(lambda: 'ok' in sh(f'test -p /tmp/{fifo}.fifo && echo ok')), sh(f'cat /tmp/wmtest/{fifo}.dev'))
    sh(ENV + ' setsid python3 -u pointerlog.py > ptr.log 2>&1 < /dev/null &')
    check("the logging window is up", wait_for(lambda: 'drawn' in ' '.join(said()), 20), said())
    nap(2)

    conf('[touchpad]\ntap_drag = true\ndrag_lock = "off"\n')
    got = pad('tapdrag 20 0')
    check("tap, then slide: one press, motion, one release", buttons(got) == LEFT and 'motion' in got[got.index(LEFT[0]):got.index(LEFT[1])], got)
    conf('[touchpad]\ntap_drag = false\n')
    got = pad('tapdrag 20 0')
    check("with tap_drag off the slide is a motion with no button held", 'motion' in got and (LEFT[0] not in got or got.index(LEFT[1]) < got.index('motion', got.index(LEFT[0]))), got)

    conf('[touchpad]\ntap_drag = true\ndrag_lock = "timeout"\n')
    got = pad('tap 1', 'wait 80', 'start 1', 'by 15 0 300', 'lift', 'wait 100', 'start 1', 'by 15 0 300', 'lift', wait=2.5)
    check("with drag lock the button stays down while the finger is lifted and put back", buttons(got) == LEFT, got)

    conf('[touchpad]\ntap_buttons = "left-middle-right"\n')
    got = pad('tap 2')
    check("left-middle-right: a two-finger tap is the middle button", buttons(got) == ['button 274 down', 'button 274 up'], got)
    conf('')
    got = pad('tap 2')
    check("the key removed, a two-finger tap is the right button again", buttons(got) == ['button 273 down', 'button 273 up'], got)

    got = stick('both')
    check("unset, a three-button mouse's left and right stay two", sorted(buttons(got)) == sorted(LEFT + ['button 273 down', 'button 273 up']), got)
    conf('[mouse]\nmiddle_emulation = true\n')
    got = stick('both')
    check("middle_emulation: left and right together are the middle button", buttons(got) == ['button 274 down', 'button 274 up'], got)

    # libinput does this of its own; [trackpoint] turning it round shows that the compositor knows which device the stick is
    def scrolled():
        got = stick('stick press middle', 'stick move 0 60')
        got += stick('stick release middle')
        return {l.split()[2] for l in got if l.startswith('axis')}

    conf('')
    usual = scrolled()
    check("the pointing stick scrolls while its middle button is held", len(usual) == 1, usual)
    conf('[trackpoint]\nnatural_scroll = true\n')
    turned = scrolled()
    check("[trackpoint] natural_scroll turns the stick's scrolling round", len(turned) == 1 and turned != usual, (usual, turned))

    conf('[touchpad]\nthree_finger_drag = true\n')
    got = pad('start 3', 'wait 100', 'by 20 0 300', 'lift', wait=2.5)
    check("three fingers drag", buttons(got) == LEFT, got)
    mark = len(journal())
    pad('swipe 4 -45 0 150')
    check("and four fingers still change the desktop", any('gesture: desktop 1' in l for l in journal()[mark:]), journal()[mark:])
    pad('swipe 4 45 0 150')

    check("no settings were refused and nothing panicked", not any('not used' in l or 'panic' in l for l in journal()), journal()[-6:])
finally:
    sh(f'rm -f {SETTINGS}; sudo pkill -f "[p]ads.py /tmp/pad.fifo"; sudo pkill -f "[s]tick.py"; pkill -f "[p]ointerlog.py"; sudo rm -f /tmp/pad.fifo /tmp/stick.fifo')
