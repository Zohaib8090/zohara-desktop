# session: start-zshell.sh
# Task groups: when the bar has no room for a button for each window, the windows of one program share one button with
# a count, and the shell logs `tasks:groups:N` each time the number of such buttons changes. With room (ONE, TWO and one
# more) nothing is grouped; eight windows with long titles do not fit, so their program's windows share a button; when
# they are closed the buttons separate again. The list of a group, its title buttons and its close buttons are not
# clicked here (shell-parts/tests/task_groups_gtk.rs does that); the look on the screen is not tested.
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
since = lambda mark: events()[mark:]
def groups(new):
    found = [l for l in new if l.startswith('tasks:groups:')]
    return int(found[-1].split(':')[-1]) if found else None
def start(i):
    sh(ENV + f" setsid python3 -u win.py G{i}-a-long-window-title > g{i}.log 2>&1 < /dev/null &")

try:
    nap(4)
    start(1); nap(4)
    check("with room for all, windows of one program are not grouped", groups(events()) == 0, events()[-5:])
    mark = len(events())
    for i in range(2, 9):
        start(i)
        nap(0.4)
    nap(8)
    shot('721-grouped')
    check("too many windows for the bar: their program's windows share a button", (groups(since(mark)) or 0) > 0, since(mark)[-5:])

    sh('pkill -f "win.py G[0-9]"'); nap(6)
    shot('722-separate')
    check("when the windows are gone the buttons are not grouped any more", groups(since(mark)) == 0, since(mark)[-5:])
finally:
    sh('pkill -f "win.py G[0-9]"')

errs = sh("grep -i -E 'panic|CRITICAL' /tmp/wmtest/shell.log")
check("no panic", errs.strip() == '', errs)
