# session: start-zshell.sh
# Taskbar step 1 (Lane D, D1): running marks, the Task View button and the bar's menu. A task button with a window shows a
# pill on the screen-edge side of the bar: short (6) for a background window, long (16) for the window in use, and it
# follows the focus. The Task View button (right after the start button) toggles the overview, and a right click on an
# empty part of the bar opens its menu: Show desktop minimises the windows. The pills are found by the preset's accent
# (#3584e4) in the bar; the shell's events `run:on` and `run:active` are read from events.log as well.
# Run in the VM on 2026-12-25 (9/9). TASK_VIEW is the button's middle within a few points (read from 1380-one.png).
# NOT TESTED: the focus of the menu's first entry (the test presses Enter on it), a pinned program that is not running (no
# pill), a vertical bar, a finger held on the bar (the 600 ms hold), the Task manager and Settings entries,
# an auto-hiding bar held open by the menu, the overview by the keyboard, and the lock
# screen (no menu, no overview).
import subprocess

from drive import SHOTS, check, click, key, nap, results, session, sh, shot, state, vm

TASK_VIEW = (73, 776)               # right after the start button
ONE, TWO = (132, 776), (212, 776)   # the windows' buttons, as in test 29
EMPTY = (640, 776)                  # the spacer between the tasks and the clock
ACCENT = '#3584E4'

def right(x, y):
    vm.move(x, y); nap(0.5)
    for down in (True, False):
        vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': 'right', 'down': down}}]})
        nap(0.2)

def pills(name):
    """The widths of the accent-coloured stretches along the bar, left to right: the running pills."""
    text = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-crop', '1280x48+0+752', '+repage', 'txt:-'],
                          capture_output=True, text=True, check=True).stdout
    columns = sorted({int(line.split(',')[0]) for line in text.splitlines()[1:] if ACCENT in line.upper()})
    runs = []
    for x in columns:
        if runs and x - runs[-1][1] <= 2:
            runs[-1][1] = x
        else:
            runs.append([x, x])
    return [last - first + 1 for first, last in runs]

def differ(a, b):
    """How many pixels above the bar differ between two pictures (counted by hand: `compare -metric AE` of
    ImageMagick 7.1.2 reports about a tenth of them when the two colours are close, as the menu's and the wallpaper's)."""
    r = subprocess.run(['magick', f'{SHOTS}/{a}.png', f'{SHOTS}/{b}.png', '-crop', '1280x752+0+0', '+repage',
                        '-compose', 'difference', '-composite', '-separate', '-evaluate-sequence', 'max',
                        '-threshold', '3%', '-format', '%[fx:mean*w*h]', 'info:'], capture_output=True, text=True, check=True)
    return float(r.stdout)

def events():
    return sh('cat /tmp/wmtest/events.log').splitlines()

def picture(name):
    # the pointer is taken to the empty part first, so no button is lit and no tooltip is up
    vm.move(*EMPTY); nap(1.5); shot(name)

try:
    nap(3)
    click(*ONE); nap(1)
    picture('1380-one')
    mark = len(events())
    click(*TWO); nap(1)
    picture('1381-two')
    first, second = pills('1380-one'), pills('1381-two')
    check("ONE in use: a long pill under it and a short one under TWO",
          len(first) == 2 and first[0] >= 12 and first[1] <= 8, first)
    check("the long pill follows the focus to TWO", len(second) == 2 and second[0] <= 8 and second[1] >= 12, second)
    told = events()[mark:]
    check("the shell reports the pills", any('run:active' in l for l in told) and any('run:on' in l for l in told), told[-6:])

    # Task View: the overview comes up, and a second click takes it away
    click(*TASK_VIEW); nap(1.5)
    picture('1383-overview')
    check("Task View opens the overview", differ('1381-two', '1383-overview') > 20000, differ('1381-two', '1383-overview'))
    click(*TASK_VIEW); nap(1.5)
    picture('1384-view-closed')
    check("and a second click takes it away", differ('1381-two', '1384-view-closed') < 2000,
          differ('1381-two', '1384-view-closed'))

    # a task button keeps its own menu: the bar's does not take the click
    mark = len(events())
    right(*ONE); nap(1)
    check("a right click on a task button opens its own menu", any('taskmenu:opened' in l for l in events()[mark:]),
          events()[mark:][-4:])
    key('esc'); nap(1)

    # the empty part of the bar: a right click opens its menu, and Show desktop minimises the windows. Task manager
    # stands above it where one is installed
    above = sh('command -v plasma-systemmonitor gnome-system-monitor missioncenter xfce4-taskmanager; true').strip() != ''
    right(*EMPTY); nap(1)
    shot('1385-bar-menu')
    check("a right click on the empty bar opens a menu", differ('1384-view-closed', '1385-bar-menu') > 10000,
          differ('1384-view-closed', '1385-bar-menu'))
    if above:
        key('down')
    key('ret'); nap(1.5)
    shot('1386-desktop')
    check("Show desktop from the bar's menu leaves no window active",
          state('two').get('active') is False and state('one').get('active') is False, (state('one'), state('two')))

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panics", errs.strip() == '', errs)
finally:
    sh('pkill -f "win.py ONE"; pkill -f "win.py TWO"; true')
    vm.move(640, 300)
    print('results', sum(results), 'of', len(results), flush=True)
