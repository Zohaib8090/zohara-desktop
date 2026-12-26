# session: start.sh
# The window switcher: Alt+Tab and Super+Tab with the key held show a panel of this desktop's windows, most recent first.
# A quick tap switches without the panel. ONE and TWO start (TWO in use); THREE is started here and is then in use.
# The panel is centred on the 1280 by 800 screen: three rows of 32 under an edge of 6.
PANEL = (446, 366)   # inside the panel's top left corner
# The rows are the list: `switcher = "list"` (the thumbnails are the default, see 135-switcher-pictures.py).
def kdown(code, down):
    vm.qmp('input-send-event', {'events': [{'type': 'key', 'data': {'down': down, 'key': {'type': 'qcode', 'data': code}}}]}); nap(0.4)
def shade(name):
    shot(name); return pixel(name, *PANEL)
def row_at(i):
    return (640, 346 + 6 + 32 * i + 16)
in_use = lambda n: state(n).get('active') is True
sh('mkdir -p ~/.config/zohara && cat > ~/.config/zohara/compositor.toml', b'[windows]\nswitcher = "list"\n'); nap(3)
sh(ENV + " setsid python3 -u win.py THREE > three.log 2>&1 < /dev/null &"); nap(3)
try:
    # the order of use is THREE, TWO, ONE; a quick tap goes to the one used before
    key('alt', 'tab'); check("a quick Alt+Tab goes to TWO, the window used before", in_use('two') and not in_use('three'), (state('two'), state('three')))
    key('alt', 'tab'); check("and a second quick Alt+Tab goes back to THREE", in_use('three'), state('three'))

    # held: the panel comes up; the order is now THREE, TWO, ONE
    base = shade('64-before')
    kdown('alt', True); key('tab'); nap(0.6); shot('64-held')
    check("holding Alt+Tab shows the panel", shade('64-panel') != base, (base, pixel('64-panel', *PANEL)))
    check("the window in use does not change while the panel is open", in_use('three'), state('three'))
    key('tab'); kdown('alt', False); nap(0.8)
    check("Tab twice, then letting Alt go, goes to ONE", in_use('one'), (state('one'), state('three')))

    # order is now ONE, THREE, TWO: Alt+Shift+Tab starts one step back, which is TWO
    kdown('alt', True); kdown('shift', True); key('tab'); kdown('shift', False); kdown('alt', False); nap(0.8)
    check("Alt+Shift+Tab goes back to the window used last", in_use('two'), (state('two'), state('one')))

    # order is TWO, ONE, THREE: Escape gives up and nothing changes
    kdown('alt', True); key('tab'); key('esc'); kdown('alt', False); nap(0.8)
    check("Escape gives up and changes nothing", in_use('two'), (state('two'), state('one'), state('three')))

    # order is TWO, ONE, THREE: a click on the third row chooses THREE
    kdown('alt', True); key('tab'); nap(0.5); click(*row_at(2)); kdown('alt', False); nap(0.8)
    check("a click on a row chooses that window", in_use('three'), (state('three'), state('two')))

    # order is THREE, TWO, ONE: a click outside the panel gives up, and that click reaches no window
    kdown('alt', True); key('tab'); nap(0.5); click(1100, 700); kdown('alt', False); nap(0.8)
    check("a click outside the panel gives up and reaches no window", in_use('three'), (state('three'), state('two')))

    # Super+Tab works the same way: THREE, TWO, ONE, so Super+Tab goes to TWO
    kdown('meta_l', True); key('tab'); nap(0.5); kdown('meta_l', False); nap(0.8)
    check("Super+Tab held switches to the window used before", in_use('two'), (state('two'), state('three')))

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    kdown('alt', False); kdown('shift', False); kdown('meta_l', False)
    sh('pkill -f "win[.]py THREE"; rm -f ~/.config/zohara/compositor.toml')
