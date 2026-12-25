# session: start-compositor-shell.sh
# shell: compositor
# The accessibility page of quick settings: Super+Ctrl+A opens it; its switches set the compositor's keys (sticky keys on,
# then off); the magnifier takes two steps in; animations go off; a change made elsewhere over the control socket is
# followed (the colour filter). The choices are kept for the next start (zohara/access.toml in the state folder), and a
# settings file that changes after a choice wins over it, also after it is changed back. The tile shows by itself while an
# option is on. A drag of the text size slider goes on while the page follows the new size.
# NOT RUN: this file was written in the code work and has not been run in a virtual machine; none of its checks is known
# to pass.
# NOT TESTED: the colour filter's drop-down (only the socket's change is followed), the look of the page, the keys'
# filters themselves (test 112 has them), the held modifiers card staying up (only pictures would show it), a second screen.
CFG = '~/.config/zohara/compositor.toml'
ACCESS = '$HOME/.local/state/zohara/access.toml'
FILE = '$XDG_RUNTIME_DIR/zohara-access-$WAYLAND_DISPLAY'
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
state_now = lambda: sh(ENV + f' cat {FILE}')
kept = lambda: sh(f'cat {ACCESS} 2>/dev/null')

def ask(words):
    code = ("import os,socket,sys; s=socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM); "
            "s.sendto(sys.argv[1].encode(), os.environ['XDG_RUNTIME_DIR']+'/zohara-control-'+os.environ['WAYLAND_DISPLAY'])")
    sh(ENV + f' python3 -c "{code}" \'{words}\''); nap(2)

def conf(body):
    sh(f'mkdir -p ~/.config/zohara && cat > {CFG}', ('[accessibility]\n' + body).encode()); nap(2)

def places():
    # the shell reports where each named control is, in its event log (`quick:at`)
    lines = [e for e in events() if e.startswith('quick:at ')]
    return {n: tuple(map(int, b.split(','))) for n, b in (w.split('=') for w in lines[-1].split()[1:])} if lines else {}

def press(name, wait=2):
    box = places().get(name)
    if box is None:
        check(f'the control {name} is on the panel', False, sorted(places()))
        return
    x, y, w, h = box
    vm.move(x + w // 2, y + h // 2); nap(0.4); button(True); nap(0.1); button(False); nap(wait)

def restart():
    session('sh /tmp/wmtest/start-compositor-shell.sh', shell=True, keep_choices=True); nap(3)

size = lambda: float((sh(ENV + ' cat $XDG_RUNTIME_DIR/zohara-text-size-$WAYLAND_DISPLAY').split() or ['0'])[0])

try:
    sh(f'rm -f {CFG} {ACCESS}')
    restart()

    # Super+Ctrl+A opens the page; the page's switches are there and every one is off at the start
    key('meta_l', 'ctrl', 'a'); nap(4)
    check("Super+Ctrl+A opens the accessibility page", 'qs-back' in places() and 'qs-acc-sticky-keys' in places(), sorted(places()))
    shot('1180-access-page')
    check("the page starts with sticky keys off and animations on", 'sticky-keys off' in state_now() and 'animations on' in state_now(), state_now())

    # a switch sets the compositor's key and is kept
    press('qs-acc-sticky-keys')
    check("the switch turns sticky keys on in the compositor", 'sticky-keys on' in state_now(), state_now())
    check("and the choice is kept in the state folder", 'sticky_keys = true' in kept(), kept())

    # the magnifier: two steps in
    press('qs-acc-magnifier-in'); press('qs-acc-magnifier-in'); nap(1)
    check("the magnifier goes two steps in", 'magnifier 2' in state_now(), state_now())

    # animations off from the page
    press('qs-acc-animations')
    check("the animations switch turns animations off", 'animations off' in state_now(), state_now())

    # a change made elsewhere over the control socket is followed: the page is drawn again
    mark = len(events())
    ask('colour-filter invert'); nap(1)
    check("a colour filter chosen elsewhere is in the state file", 'colour-filter invert' in state_now(), state_now())
    check("and the open page shows it", any(e.startswith('quick:access ') and 'filter=invert' in e for e in events()[mark:]), events()[mark:][-6:])
    shot('1181-access-followed')

    # the choices come back after a restart
    restart()
    check("sticky keys are on after a restart", 'sticky-keys on' in state_now(), state_now())
    check("the magnifier step is kept after a restart", 'magnifier 2' in state_now(), state_now())
    check("animations stay off after a restart", 'animations off' in state_now(), state_now())
    check("the colour filter is kept after a restart", 'colour-filter invert' in state_now(), state_now())

    # the tile shows by itself while an option is on, and is hidden once none is
    ask('colour-filter off'); ask('magnifier off'); ask('sticky-keys off'); nap(1)
    ctl = lambda c: (sh(f'echo "{c}" > /tmp/wmtest/ctl'), nap(2))
    ctl('quick-settings'); nap(3)
    check("the accessibility tile is hidden while no option helps", 'qs-net' in places() and 'qs-tile-accessibility' not in places(), sorted(places()))
    ask('sticky-keys on'); nap(1)
    ctl('quick-settings'); nap(1); ctl('quick-settings'); nap(3)
    check("the tile shows by itself while an option is on", 'qs-tile-accessibility' in places(), sorted(places()))
    ask('sticky-keys off'); nap(1)

    # a settings file that changes after a choice wins over it: sticky keys are chosen on, then the file says on and
    # later off. The choice made before the file changed must not come back
    ask('sticky-keys on'); nap(1)
    check("sticky keys are the last choice, on", 'sticky_keys = true' in kept(), kept())
    conf('sticky_keys = true\n')
    restart()
    check("a settings file that changed wins over the choice made before it", 'sticky-keys on' in state_now(), state_now())
    conf('sticky_keys = false\n')
    restart()
    check("and the old choice does not come back when the file is changed back", 'sticky-keys off' in state_now(), state_now())

    # Super+Ctrl+A opens the page and closes it again
    key('meta_l', 'ctrl', 'a'); nap(3)
    check("Super+Ctrl+A opens the page again", 'qs-acc-sticky-keys' in places(), sorted(places()))
    # the text size slider is held, moved, held on while the page follows the new size, and moved on
    if 'qs-text' in places():
        x, y, w, h = places()['qs-text']
        vm.move(x + w // 5, y + h // 2); nap(0.4); button(True); nap(0.2)
        vm.move(x + w * 2 // 5, y + h // 2); nap(3)
        half = size()
        x, y, w, h = places()['qs-text']
        vm.move(x + w * 9 // 10, y + h // 2); nap(0.5); button(False); nap(3)
        check("a drag of the text size slider goes on while the page follows", size() > half + 0.2, (half, size()))
    else:
        check("the text size slider is on the page", False, sorted(places()))
    mark = len(events())
    key('meta_l', 'ctrl', 'a'); nap(2)
    check("Super+Ctrl+A again closes the page", 'quick:closed' in events()[mark:], events()[mark:][-6:])

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    button(False)
    sh(f"rm -f {CFG} {ACCESS} $HOME/.local/state/zohara/text-size.toml; pkill -f 'win[.]py'; true")
