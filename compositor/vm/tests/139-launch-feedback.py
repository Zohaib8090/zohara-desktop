# session: start-zshell.sh
# Launch feedback (Lane D, D2): a program started from the shell shows a spinner on its pin until its window shows. A plain
# start within 3 s of the last one is ignored. A program that never shows a window loses its spinner after 10 s. A program
# whose entry says SingleMainWindow=true is brought forward from the Start menu instead of started twice.
# The programs are stand-ins in the test's apps folder, written before the session starts: slowone shows its window after
# 4 s (win.py with its own app id), neverone sleeps and never shows one, singleone has one main window. The three are pinned
# in the test's preset (conf/desktop.toml, edited after the start as test 123 does), so `zohara-shell --taskbar N` (the
# Super+Alt+N path) starts them: N is 1 to 3 in that order. singleone is started again from the Start menu by its name.
# Run in the VM on 2026-12-25 (12/12). The pictures are 1390 to 1398.
# NOT TESTED: real programs (foot, firefox), a middle click and a Shift+click (fresh starts), the placeholder button of a
# program that is not pinned, a single-window program on another desktop (the desktop switch on activation), and the
# look of the spinner (only pictures are saved).
import subprocess

from drive import ENV, SHOTS, check, key, nap, results, session, sh, shot, state, typ, vm, wait_for

BAND = (0, 752, 600, 800)           # x0, y0, x1, y1 of the left part of the bottom bar (the screen is 1280 by 800)
APPS = '/tmp/wmtest/apps'
PINNED = ['slowone', 'neverone', 'singleone']


def write(path, text, run=False):
    sh(f'cat > {path}' + (f' && chmod +x {path}' if run else ''), text.encode())


def entry(app, name, script, extra=''):
    write(f'{APPS}/{app}.desktop', f'[Desktop Entry]\nType=Application\nName={name}\nExec={script}\n{extra}')


def events():
    return sh('cat /tmp/wmtest/events.log').splitlines()


def band(name):
    """The bottom bar's left part as raw pixels: equal pictures have equal bytes."""
    x0, y0, x1, y1 = BAND
    r = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-crop', f'{x1 - x0}x{y1 - y0}+{x0}+{y0}', '+repage', 'rgb:-'],
                       capture_output=True)
    return r.stdout


def running(pattern):
    """How many processes have this command line. The pattern is written with a bracket so that pgrep does not find itself."""
    return int(sh(f"pgrep -fc '{pattern}' || true").strip() or 0)


def start(n, times=1):
    # several in one command, half a second apart: each command of its own takes seconds here (the journal is read for
    # the display's name), longer than the 3 s within which a second start is ignored
    sh(ENV + ' sleep 0.5; '.join([f' zohara-shell --taskbar {n};'] * times))


# the stand-in programs, written before the shell starts so that it reads their entries
sh(f'mkdir -p {APPS}')
write('/tmp/wmtest/d2-slow.sh', '#!/bin/sh\nsleep 4\ncd /tmp/wmtest && exec python3 -u win.py slowone alone > slowone.log 2>&1\n', run=True)
write('/tmp/wmtest/d2-never.sh', '#!/bin/sh\nexec sleep 600\n', run=True)
write('/tmp/wmtest/d2-single.sh', '#!/bin/sh\ncd /tmp/wmtest && exec python3 -u win.py singleone alone > singleone.log 2>&1\n', run=True)
entry('slowone', 'Slow one', '/tmp/wmtest/d2-slow.sh')
entry('neverone', 'Never one', '/tmp/wmtest/d2-never.sh')
entry('singleone', 'Single one', '/tmp/wmtest/d2-single.sh', 'SingleMainWindow=true\n')

try:
    session('sh /tmp/wmtest/start-zshell.sh')
    base = sh('cat /tmp/wmtest/conf/desktop.toml')
    pinned = f'type = "tasks"\npinned = {PINNED!r}'.replace("'", '"')
    sh('cat > /tmp/wmtest/conf/desktop.toml', base.replace('type = "tasks"', pinned, 1).encode())
    nap(5)
    check("the preset pins the three stand-ins", 'pinned = ' in sh('cat /tmp/wmtest/conf/desktop.toml'), 'no tasks part?')
    vm.move(640, 300); nap(1)
    shot('1390-before')
    before = band('1390-before')

    # slowone: the spinner shows while it starts, and a second start at once is ignored: one program comes up
    mark = len(events())
    start(1, times=2)
    nap(1.0)
    shot('1391-slow-waiting')
    check("the pin shows a spinner while its program starts", band('1391-slow-waiting') != before, 'bar unchanged')
    check("taskbar:1:launch is logged", any('taskbar:1:launch' in l for l in events()[mark:]), events()[mark:][-4:])
    wait_for(lambda: bool(state('slowone')), 20)
    nap(5)
    check("a second start within 3 s is ignored: one program", running('win[.]py slowone') == 1, running('win[.]py slowone'))
    shot('1392-slow-up')

    # neverone: its spinner shows, and is gone after 10 s with no window; the bar is then as it was before it started
    shot('1393-before-never')
    before_never = band('1393-before-never')
    start(2)
    nap(1.5)
    shot('1394-never-waiting')
    check("neverone's pin shows a spinner", band('1394-never-waiting') != before_never, 'bar unchanged')
    nap(11)
    shot('1395-never-gone')
    check("after 10 s with no window the spinner is gone", band('1395-never-gone') == before_never, 'bar still changed')

    # singleone from the Start menu: its window comes; a second start brings it forward and starts nothing
    # (Enter in the search box launches nothing, so Tab goes to the only result first)
    mark = len(events())
    key('meta_l'); nap(1); typ('single one'); nap(1); key('tab'); nap(0.5); key('ret'); nap(6)
    check("the Start menu's launch is logged", any('launched:singleone' in l for l in events()[mark:]), events()[mark:][-4:])
    check("its window is in use", state('singleone').get('active') is True, state('singleone'))
    key('meta_l', 'd'); nap(1.5)
    check("minimised by Super+D, it is no longer in use", state('singleone').get('active') is not True, state('singleone'))
    key('meta_l'); nap(1); typ('single one'); nap(1); key('tab'); nap(0.5); key('ret'); nap(2)
    check("a second start from the menu brings the window forward", state('singleone').get('active') is True, state('singleone'))
    check("and only one program was started", running('win[.]py singleone') == 1, running('win[.]py singleone'))

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    sh('pkill -f "win[.]py slowone"; pkill -f "win[.]py singleone"; pkill -f "sleep [6]00"; '
       f'rm -f {APPS}/slowone.desktop {APPS}/neverone.desktop {APPS}/singleone.desktop; true')
    vm.move(640, 300)
    print('results', sum(results), 'of', len(results), flush=True)
