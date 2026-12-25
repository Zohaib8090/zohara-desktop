# session: start-zshell.sh
# Start menu "All apps": the A to Z button under the folders opens every program by its letter, the letters above the
# list jump to their heading, the keyboard reaches the button and the way back (Back, the first button of the view), and
# Back returns to the start menu. The shell logs all-apps:open and all-apps:closed. The keyboard way to the A to Z
# button (Tab to it) is not tested: the number of Tab presses is not known.
# AZ_BUTTON and BACK depend on the menu's layout: if a click misses, read them from the shots. The letter jumps and the look are not tested.
AZ_BUTTON = (479, 496)
BACK = (70, 300)
events = lambda: sh('cat /tmp/wmtest/events.log').split()
since = lambda mark: events()[mark:]

try:
    nap(4)
    mark = len(events())
    click(25, 776); nap(2)
    check("the start menu opens", 'menu:opened' in since(mark), since(mark)[-5:])
    shot('731-menu')

    click(*AZ_BUTTON); nap(2); shot('732-all-apps')
    check("the A to Z button opens the list of every program", 'all-apps:open' in since(mark), since(mark)[-5:])
    check("and the menu stays open", 'menu:closed' not in since(mark), since(mark)[-5:])

    click(*BACK); nap(2); shot('733-back')
    check("Back returns to the start menu", 'all-apps:closed' in since(mark) and 'menu:closed' not in since(mark), since(mark)[-5:])

    # opened by the button, the keyboard is on Back: Enter goes back
    mark = len(events())
    click(*AZ_BUTTON); nap(2)
    key('ret'); nap(2)
    check("with the list open, Enter on the focused Back goes back", 'all-apps:closed' in since(mark), since(mark)[-5:])
finally:
    key('esc'); nap(1)
    key('esc'); nap(1)

errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("no panic", errs.strip() == '', errs)
