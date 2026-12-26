# session: start-zshell.sh
# Start menu search (D116): a typing slip still finds the program, the program started more often comes first among
# equal matches (and so is what Enter starts), 'wifi' and Enter open Settings' network page, Down and the arrows move in
# the results, and `rank_by_use = false` puts the order back by name.
# Stand-ins: two programs, Calcapple and Calcberry, whose Exec line appends their name to a file, and a zohara-settings
# script that writes its arguments, in a folder that is first on the PATH of a second session (a real one stays as it
# is; the test stops unless the shell's own PATH says the stand-in comes first).
# NOT TESTED: the "Forget what I use" button (its place is not known; a picture is kept, and clearing is unit tested),
# the real Settings program, finger use.
LAUNCHER = (25, 776)
STARTED = '/tmp/wmtest/calc-started'
ASKED = '/tmp/wmtest/settings-asked'
STAND = '/tmp/zl142'
RECORD = '~/.local/state/zohara/app-use.tsv'
started = lambda: sh(f'cat {STARTED} 2>/dev/null').split()
asked = lambda: sh(f'cat {ASKED} 2>/dev/null').splitlines()
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()

def open_menu():
    # the guest drops a position it already has, also one left by an earlier test: then the click lands where the new
    # session's pointer is, not on the button
    vm.move(600, 500); nap(0.5)
    click(*LAUNCHER); nap(2)

def search(text, *then):
    """Opens the menu, types and presses the keys named (Enter alone without any)."""
    open_menu()
    typ(text); nap(1.5)
    for name in then or ('ret',):
        key(name); nap(0.5)
    nap(2)

def last_started(text, *then):
    before = len(started())
    search(text, *then)
    now = started()
    return now[before:]

try:
    for name in ('Calcapple', 'Calcberry'):
        sh(f'cat > /tmp/wmtest/apps/{name.lower()}.desktop',
           f'[Desktop Entry]\nType=Application\nName={name}\nExec=sh -c "echo {name} >> {STARTED}"\n'.encode())
    sh(f'mkdir -p {STAND} && cat > {STAND}/zohara-settings && chmod 755 {STAND}/zohara-settings',
       f'#!/bin/sh\nprintf \'%s\\n\' "$@" >> {ASKED}\n'.encode())
    sh(f'rm -f {RECORD} {STARTED} {ASKED}')
    session('sh /tmp/wmtest/start-zshell.sh', env=[f'PATH={STAND}:/usr/local/bin:/usr/bin:/bin'])
    nap(4)
    path = sh("sudo cat /proc/$(pgrep -nf '[z]ohara-shell --config-dir')/environ | tr '\\0' '\\n' | grep '^PATH='").strip()
    if not path.startswith(f'PATH={STAND}:'):
        raise RuntimeError(f'the stand-in is not first on the shell\'s PATH: {path!r}')

    got = last_started('calc')
    check("with no record, 'calc' and Enter start the first by name", got == ['Calcapple'], got)
    check("and the shell logs it", any(l.startswith('launched:') and 'calcapple' in l for l in events()), events()[-5:])
    for turn in (1, 2):
        got = last_started('calcb')
        check(f"'calcb' starts Calcberry ({turn})", got == ['Calcberry'], got)
    got = last_started('calc')
    check("now the one used more comes first", got == ['Calcberry'], got)
    got = last_started('calcaplpe')
    check("two letters swapped still find the program", got == ['Calcapple'], got)

    got = last_started('calc', 'down', 'ret')
    check("Down then Enter starts the first result", got == ['Calcberry'], got)
    got = last_started('calc', 'down', 'right', 'ret')
    check("and the arrows move among the results", got == ['Calcapple'], got)

    open_menu()
    typ('calc'); nap(1.5); shot('1420-results-forget')
    key('esc'); nap(1); key('esc'); nap(1)

    search('wifi')
    check("'wifi' and Enter ask Settings for the network page", asked() == ['--page', 'Network & internet'], asked())

    sh("sed -i 's/^\\[launcher\\]/[launcher]\\nrank_by_use = false/' /tmp/wmtest/conf/desktop.toml"); nap(4)
    record = sh(f'cat {RECORD}')
    got = last_started('calc')
    check("with rank_by_use off the order is by name again", got == ['Calcapple'], got)
    check("and nothing more is recorded", sh(f'cat {RECORD}') == record, (record, sh(f'cat {RECORD}')))

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    key('esc'); nap(1)
    sh(f'rm -rf {STAND}; rm -f {RECORD} {STARTED} {ASKED} /tmp/wmtest/apps/calcapple.desktop /tmp/wmtest/apps/calcberry.desktop')
