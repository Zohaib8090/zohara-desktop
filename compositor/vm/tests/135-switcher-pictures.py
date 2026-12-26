# session: start.sh
# The window switcher's thumbnails (`[windows] switcher = "thumbnails"`, the default). Alt+Tab held shows a grid of cells,
# one per window, each with its title and a live picture; the chosen cell has a frame. ONE, TWO and THREE are the windows
# (THREE is started here and is in use). With three windows the panel is 794 by 213 points, centred on the 1280 by 800
# screen: cells at x 259, 517, 775, y 309, the pictures under the title bands (centres at y 412).
# The peek (the chosen window shown after half a second, the others dimmed) is NOT checked here: the helpers take their
# pictures after a half second has passed. The frame's colour is not compared, only that the frame's pixel changes.
# Thirteen windows: four columns and three rows show twelve, so the thirteenth makes the rows scroll; the scroll is checked
# by where Return goes, not by the picture.
# NOT TESTED: the colours of the three windows inside their cells (win.py windows are all the same light grey), a real
# touch screen, a second screen, `switcher_peek = false`, a minimised window's card.
import subprocess
CELLS = [(382, 412), (640, 412), (898, 412)]   # centres of the three cells' pictures
FRAME = (518, 400)   # the left edge of the middle cell: its frame is there once the choice has moved to it
UNFRAMED = (776, 400)   # the same place of the third cell, which is not chosen
def kdown(code, down):
    vm.qmp('input-send-event', {'events': [{'type': 'key', 'data': {'down': down, 'key': {'type': 'qcode', 'data': code}}}]}); nap(0.4)
def differs(a, b, most=0):
    # ImageMagick prints the count of differing pixels on stderr: 0 when the pictures are the same
    r = subprocess.run(['magick', 'compare', '-metric', 'AE', f'{SHOTS}/{a}.png', f'{SHOTS}/{b}.png', 'null:'], capture_output=True, text=True)
    return float(r.stderr.split()[0]) > most
in_use = lambda n: state(n).get('active') is True
def conf(text):
    sh('mkdir -p ~/.config/zohara && cat > ~/.config/zohara/compositor.toml', text.encode()); nap(3)
try:
    conf('[windows]\nswitcher = "thumbnails"\n')
    sh(ENV + " setsid python3 -u win.py THREE > three.log 2>&1 < /dev/null &"); nap(3)
    # the order of use is THREE, TWO, ONE
    shot('135-base')
    kdown('alt', True); key('tab'); shot('135-held')
    check("holding Alt+Tab shows the thumbnails", differs('135-base', '135-held'), 'no change on the screen')
    check("the chosen cell (the second) has its frame", pixel('135-held', *FRAME) != pixel('135-held', *UNFRAMED), (pixel('135-held', *FRAME), pixel('135-held', *UNFRAMED)))
    check("the window in use does not change while the panel is open", in_use('three'), state('three'))

    # Escape gives up: the screen is as it was and nothing changed (40 pixels: the text cursor in the window blinks)
    key('esc'); kdown('alt', False); nap(0.8); shot('135-after')
    check("Escape gives up and the screen is as it was", not differs('135-base', '135-after', most=40), 'the picture differs')
    check("and the window in use is still THREE", in_use('three'), (state('three'), state('two')))

    # a click on a cell chooses it: after Alt+Tab the chosen cell is the second; the third cell is ONE
    kdown('alt', True); key('tab'); nap(0.5); click(*CELLS[2]); kdown('alt', False); nap(0.8)
    check("a click on the third cell chooses ONE", in_use('one'), (state('one'), state('three')))

    # a tap with a finger chooses a cell that is not the chosen one (a tap on the chosen one would prove nothing, letting
    # go of Alt goes there anyway): MRU is ONE, THREE, TWO, the chosen cell is THREE, the first is ONE
    kdown('alt', True); key('tab'); nap(0.5); finger(f'tap {CELLS[0][0]} {CELLS[0][1]}'); kdown('alt', False); nap(0.8)
    check("a tap with a finger chooses the first cell", in_use('one'), (state('one'), state('three')))

    # thirteen windows, most recently used first: W13 .. W4, ONE, THREE, TWO. The choice goes on past the third row, which
    # scrolls the rows, and Return goes to the last one, TWO
    for n in range(4, 14):
        sh(ENV + f" setsid python3 -u win.py W{n} > w{n}.log 2>&1 < /dev/null &"); nap(2)
    kdown('alt', True); key('tab')
    for _ in range(11):
        key('tab')
    shot('135-thirteen')
    key('ret'); kdown('alt', False); nap(0.8)
    check("the choice goes on past the third row and Return goes to the last window (TWO)", in_use('two'), (state('two'), [state(f'w{n}').get('active') for n in range(4, 14)]))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    kdown('alt', False)
    sh('pkill -f "win[.]py THREE"; pkill -f "win[.]py W[0-9]+"; rm -f ~/.config/zohara/compositor.toml')
