# session: start-zshell.sh
# Sign out, restart and shut down wait for the open programs first (Lane D, D3). Three sessions, each fresh:
# 1. two normal windows (ONE and TWO from start-zshell.sh): Shut down asks both to close and then runs the stand-in
#    systemctl poweroff. The shell logs the entry.
# 2. an unsaved window (unsaved.py KEEP, which refuses every close): the card waits and lists it. Go back (Escape) runs
#    nothing. A second Shut down asks again; then the window is told to discard its changes (SIGUSR1, a stand-in for
#    answering its Save question by hand): it closes, and then poweroff runs.
# 3. the same window: "Shut down anyway" (Tab, Enter on the card) runs poweroff at once, and the window stays open.
# The stand-ins for systemctl and loginctl are first on the session's PATH and only append to /tmp/wmtest/power.log, so the
# real machine is never asked to stop.
# Before anything is shut down the shell's PATH is read, and the test stops unless the stand-ins are first on it.
# Run in the VM on 2026-12-25 (16/16). The pictures are 1399 to 1401.
# NOT TESTED: a real sign-out, restart or shutdown (only the stand-ins run), Sleep and Lock (they must still act at once; no
# check here), a program's own Save question on the card, a window that refuses to close but whose card lists more than eight
# titles, and the card's look (only pictures are saved).
from drive import ENV, check, click, key, nap, pixel, results, session, sh, shot, vm

STAND = '/tmp/wmtest/stand'
POWER = '/tmp/wmtest/power.log'
SHUT = (130, 716)               # the Shut down row, one row under Restart (676 in test 68)
CARD = (1200, 700)              # inside the card, which stands 16 above the bar (752) in the right corner


def write(path, text, run=False):
    sh(f'cat > {path}' + (f' && chmod +x {path}' if run else ''), text.encode())


def lines(name):
    return sh(f'cat /tmp/wmtest/{name} 2>/dev/null').splitlines()


def power():
    return sh(f'cat {POWER} 2>/dev/null').splitlines()


def count(name, word):
    return sum(1 for line in lines(name) if word in line)


def running(pattern):
    """How many processes have this command line. The pattern is written with a bracket so that pgrep does not find itself."""
    return int(sh(f"pgrep -fc '{pattern}' || true").strip() or 0)


def stand_in_path():
    return f'PATH={STAND}:/usr/local/bin:/usr/bin:/bin'


def shut_down():
    """Super+X, Shut down, and the question's second button (Cancel has the focus, so Tab moves to Shut down; then Enter)."""
    # never ask a shell that would reach the real systemctl
    path = sh("sudo cat /proc/$(pgrep -nf '[z]ohara-shell --config-dir')/environ | tr '\\0' '\\n' | grep '^PATH='").strip()
    if not path.startswith(f'PATH={STAND}:'):
        raise RuntimeError(f'the stand-ins are not first on the shell\'s PATH: {path!r}')
    key('meta_l', 'x'); nap(3)
    # the guest drops an absolute position it already has, so a new session would not see the pointer move to where the
    # last one left it
    vm.move(640, 300); nap(0.5)
    click(*SHUT); nap(1.5)
    key('tab'); nap(0.5)
    key('ret'); nap(1)


# the stand-ins, written before the sessions start: they append to the power log and do nothing else
sh(f'mkdir -p {STAND} && rm -f {POWER}')
write(f'{STAND}/systemctl', f'#!/bin/sh\necho "systemctl $*" >> {POWER}\n', run=True)
write(f'{STAND}/loginctl', f'#!/bin/sh\necho "loginctl $*" >> {POWER}\n', run=True)

try:
    # 1: two normal windows close, and poweroff runs
    session('sh /tmp/wmtest/start-zshell.sh', env=[stand_in_path()])
    nap(5)
    mark = len(power())
    events_before = sh('cat /tmp/wmtest/events.log').splitlines()
    shut_down()
    nap(7)
    check("Shut down asks both windows to close", count('one.log', 'closed') == 1 and count('two.log', 'closed') == 1,
          (lines('one.log')[-2:], lines('two.log')[-2:]))
    check("then the stand-in poweroff runs", any('systemctl poweroff' in l for l in power()[mark:]), power()[mark:])
    check("and the shell logs the entry", 'power:shutdown' in sh('cat /tmp/wmtest/events.log').splitlines()[len(events_before):],
          events_before[-3:])

    # 2: an unsaved window refuses; the card waits, Go back runs nothing, a second Shut down and a discard run poweroff
    session('sh /tmp/wmtest/start-zshell.sh', env=[stand_in_path()])
    nap(5)
    sh(f'{ENV} setsid python3 -u unsaved.py KEEP > /tmp/wmtest/unsaved.log 2>&1 < /dev/null &')
    nap(4)
    check("the unsaved window is up", running('unsaved[.]py KEEP') == 1, running('unsaved[.]py KEEP'))
    shot('1399-before')
    mark = len(power())
    shut_down()
    nap(9)
    shot('1400-card')
    check("the unsaved window refused the close", count('unsaved.log', 'refused') >= 1, lines('unsaved.log'))
    check("no poweroff while it waits", not any('poweroff' in l for l in power()[mark:]), power()[mark:])
    check("the card is up for it", pixel('1400-card', *CARD) != pixel('1399-before', *CARD), pixel('1400-card', *CARD))
    key('esc'); nap(2)
    shot('1401-back')
    check("Escape is Go back: the card is gone", pixel('1401-back', *CARD) == pixel('1399-before', *CARD), 'card still there')
    check("and nothing runs after Go back", not any('poweroff' in l for l in power()[mark:]), power()[mark:])

    shut_down()
    nap(9)
    check("a second Shut down asks again", count('unsaved.log', 'refused') >= 2, lines('unsaved.log'))
    sh("pkill -USR1 -f 'unsaved[.]py KEEP'"); nap(4)
    check("discarding closes the window", count('unsaved.log', 'closed') == 1, lines('unsaved.log'))
    check("and then poweroff runs", any('systemctl poweroff' in l for l in power()[mark:]), power()[mark:])

    # 3: the same window; Shut down anyway runs poweroff at once and leaves the window open
    session('sh /tmp/wmtest/start-zshell.sh', env=[stand_in_path()])
    nap(5)
    sh(f'{ENV} setsid python3 -u unsaved.py KEEP > /tmp/wmtest/unsaved.log 2>&1 < /dev/null &')
    nap(4)
    mark = len(power())
    shut_down()
    nap(9)
    key('tab'); nap(0.5)
    key('ret'); nap(2)
    check("Shut down anyway runs poweroff at once", any('systemctl poweroff' in l for l in power()[mark:]), power()[mark:])
    check("and the window is still open", running('unsaved[.]py KEEP') == 1, running('unsaved[.]py KEEP'))
    check("it was never closed", count('unsaved.log', 'closed') == 0, lines('unsaved.log'))

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    sh(f"pkill -f 'unsaved[.]py KEEP'; rm -f {POWER}; true")
    print('results', sum(results), 'of', len(results), flush=True)
