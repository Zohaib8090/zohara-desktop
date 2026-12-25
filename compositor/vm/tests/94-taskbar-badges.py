# session: start-zshell.sh
# Badges, progress lines and attention marks on the taskbar's buttons, from the launcher signals that programs send on the
# session bus (Unity's LauncherEntry: count, progress, urgent). A stand-in program (guest/launcher-pretend.py, app id
# zpretend) sends them, one update for each line the test appends to a command file. The shell logs what each button shows
# as `badge:`, `progress:` and `attention:` words in events.log; those words are what is checked here. Not checked: the
# badge and the line on the screen (screenshot `94-badges` only), the window's attention request through xdg-activation
# (it needs a program that asks without a token), and the badge of a grouped button.
from drive import HERE, ENV, SHOTS, vm
import os
BUS = ENV + ' export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; '
CMDS = '/tmp/wmtest/pretend.cmd'
PID = '/tmp/wmtest/pretend.pid'
events = lambda: sh('cat /tmp/wmtest/events.log').split()
def command(line):
    sh(f'echo "{line}" >> {CMDS}'); nap(1.5)
def stop():
    sh(f'kill $(cat {PID}) 2>/dev/null; rm -f {CMDS} {PID}')
try:
    session('sh /tmp/wmtest/start-zshell.sh')
    sh(f'rm -f {CMDS}; touch {CMDS}')
    sh(BUS + f' setsid python3 -u launcher-pretend.py zpretend {CMDS} > /tmp/wmtest/pretend.log 2>&1 < /dev/null & echo $! > {PID}')
    nap(5)
    errs = sh("grep -i -E 'error|traceback' /tmp/wmtest/pretend.log")
    check("the stand-in program starts and has a window", errs.strip() == '' and sh(f'cat {PID}').strip() != '', errs)

    mark = len(events())
    command('count 150')
    check("a count over 99 says 99+ on the program's button", 'badge:99+' in events()[mark:], events()[mark:])
    mark = len(events())
    command('count 7')
    check("a count of 7 says 7", 'badge:7' in events()[mark:], events()[mark:])
    mark = len(events())
    command('count 0')
    check("a count of 0 hides the badge", 'badge:none' in events()[mark:], events()[mark:])
    mark = len(events())
    command('count 7')
    check("the count comes back", 'badge:7' in events()[mark:], events()[mark:])

    mark = len(events())
    command('progress 0.4')
    check("a progress of 0.4 says 40 per cent", 'progress:40' in events()[mark:], events()[mark:])
    mark = len(events())
    command('progress 1.7')
    check("a progress over 1 is kept to 100 per cent", 'progress:100' in events()[mark:], events()[mark:])

    mark = len(events())
    command('urgent 1')
    check("an urgent launcher entry marks the button", 'attention:on' in events()[mark:], events()[mark:])
    shot('94-badges')
    mark = len(events())
    command('urgent 0')
    check("the mark goes when the program is no longer urgent", 'attention:off' in events()[mark:], events()[mark:])

    mark = len(events())
    command('urgent 1')
    check("urgent again, for the test of a program that goes", 'attention:on' in events()[mark:], events()[mark:])
    mark = len(events())
    # its bus name goes and its window stays: a window that closes takes its button, and no words, with it
    command('leave')
    nap(3)
    gone = events()[mark:]
    check("when the program's name goes, its badge goes", 'badge:none' in gone, gone)
    check("and its progress line", 'progress:none' in gone, gone)
    check("and its attention mark", 'attention:off' in gone, gone)

    errs = sh("grep 'launcher badges' /tmp/wmtest/shell.log")
    check("the shell could read the bus (no launcher badges error)", errs.strip() == '', errs)
    errs = sh("grep -i -E 'panic|CRITICAL' /tmp/wmtest/shell.log")
    check("no panic in the shell", errs.strip() == '', errs)
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic in the compositor", errs.strip() == '', errs)
finally:
    stop(); nap(2)
