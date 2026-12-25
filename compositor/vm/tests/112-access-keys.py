# session: start-compositor-shell.sh
# shell: compositor
# Keyboard help (`[accessibility]`): sticky keys (one tap holds Shift or Ctrl for the next key, two taps lock it, a third
# lets go, two modifiers together latch nothing, and a tapped Super works our own shortcut), the shell's notice of what is
# held, slow keys (a short press types nothing), bounce keys (a quick repeat types nothing), mouse keys (the number pad
# moves the pointer and clicks) and the control socket switching them. What is typed is read from TWO's log, which window
# is in use from its state, the notice from the shell's event log.
# NOT TESTED here: any of it on the lock screen (no test password is typed), a held number pad key speeding up, dragging
# with KP_0 and KP_Decimal, the middle and right buttons, sticky keys with the mouse (Ctrl+click) or a finger.
CFG = '~/.config/zohara/compositor.toml'
FILE = '$XDG_RUNTIME_DIR/zohara-access-$WAYLAND_DISPLAY'
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
text = lambda: last('two', ' text ').split(' text ', 1)[-1]
in_use = lambda n: state(n).get('active') is True

def conf(body):
    sh(f'mkdir -p ~/.config/zohara && cat > {CFG}', ('[accessibility]\n' + body).encode()); nap(3)

def ask(words):
    code = ("import os,socket,sys; s=socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM); "
            "s.sendto(sys.argv[1].encode(), os.environ['XDG_RUNTIME_DIR']+'/zohara-control-'+os.environ['WAYLAND_DISPLAY'])")
    sh(ENV + f' python3 -c "{code}" \'{words}\''); nap(2)

def said(words, mark):
    for _ in range(20):
        if any(e == f'notice held {words}' for e in events()[mark:]):
            return True
        nap(0.25)
    return False

def press_for(code, millis):
    vm.qmp('send-key', {'keys': [{'type': 'qcode', 'data': code}], 'hold-time': millis}); nap()

try:
    conf('sticky_keys = true\n')
    mark = len(events())
    key('shift')
    check("a tapped Shift is said to be held", said('shift', mark), events()[mark:])
    shot('1120-held')
    mark = len(events())
    key('a')
    check("it goes to the next key", text() == 'A', text())
    check("and is then said to be let go", said('none', mark), events()[mark:])
    key('b')
    check("the key after that is as usual", text() == 'Ab', text())

    mark = len(events())
    key('shift'); key('shift')
    check("two taps lock it", said('shift-locked', mark), events()[mark:])
    key('c'); key('d')
    check("every key has it while locked", text() == 'AbCD', text())
    key('shift'); key('e')
    check("a third tap lets it go", text() == 'AbCDe', text())

    vm.press('shift', 'ctrl'); nap()
    key('f')
    check("two modifiers together latch neither", text() == 'AbCDef', text())

    key('ctrl'); key('a'); key('x')
    check("a tapped Ctrl works for the program (select all, then x replaces it)", text() == 'x', text())

    # our own shortcut: Super tapped, then M minimises the window in use; the tap alone opens no start menu
    mark = len(events())
    key('meta_l')
    check("a tapped Super alone opens nothing", not any(e.startswith('menu:open') for e in events()[mark:]), events()[mark:])
    key('m'); nap(1)
    check("then M is Super+M", in_use('one') and not in_use('two'), (state('one'), state('two')))
    ask('sticky-keys off')
    check("the control socket turns sticky keys off, and the state file says so",
          'sticky-keys off' in sh(ENV + f' cat {FILE}'), sh(ENV + f' cat {FILE}'))

    # a fresh session of the two windows: TWO in front and typed into again
    conf('slow_keys = true\nslow_delay_ms = 600\n')
    session('sh /tmp/wmtest/start-compositor-shell.sh', shell=True)
    key('q')
    check("with slow keys a short press types nothing", text() == '', text())
    press_for('w', 750)
    check("a long enough press types once", text() == 'w', text())

    conf('bounce_keys = true\nbounce_delay_ms = 1500\n')
    vm.press('z'); time.sleep(0.3); vm.press('z'); nap(2)
    check("with bounce keys a quick repeat types nothing", text() == 'wz', text())
    nap(1); key('z')
    check("a later press types again", text() == 'wzz', text())

    conf('mouse_keys = true\nmouse_speed = 64\n')
    check("TWO is in use before the number pad is tried", in_use('two'), (state('one'), state('two')))
    # one step to the left lands on the part of ONE that shows beside TWO, off TWO's resize edge (12 points)
    vm.move(154, 300); nap()
    key('kp_4'); key('kp_5'); nap(1)
    check("the number pad moves the pointer and clicks", in_use('one') and not in_use('two'), (state('one'), state('two')))
    shot('1121-mouse-keys')
    ask('mouse-keys off')
    check("and the control socket turns mouse keys off", 'mouse-keys off' in sh(ENV + f' cat {FILE}'), sh(ENV + f' cat {FILE}'))

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    sh(f"rm -f {CFG}; pkill -f 'win[.]py'; true")
