# session: start-zshell.sh
# Snap assist: after a window is snapped to a half, the other half is offered to the other windows of the screen. The
# panel stands in the middle of the free half. Return or a tap snaps the chosen window there; Escape gives up; any other
# key closes the panel and goes on to the program.
# The session starts ONE and TWO (TWO in use), 560 by 360, near the top left of a 1280 by 800 screen.
# Points down the middle of a half, beside where the floating windows reach, where a panel of one row stands.
RIGHT = [(x, y) for x in (780, 1140) for y in range(340, 440, 6)]
LEFT = [(x, y) for x in (130, 500) for y in range(340, 440, 6)]
def differs(a, b, points):
    return [p for p in points if pixel(a, *p) != pixel(b, *p)]
size = lambda n: (state(n).get('w'), state(n).get('h'))
in_use = lambda n: state(n).get('active') is True
half = lambda n: state(n).get('w', 0) in range(600, 641)
try:
    nap(3); vm.move(1270, 100)
    # dragged to the edge: the panel opens from inside the drag, which once froze the whole session
    drag(392, 115, 0, 300); vm.move(1270, 100); nap(1.5)
    shot('70-offer-drag')
    check("dragged to the left edge it takes the half", half('two'), size('two'))
    key('esc'); nap(1); shot('70-gone')
    check("the free half offered something, and Escape takes it away", differs('70-offer-drag', '70-gone', RIGHT), len(differs('70-offer-drag', '70-gone', RIGHT)))
    check("Escape moves nothing", not half('one'), size('one'))

    # by key, to the other side, then Return: the chosen window takes the free half and the keyboard
    key('meta_l', 'right'); nap(1.5); shot('70-offer-left')
    key('ret'); nap(1.5); shot('70-both')
    check("Return snaps the chosen window into the free half", half('one') and size('one')[1] == size('two')[1], (size('one'), size('two')))
    check("and it is the one typed into", in_use('one') and not in_use('two'), (state('one'), state('two')))
    check("the panel is gone", differs('70-offer-left', '70-both', LEFT), len(differs('70-offer-left', '70-both', LEFT)))

    # both halves taken (ONE left, TWO right): snapping ONE left again offers nothing, and a key is typed at once
    key('meta_l', 'left'); nap(1.5)
    typ('a')
    check("the key is typed into the window", last('one', 'text').endswith('a'), last('one', 'text'))

    # ONE goes over TWO on the right: the left half is free. A key that is not the panel's own closes it and is typed
    key('meta_l', 'right'); nap(1.5)
    typ('b')
    check("a key other than the panel's reaches the program", last('one', 'text').endswith('b'), last('one', 'text'))
    shot('70-typed')
    key('ret'); nap(1.5); shot('70-after')
    check("and the panel was closed by it: Return moves nothing now", differs('70-typed', '70-after', LEFT) == [] and in_use('one'), (differs('70-typed', '70-after', LEFT), state('one')))

    # a tap on the one row, in the middle of the left half above the 48-point bar
    key('meta_l', 'right'); nap(1.5)
    finger('tap 320 376'); nap(1.5)
    check("a tap on the row chooses the other window", in_use('two') and not in_use('one') and half('two'), (state('two'), state('one')))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    button(False)
