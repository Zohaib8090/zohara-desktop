# session: start.sh
# Window handling, part 2: shaking a dragged title bar sends the other windows of the desktop down (the compositor logs
# `shake: N windows down`), and shaking again brings them back (`shake: N windows back`). Focus follows the pointer
# with `[windows] focus = "hover"` in the settings (the window under the pointer becomes active without a click).
# Not checked here: where a new window opens with `place = "center"` (the state lines carry no place; look at the
# picture), and xdg-activation attention (no guest program asks for it yet). ONE and TWO are closed first, so that the
# windows cascade from the top left under the 44 point bar: SHKA at (80, 104), SHKB (112, 136), SHKC (144, 168).
def button(down):
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'down': down, 'button': 'left'}}]}); nap(0.2)
journal = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a 'shake:' || true")
def shake_back_and_forth(x, y, swings=6, span=140):
    vm.move(x, y); nap(0.2); button(True); nap(0.2)
    # quick: three turns must fall within 0.9 s. The first swings may be lost while the program asks for the drag, and six
    # are too few to count as two shakes
    for i in range(swings):
        a, b = (x, x + span) if i % 2 == 0 else (x + span, x)
        for step in range(1, 5):
            vm.move(a + (b - a) * step // 4, y)
            time.sleep(0.02)
    button(False); nap(0.5)
logs = lambda: sh('cat /tmp/wmtest/shk-a.log /tmp/wmtest/shk-b.log /tmp/wmtest/shk-c.log 2>/dev/null')
last_active = lambda log: sh('grep -a " state " /tmp/wmtest/' + log + ' | tail -1').strip().endswith('active=True')
try:
    nap(3)
    sh('pkill -f "win[.]py ONE"; pkill -f "win[.]py TWO"'); nap(1.5)
    for n in 'abc':
        sh(ENV + f" setsid python3 -u win.py SHK{n} > /tmp/wmtest/shk-{n}.log 2>&1 < /dev/null &")
        nap(2.5)
    # the title bar of SHKA, above SHKB's resize edge, which reaches a little out of SHKB
    shake_back_and_forth(300, 114)
    check("shaking a dragged title bar sends the other windows down", 'shake: 2 windows down' in journal(), journal()[-300:])
    nap(1)
    shake_back_and_forth(300, 114)
    check("shaking again brings them back", 'shake: 2 windows back' in journal(), journal()[-300:])
    # SHKA is in use and on top; only SHKC is at (690, 300), only SHKA at (100, 200)
    vm.move(690, 300); nap(1)
    check("with the usual focus = \"click\" the pointer takes nothing", last_active('shk-a.log') and not last_active('shk-c.log'), [sh("grep -a \" state \" /tmp/wmtest/shk-%s.log | tail -3" % n) for n in "abc"])
    sh('mkdir -p ~/.config/zohara && cat > ~/.config/zohara/compositor.toml', b'[windows]\nfocus = "hover"\n')
    nap(3)
    vm.move(695, 305); nap(1)
    check("with focus = \"hover\" the window under the pointer takes the keyboard", last_active('shk-c.log') and not last_active('shk-a.log'), [sh("grep -a \" state \" /tmp/wmtest/shk-%s.log | tail -3" % n) for n in "abc"])
    vm.move(100, 200); nap(1)
    check("and the next one when the pointer moves on to it", last_active('shk-a.log') and not last_active('shk-c.log'), [sh("grep -a \" state \" /tmp/wmtest/shk-%s.log | tail -3" % n) for n in "abc"])
finally:
    button(False)
    sh('pkill -f "win[.]py SHK"; rm -f ~/.config/zohara/compositor.toml')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("the session still runs, with no panic", errs.strip() == '' and sh('pgrep -nx zohara-session').strip() != '', errs)
