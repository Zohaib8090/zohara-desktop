# session: start.sh
# Window handling, part 1: Alt+` (grave) switches between the windows of the program in use, with the same panel as
# Alt+Tab, and Delete in the panel closes the chosen window. PROGA is one program with two windows and an app_id of its
# own (`win.py PROGA alone twin`); OTHER, ONE and TWO are another program. A quick Alt+` goes to PROGA's other window;
# tapping grave twice with Alt held comes round to the window in use; Delete closes the chosen one.
PANEL = (446, 384)   # inside the first row of a panel of two rows (see 64-switcher.py)
# The rows are the list here too: `switcher = "list"`.
def kdown(code, down):
    vm.qmp('input-send-event', {'events': [{'type': 'key', 'data': {'down': down, 'key': {'type': 'qcode', 'data': code}}}]}); nap(0.4)
logs = lambda: sh('cat /tmp/wmtest/proga.log /tmp/wmtest/other.log 2>/dev/null').splitlines()
def active(window):
    lines = [l for l in logs() if l.startswith(window + ' state ')]
    return bool(lines) and lines[-1].endswith('True')
in_use = lambda: (active('PROGA'), active('PROGA twin'))
closed = lambda prefix: [l for l in logs() if l.startswith(prefix) and l.endswith('closed')]
try:
    sh('mkdir -p ~/.config/zohara && cat > ~/.config/zohara/compositor.toml', b'[windows]\nswitcher = "list"\n'); nap(3)
    nap(3)
    sh(ENV + " setsid python3 -u win.py OTHER > /tmp/wmtest/other.log 2>&1 < /dev/null &")
    nap(3)
    sh(ENV + " setsid python3 -u win.py PROGA alone twin > /tmp/wmtest/proga.log 2>&1 < /dev/null &")
    nap(3)
    first = in_use()
    check("one window of PROGA has the keyboard", sum(first) == 1, (first, logs()[-5:]))
    key('alt', 'grave_accent'); nap(1)
    second = in_use()
    check("a quick Alt+` goes to PROGA's other window", sum(second) == 1 and second != first and not active('OTHER'), (first, second))
    shot('76-base'); base = pixel('76-base', *PANEL)
    kdown('alt', True); key('grave_accent'); key('grave_accent'); shot('76-panel')
    check("holding Alt+` shows the panel", pixel('76-panel', *PANEL) != base, (base, pixel('76-panel', *PANEL)))
    kdown('alt', False); nap(1)
    check("grave twice comes round to the window in use", in_use() == second, (second, in_use()))
    kdown('alt', True); key('grave_accent'); nap(0.6)
    key('delete'); nap(1.5)
    kdown('alt', False); nap(0.8)
    check("Delete closed one window of PROGA", len(closed('PROGA')) == 1, logs()[-6:])
    check("and no window of another program", not closed('OTHER'), logs()[-6:])
finally:
    kdown('alt', False)
    sh('pkill -f "win[.]py PROGA"; pkill -f "win[.]py OTHER"; rm -f ~/.config/zohara/compositor.toml')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("the session still runs, with no panic", errs.strip() == '' and sh('pgrep -nx zohara-session').strip() != '', errs)
