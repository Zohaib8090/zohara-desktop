# session: start-compositor-shell.sh
# shell: compositor
# Taskbar by mouse (D117; the shell is the compositor's own, the only one End task is taken from): the wheel over the
# task buttons goes to the next or previous window; text dragged and held over a button brings its window forward, a
# short pass does not, and the drag leaves nothing stuck; a right click on the Start button opens the Super+X menu; End
# task takes two Enters and ends that program alone, and the same request from another program is refused.
# Places as in tests 11 and 78: ONE's button at (132, 776), TWO in use and in front at the start, its text field 32
# points down and right of ONE's.
# NOT RUN yet (written while the test VMs were busy).
# NOT TESTED: the drag over an auto-hidden bar, over a button that stands for a group, or with a finger; a touchpad's
# small scroll steps; the wheel on a bar too full for its buttons; End task on a minimised window or an X11 program.
import subprocess
from drive import SHOTS
ONE = (132, 776)
LAUNCHER = (25, 776)
TEXT = (157, 219)
events = lambda: sh('cat /tmp/wmtest/events.log').split()
in_use = lambda n: state(n).get('active') is True
running = lambda n: int(sh(f"pgrep -fc 'win[.]py {n}' || true").strip() or 0)

def press(which, down):
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': which, 'down': down}}]}); nap(0.2)

def wheel(which):
    press(which, True); press(which, False); nap(1.5)

def move(x, y, wait=0.3):
    vm.move(x, y); nap(wait)

def select_text():
    click(332, 219); key('ctrl', 'a'); typ('dragme'); key('ctrl', 'a'); nap(0.5)

def drag_to_button(hold):
    """Picks the selected text up in TWO and holds it over ONE's button."""
    move(*TEXT)
    press('left', True)
    for i in range(1, 9):
        move(TEXT[0] + (ONE[0] - TEXT[0]) * i // 8, TEXT[1] + (600 - TEXT[1]) * i // 8, 0.05)
    # GTK tells a widget of a drag by its motion: one jump onto the button says nothing, so it moves a little there
    move(*ONE, 0.05)
    move(ONE[0] + 4, ONE[1], hold)

check("TWO is in use at the start", in_use('two') and not in_use('one'), (state('one'), state('two')))
move(400, 300); move(*ONE, 1)
wheel('wheel-down')
check("the wheel goes to the next window", in_use('one'), (state('one'), state('two')))
wheel('wheel-down')
check("and round to the first again", in_use('two'), (state('one'), state('two')))
wheel('wheel-up')
check("the wheel up goes back", in_use('one'), (state('one'), state('two')))
wheel('wheel-up')
check("TWO is in use again", in_use('two'), (state('one'), state('two')))

# a short pass with text in hand
select_text()
drag_to_button(0.1)
move(600, 500, 1.5)
check("passing over a button brings nothing forward", in_use('two') and not in_use('one'), (state('one'), state('two')))
press('left', False); nap(1)

select_text()
drag_to_button(1.5)
shot('1430-held')
check("held over a button its window comes forward", in_use('one'), (state('one'), state('two')))
press('left', False); nap(1.5)
move(400, 300)
click(300, 187); key('ctrl', 'a'); typ('after')
check("and the pointer and keys work after a drop on the bar", last('one', 'text').endswith('after'), last('one', 'text'))

mark = len(events())
move(*LAUNCHER, 0.5); press('right', True); press('right', False); nap(2)
shot('1431-power')
check("a right click on Start opens the Super+X menu", 'power-menu:opened' in events()[mark:], events()[mark:][-5:])
check("and not the start menu", 'menu:opened' not in events()[mark:], events()[mark:][-5:])
key('esc'); nap(1.5)
check("which Esc closes", 'power-menu:closed' in events()[mark:], events()[mark:][-5:])

# the same request from a program that is not the shell
sh(ENV + """ python3 -c 'import os, socket; socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM).sendto(b"end-task python3 ONE", """
   """os.environ["XDG_RUNTIME_DIR"] + "/zohara-control-" + os.environ["WAYLAND_DISPLAY"])'""")
nap(4)
check("another program cannot end a task", running('ONE') == 1 and running('TWO') == 1, (running('ONE'), running('TWO')))
# without this the check above would also pass if the request had simply matched no window
log = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager")
check("because it was refused", 'ending a program asked for by another program than our shell' in log(), log()[-500:])

# End task is the last item of the button's menu
move(400, 300); move(*ONE, 0.5); mark = len(events()); press('right', True); press('right', False); nap(2)
said = events()[mark:]
menu = said.index('taskmenu:opened') if 'taskmenu:opened' in said else len(said)
check("the card of windows does not open over the menu", menu < len(said) and 'thumbs:opened' not in said[menu:], said)
key('shift', 'tab'); nap(0.5)
key('ret'); nap(1.5)
shot('1432-armed')
# the accent colour (session.toml) round the item with the keys, in the part of the screen above ONE's button
ring = subprocess.run(['magick', f'{SHOTS}/1432-armed.png', '-crop', '300x100+0+655', '+repage', '-fill', 'black',
    '-fuzz', '6%', '+opaque', '#3584e4', '-fill', 'white', '-opaque', '#3584e4', '-format', '%[fx:mean*w*h]', 'info:'],
    capture_output=True, text=True, check=True).stdout
check("the item Enter will press is ringed", float(ring) > 200, ring)
check("one press of End task ends nothing", running('ONE') == 1, running('ONE'))
key('ret'); nap(5)
shot('1433-ended')
check("the second ends that program", running('ONE') == 0, running('ONE'))
check("and leaves the other", running('TWO') == 1, running('TWO'))
# this session's journal alone: the unit's holds earlier tests' lines too
check("the compositor says it asked it to stop", 'force quit: TERM' in log(), log()[-500:])

errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("no panic", errs.strip() == '', errs)
