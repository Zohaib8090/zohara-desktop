# session: start3.sh
# Super+Shift+S, the chooser: a toolbar at the top of the screen (Area, Window, Screen, Now, 3 s, 10 s, Pointer, Cancel).
# An area is dragged, then moved and changed with its handles, the arrow keys (Shift grows the side the arrow points at,
# Ctrl steps by one point) and a finger; Enter or a double click takes it, Escape goes back a step. A window is lit under the
# pointer and taken alone; the delay counts on the screen and is not in the picture; Cancel leaves no shade and no picture.
# Drags use `move` below: the pointer is put on the exact point (vm.move is up to two thirds of a point past it, which
# rounds to the next one). Button positions come from the layout in region.rs on a 1280x800 screen with the toolbar 96 wide, 6 apart, 12 down.
# While a delay counts the programs have the keys and pointer again: a letter typed then arrives in window TWO.
# NOT TESTED: the pointer option's picture, a second screen, a scale above 1, a hide_from_capture window (its refusal is
# said in the card), touch on the handles, the lock during the count.
import math, subprocess
def move(x, y):
    # the compositor takes the tablet's 0..32767 as a share of 32768 across the 1280 by 800 screen
    vm.qmp('input-send-event', {'events': [{'type': 'abs', 'data': {'axis': a, 'value': math.ceil(v * 32768 / s)}} for a, v, s in (('x', x, 1280), ('y', y, 800))]}); nap(0.2)
def saved():
    return sh('ls ~/Pictures/Screenshots/ 2>/dev/null').strip()
def size_of(path):
    return subprocess.run(['magick', 'identify', '-format', '%wx%h', path], capture_output=True, text=True).stdout
def bright(name, x, y, w, h):
    # the lightest channel value in a part of a picture, 0 to 1
    r = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-crop', f'{w}x{h}+{x}+{y}', '+repage', '-colorspace', 'gray', '-format', '%[fx:maxima]', 'info:'], capture_output=True, text=True)
    return float(r.stdout or 0)
def newest(name):
    return fetch('cat "$(ls -t ~/Pictures/Screenshots/*.png | head -1)"', name)
def button_at(i):
    # toolbar: 8 boxes of 96 with gaps of 6, starting at x 235, the box centres at y 27
    return (235 + i * 102 + 48, 27)
AREA, WINDOW, SCREEN, NOW, THREE, TEN, POINTER, CANCEL = range(8)
try:
    sh('rm -rf ~/Pictures/Screenshots')
    vm.move(1000, 700); nap(1); shot('1260-rest')
    key('meta_l', 'shift', 's'); nap(1); shot('1261-toolbar')
    # the chosen button (Area) is blue, another is the dark box; the shade alone would be neither
    check("the toolbar's boxes are drawn, over the shade", pixel('1261-toolbar', 240, 16) == '2C60C4' and pixel('1261-toolbar', 954, 16) == '1C1E26',
          (pixel('1261-toolbar', 240, 16), pixel('1261-toolbar', 954, 16)))
    check("and their words are on them", bright('1261-toolbar', 949, 12, 96, 30) > 0.8, bright('1261-toolbar', 949, 12, 96, 30))
    check("and the screen is darkened", pixel('1261-toolbar', 1100, 700) != pixel('1260-rest', 1100, 700), pixel('1261-toolbar', 1100, 700))
    click(*button_at(CANCEL)); nap(1); shot('1262-cancel')
    check("Cancel leaves no shade and takes nothing", pixel('1262-cancel', 1100, 700) == pixel('1260-rest', 1100, 700) and saved() == '', saved())

    # an area: dragged, moved by a handle, changed by keys, then taken with Enter
    key('meta_l', 'shift', 's'); nap(0.7)
    move(60, 140); button(True); nap(0.3); move(260, 240); move(460, 440); button(False); nap(0.5)
    shot('1263-drawn')
    check("a drawn area stays until Enter (a release takes nothing)", saved() == '', saved())
    move(460, 440); button(True); nap(0.3); move(480, 460); button(False); nap(0.5)
    key('ret'); nap(3)
    mine = fetch('cat "$(ls -t ~/Pictures/Screenshots/*.png | head -1)"', '1264-part.png')
    check("a handle changes the area: 420x320 is saved", size_of(mine) == '420x320', size_of(mine))

    key('meta_l', 'shift', 's'); nap(0.7)
    move(100, 200); button(True); nap(0.3); move(300, 300); button(False); nap(0.5)
    key('shift', 'right'); nap(0.3); key('ctrl', 'shift', 'down'); nap(0.3)
    key('ret'); nap(3)
    mine = fetch('cat "$(ls -t ~/Pictures/Screenshots/*.png | head -1)"', '1265-keys.png')
    check("Shift+Right grows by ten, Ctrl+Shift+Down by one: 210x101 is saved", size_of(mine) == '210x101', size_of(mine))

    key('meta_l', 'shift', 's'); nap(0.7)
    move(100, 200); button(True); nap(0.3); move(300, 300); button(False); nap(0.5)
    taken = saved()
    key('esc'); nap(0.5); shot('1266-back')
    check("Escape takes the area away and keeps the chooser", pixel('1266-back', 1100, 700) != pixel('1260-rest', 1100, 700), pixel('1266-back', 1100, 700))
    key('esc'); nap(1); shot('1267-closed')
    check("a second Escape closes it: no shade, no picture", pixel('1267-closed', 1100, 700) == pixel('1260-rest', 1100, 700) and saved() == taken, saved())

    # a double click takes the area
    sh('rm -rf ~/Pictures/Screenshots')
    key('meta_l', 'shift', 's'); nap(0.7)
    move(500, 300); button(True); nap(0.2); move(600, 400); button(False); nap(0.3)
    move(550, 350); button(True); nap(0.1); button(False); nap(0.1); button(True); nap(0.1); button(False); nap(3)
    check("a double click takes the area", saved() != '' and size_of(fetch('cat "$(ls -t ~/Pictures/Screenshots/*.png | head -1)"', '1268-double.png')) == '100x100', saved())

    # a window under the pointer, taken alone. TWO is in front, from 112,92; 400,440 is in it alone. 100,300 is in ONE
    # alone to the eye, and in TWO's resize margin, which is not drawn: ONE must be lit there
    sh('rm -rf ~/Pictures/Screenshots')
    vm.move(1000, 700); nap(0.5); shot('1269-before')
    key('meta_l', 'shift', 's'); nap(0.7); click(*button_at(WINDOW)); nap(0.5)
    move(100, 300); nap(0.5); shot('1269-window-lit')
    # beside the pointer, not under it
    lit = [(pixel('1269-window-lit', x, y), pixel('1269-before', x, y)) for x, y in ((90, 350), (400, 440), (1100, 700))]
    check("the window seen under the pointer is lit, the other window and the desktop are not",
          lit[0][0] == lit[0][1] and lit[1][0] != lit[1][1] and lit[2][0] != lit[2][1], lit)
    click(100, 300); nap(3)
    alone = size_of(newest('1269-window.png')) if saved() else ''
    check("a window is taken alone, not the screen", alone not in ('', '1280x800') and 400 <= int(alone.split('x')[0]) <= 700, (alone, sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | tail -5')))
    # TWO's title bar is the darker one of the window in use: the picture has ONE's
    bar = subprocess.run(['magick', f'{SHOTS}/1269-window.png', '-format', '%[hex:p{300,12}]', 'info:'], capture_output=True, text=True).stdout[:6].upper() if alone else ''
    check("and it is the window that was lit", bar != '' and int(bar[:2], 16) >= 0xF0, bar)

    # a finger chooses the window it touches, wherever the mouse pointer is
    sh('rm -rf ~/Pictures/Screenshots')
    key('meta_l', 'shift', 's'); nap(0.7); click(*button_at(WINDOW)); nap(0.5)
    move(1100, 700); finger('tap 400 300'); nap(3)
    touched = size_of(newest('1269-touch.png')) if saved() else ''
    check("a finger takes the window under it", touched not in ('', '1280x800'), touched)

    # a delay: the count is on the screen, the programs can be used, and the count is not in the picture
    sh('rm -rf ~/Pictures/Screenshots')
    vm.move(1000, 700); nap(0.5); shot('1270-before')
    key('meta_l', 'shift', 's'); nap(0.7); click(*button_at(TEN)); nap(0.3)
    move(440, 250); button(True); nap(0.3); move(840, 550); button(False); nap(0.5)
    key('ret'); nap(0.5); vm.move(1000, 700); shot('1270-count')
    check("the count is on the screen while it runs", pixel('1270-count', 640, 400) != pixel('1270-before', 640, 400), pixel('1270-count', 640, 400))
    check("and the screen is not darkened then", pixel('1270-count', 1100, 700) == pixel('1270-before', 1100, 700), pixel('1270-count', 1100, 700))
    click(392, 250); typ('q'); nap(0.3)
    check("and a program gets the keys during the count", 'q' in last('two', 'text'), last('two', 'text'))
    check("and nothing is taken before the count is over", saved() == '', saved())
    nap(10)
    mine = newest('1271-delay.png') if saved() else ''
    check("the picture after the count is the area", mine != '' and size_of(mine) == '400x300', mine and size_of(mine))
    # the middle of the area was where the count stood: the picture has no dark box there
    middle = subprocess.run(['magick', mine, '-format', '%[hex:p{200,150}]', 'info:'], capture_output=True, text=True).stdout[:6].upper() if mine else ''
    check("and the count is not in it", middle == pixel('1270-before', 640, 400), (middle, pixel('1270-before', 640, 400)))

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic\\|could not take\\|will not run' | tail -5")
    check("no errors", errs.strip() == '', errs)
finally:
    button(False)
    key('esc'); key('esc'); vm.move(640, 300)
    sh('rm -rf ~/Pictures/Screenshots')
