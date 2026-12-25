# session: start3.sh
# env: ZOHARA_ALLOW_SCREEN_CONFIG=1
# The displays panel (Super+P) in the look of the window switcher. It lists This screen only, Mirror, Extend and Second screen only.
# One screen (the default VM): the panel shows; Enter, Escape and a second Super+P close it and nothing changes, since
# only This screen only can be chosen. Two screens (`ZVM_GPUS=2 vm.sh start`): Second screen only turns the first screen
# dark and asks "Keep these screens?" on the lit one; Escape brings both back at once; with no answer both come back after
# 15 s; Left and Enter keep the new layout; Extend lights both again with no question. Mirror shows one picture on both.
# The panel is centred on the screen the pointer is on, 400 wide: rows of 32 under an edge of 6: four for the layouts, three for the question. Pointer positions are in the desktop's coordinates (not yet checked on a second screen).
import re
PANEL = (832, 366)     # the first screen, inside the panel's top right corner: the test windows end at 672
PANEL_B = (704, 350)   # the second screen (1024 by 768), inside the panel's top right corner
POINTS = [(x, y) for x in (20, 116, 300, 500, 900) for y in (20, 150, 400, 600, 750)]
GROUND = '1A1C24'      # the desktop behind the panel
randr = lambda *a: sh(ENV + " timeout 20 python3 randr.py " + ' '.join(f"'{x}'" for x in a) + " 2>&1").strip()
def screens():
    # connector -> (lit, x position), as randr reports them
    return {n: (int(e), int(p.split(',')[0])) for n, e, m, p, s in re.findall(r'head (\S+) enabled=(\d) mode=(\S+) pos=(\S+) scale=(\S+)', randr('list'))}
lit = lambda s, n: s.get(n, (0, 0))[0] == 1
journal = lambda: sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager')
def open_panel(name, at=PANEL):
    shot(name); return pixel(name, *at) != GROUND
def open_panel_b(name):
    shot_card(name, 'gpu2'); return pixel(name, *PANEL_B) != GROUND
if not SECOND_CARD:
    # one screen: only This screen only can be chosen
    try:
        vm.move(300, 300); nap(0.6)
        check("the desktop is bare where the panel will be", not open_panel('83-before'), pixel('83-before', *PANEL))
        key('meta_l', 'p'); nap(0.8)
        check("Super+P shows the displays panel", open_panel('83-open'), pixel('83-open', *PANEL))
        key('ret'); nap(0.8)
        check("Enter on This screen only closes the panel", not open_panel('83-enter'), pixel('83-enter', *PANEL))
        check("with one screen the screen is still lit", [v[0] for v in screens().values()] == [1], screens())
        key('meta_l', 'p'); nap(0.8); key('down'); key('down'); key('ret'); nap(0.8)
        check("Down twice does not leave This screen only: Enter still closes it", not open_panel('83-down'), pixel('83-down', *PANEL))
        check("and the one screen is still lit", [v[0] for v in screens().values()] == [1], screens())
        key('meta_l', 'p'); nap(0.8)
        check("Super+P opens it again", open_panel('83-again'), pixel('83-again', *PANEL))
        key('meta_l', 'p'); nap(0.8)
        check("a second Super+P closes it", not open_panel('83-closed'), pixel('83-closed', *PANEL))
        key('meta_l', 'p'); nap(0.8); key('esc'); nap(0.8)
        check("Escape closes it", not open_panel('83-esc'), pixel('83-esc', *PANEL))
        errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
        check("no panic", errs.strip() == '', errs)
    finally:
        key('esc')
else:
    # two screens: A is the one on the left, B the one on the right
    try:
        s = screens()
        ordered = sorted(s, key=lambda n: s[n][1])
        check("two screens are lit", len(ordered) == 2 and all(lit(s, n) for n in ordered), s)
        A, B = ordered
        vm.move(300, 300); nap(0.6)
        check("the desktop is bare where the panel will be", not open_panel('83-a-before') and not open_panel_b('83-b-before'), (pixel('83-a-before', *PANEL), pixel('83-b-before', *PANEL_B)))
        key('meta_l', 'p'); nap(0.8)
        check("Super+P opens the panel on the first screen", open_panel('83-a-open'), pixel('83-a-open', *PANEL))
        key('down'); key('down'); key('down'); key('ret'); nap(1.0)
        s = screens()
        check("Second screen only turns the first screen dark", not lit(s, A) and lit(s, B), (s, randr('list')))
        check("and asks Keep these screens? on the screen that is lit", open_panel_b('83-keep'), pixel('83-keep', *PANEL_B))
        key('esc'); nap(1.0)
        s = screens()
        check("Escape goes back at once: both screens lit", lit(s, A) and lit(s, B), s)
        check("and the question is gone from the second screen", not open_panel_b('83-back'), pixel('83-back', *PANEL_B))

        # no answer: both come back after 15 s
        key('meta_l', 'p'); nap(0.8); key('down'); key('down'); key('down'); key('ret'); nap(1.0)
        check("the second-screen layout is in place again", not lit(screens(), A), screens())
        nap(17)
        s = screens()
        check("with no answer both screens come back after 15 s", lit(s, A) and lit(s, B), s)

        # Keep: Left picks Keep, Return keeps the layout
        key('meta_l', 'p'); nap(0.8); key('down'); key('down'); key('down'); key('ret'); nap(1.0)
        key('left'); key('ret'); nap(17)
        s = screens()
        check("Keep leaves the second screen only, also after 15 s", not lit(s, A) and lit(s, B), s)

        # Extend lights both again, and asks nothing (nothing turns off)
        key('meta_l', 'p'); nap(0.8); key('down'); key('down'); key('ret'); nap(1.5)
        asked = open_panel_b('83-extend'); nap(17)
        s = screens()
        check("Extend lights both, with no question (nothing goes back after 15 s)", lit(s, A) and lit(s, B) and not asked, (s, pixel('83-extend', *PANEL_B)))

        # Mirror: the largest size both have, the same picture on both, and it asks, since the first screen changed size
        same = lambda n: (shot(n + '-1'), shot_card(n + '-2', 'gpu2'), [p for p in POINTS if pixel(n + '-1', *p) != pixel(n + '-2', *p)])[2]
        before = screens()
        vm.move(300, 300); nap(0.6)
        key('meta_l', 'p'); nap(0.8); key('down'); key('ret'); nap(2)
        s = screens()
        check("Mirror lights both at one size and place", lit(s, A) and lit(s, B) and s[A][1:3] == s[B][1:3], s)
        check("both show the same picture", not same('83-mirror'), same('83-mirror'))
        nap(16); s = screens()
        check("with no answer the screens are as before", s == before, (s, before))
        key('meta_l', 'p'); nap(0.8); key('down'); key('ret'); nap(2); key('left'); key('ret'); nap(16)
        s = screens(); check("Keep keeps the mirror", s[A][1:3] == s[B][1:3], s)
        key('meta_l', 'p'); nap(0.8); key('down'); key('down'); key('ret'); nap(2); key('left'); key('ret'); nap(16)
        s = screens(); check("Extend ends the mirror, each screen with its own size again", s == before, (s, before))

        # a window on the screen that goes dark comes back with it, also when the other screen moves over its place
        vm.move(300, 300); nap(0.6)
        key('meta_l', 'up'); nap(0.8); w = state('two')
        check("a window is maximised on the first screen", w.get('max') and w.get('w') == 1280, w)
        key('meta_l', 'p'); nap(0.8); key('down'); key('down'); key('down'); key('ret'); nap(1.5); w = state('two')
        check("with the first screen dark it is on the second", w.get('max') and w.get('w') == 1024, w)
        key('esc'); nap(1.5); w = state('two')
        check("Go back puts it on the first screen again", w.get('max') and w.get('w') == 1280, w)
        key('meta_l', 'down'); nap(0.8)
        errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
        check("no panic", errs.strip() == '', errs)
    finally:
        key('esc')
