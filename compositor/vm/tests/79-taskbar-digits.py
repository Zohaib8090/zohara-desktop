# session: start-zshell.sh
# Super+Alt+1 to 9 and `zohara-shell --taskbar N`: the Nth program of the taskbar is shown (its window is activated), or
# started when it is pinned and not running. The shell logs `taskbar:N:show`, `taskbar:N:launch` or `taskbar:N:none`.
# The VM's preset (session.toml) pins no programs, so the first program is that of ONE and TWO, and ONE, its first
# window, is the one shown. Super+D first minimises both, so that showing it can be seen. Super+1 is still the desktop,
# and it is not pressed here. Not tested: starting a pinned program.
events = lambda: sh('cat /tmp/wmtest/events.log').split()
in_use = lambda n: state(n).get('active') is True
try:
    nap(3)
    key('meta_l', 'd'); nap(1.5)
    check("both windows are minimised first", not in_use('one') and not in_use('two'), (state('one'), state('two')))
    mark = len(events())
    key('meta_l', 'alt', '1'); nap(1.5)
    check("Super+Alt+1 is told to show the first program", 'taskbar:1:show' in events()[mark:], events()[mark:][-5:])
    check("and its first window comes back and is in use", in_use('one'), (state('one'), state('two')))
    mark = len(events())
    key('meta_l', 'alt', '2'); nap(1)
    check("Super+Alt+2 with one program does nothing", 'taskbar:2:none' in events()[mark:], events()[mark:][-5:])
    mark = len(events())
    rc = sh(ENV + " zohara-shell --taskbar 1; echo rc=$?")
    nap(1)
    check("zohara-shell --taskbar 1 is told to the running shell", 'rc=0' in rc and 'taskbar:1:show' in events()[mark:], (rc, events()[mark:][-5:]))
    check("zohara-shell --taskbar 12 is refused", 'rc=1' in sh(ENV + " zohara-shell --taskbar 12; echo rc=$?"), 'rc')
finally:
    # nothing was started here; the session ends with the test
    pass
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3")
check("no panic", errs.strip() == '', errs)
