# session: start-compositor-shell.sh
# shell: compositor
# The toolbar of a recording (Super+Shift+R): the switch from a picture to a video, a drawn area (odd sides made even),
# Record, a whole screen with the pointer off and click rings on, 60 a second, and one window of an odd size that keeps
# its recorded size while it grows and ends cleanly when it is closed. Every file is read with ffprobe and by decoding.
# NOT TESTED: drawing the area with a finger (the chooser's finger paths are those of screenshots, test 108), two screens.
import subprocess
from recording import *

def window_box(name):
    """Where the test window is, from a screenshot: the box of its colour (it changes every second)."""
    shot(name)
    for c in (RED, GREEN, BLUE):
        r = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-fuzz', '4%', '-fill', 'black', '+opaque', 'rgb(%d,%d,%d)' % c, '-trim',
                            '-format', '%w %h %X %Y', 'info:'], capture_output=True, text=True).stdout.split()
        if len(r) == 4 and int(r[0]) > 200 and int(r[1]) > 150:
            return tuple(int(n) for n in r)
    return None

def one_more(before, seconds=30):
    wait_for(lambda: len(files()) > len(before) and recorders() == 0, seconds)
    new = [f for f in files() if f not in before]
    return new[-1] if new else ''

try:
    clear(); settings('[recording]\ncountdown = 1\n')
    colours_window('maximized')
    vm.move(900, 400); nap(1)

    # Super+Shift+S opens the chooser for a picture; its second row switches to a video
    key('meta_l', 'shift', 's'); nap(1); shot('1890-picture-chooser')
    tool('video'); shot('1891-video-chooser')
    # Record stands beside the switch in a recording's toolbar, and its Video is lit
    check("the switch makes it a recording's toolbar", colour('1891-video-chooser', 805, 52) != colour('1890-picture-chooser', 805, 52)
          and colour('1891-video-chooser', 650, 52) == CHOSEN, (colour('1890-picture-chooser', 805, 52), colour('1891-video-chooser', 650, 52)))
    key('esc'); nap(1)

    # an area with odd sides
    before = files()
    key('meta_l', 'shift', 'r'); nap(1); shot('1892-record-chooser')
    check("Super+Shift+R opens it for a video, the computer's sound on and the microphone off",
          colour('1892-record-chooser', TOOL['sound'][0] - 40, 27) == CHOSEN and colour('1892-record-chooser', TOOL['mic'][0] - 40, 27) != CHOSEN,
          (colour('1892-record-chooser', TOOL['sound'][0] - 40, 27), colour('1892-record-chooser', TOOL['mic'][0] - 40, 27)))
    drag(200, 150, 601, 451)
    shot('1893-area-drawn')
    tool('record')
    check("Record begins", recording(10), (status(), journal()))
    nap(3)
    shot('1894-area-recording')
    key('meta_l', 'shift', 'r')
    path = one_more(before)
    check("the same key stops it", idle() and path, (files(), status(), journal()))
    p = probe(path)
    size = (p["video"].get("width", 0), p["video"].get("height", 0))
    check("the file has the area's size, made even", size[0] % 2 == 0 and size[1] % 2 == 0 and abs(size[0] - 400) <= 2 and abs(size[1] - 300) <= 2, size)
    check("and decodes, with the window's colours", decodes(path) and None not in colours_over_time(path, 100, 100, [0.3, 1.3], '1895-area'), path)
    check("no shade or outline of the chooser is in it", which(colour('1895-area-0', 5, 5)) is not None and which(colour('1895-area-0', 395, 295)) is not None,
          (colour('1895-area-0', 5, 5), colour('1895-area-0', 395, 295)))
    nap(9)

    # the whole screen: the pointer off, the rings on, 60 a second
    before = files()
    key('meta_l', 'shift', 'r'); nap(1)
    tool('screen'); tool('pointer'); tool('clicks'); tool('fps'); shot('1896-choices')
    tool('record')
    check("Record begins for the whole screen", recording(10), (status(), journal()))
    vm.move(900, 300); nap(1.5)
    vm.click(900, 300); nap(1.5)
    key('meta_l', 'shift', 'r')
    path = one_more(before)
    check("it stops", idle() and path, (files(), status()))
    p = probe(path)
    check("60 pictures a second", p["video"].get("r_frame_rate") == "60/1", p["video"].get("r_frame_rate"))
    amber = (242, 122, 13)
    ring = pictures_with(path, (860, 260, 80, 80), amber, 70)
    check("the click drew a ring for a moment", 3 <= ring[1] <= ring[0] // 2, ring)
    pointer = pictures_with(path, (895, 295, 30, 30), (255, 255, 255), 50)
    check("and the pointer is not in the recording", pointer[2] <= 8, pointer)
    # the choices are kept for the next time, this session
    before = files()
    key('meta_l', 'shift', 'r'); nap(1); shot('1897-kept')
    kept = [colour('1897-kept', TOOL[n][0] - 40, 27) == CHOSEN for n in ('pointer', 'clicks')]
    check("the choices are kept: the pointer off and the rings on", kept == [False, True], kept)
    tool('pointer'); tool('clicks'); tool('fps'); key('esc'); nap(1)

    # one window of an odd size; it grows, then closes
    close_programs(); nap(1)
    colours_window(401, 301)
    vm.move(900, 600); nap(1)
    box = window_box('1898-window')
    check("the test window is found", box, box)
    w, h, x, y = box
    before = files()
    mark = len(events())
    key('meta_l', 'shift', 'r'); nap(1)
    tool('window')
    vm.move(x + w // 2, y + h // 2); nap(0.5); shot('1898b-picked')
    vm.click(x + w // 2, y + h // 2)
    check("a click on the window begins", recording(10), (status(), journal()))
    nap(2)
    key('meta_l', 'up'); nap(2)
    check("it goes on while the window grows", recording(1), (status(), journal()))
    shot('1899-grown')
    close_programs()
    path = one_more(before)
    check("closing the window ends it", idle() and path, (files(), status(), journal()))
    check("and the card comes", wait_card(mark), said("recorded", mark))
    p = probe(path)
    size = (p["video"].get("width"), p["video"].get("height"))
    check("the size is the window's as it began, made even", size[0] % 2 == 0 and size[1] % 2 == 0 and abs(size[0] - w) <= 2 and abs(size[1] - h) <= 40, (size, w, h))
    check("it decodes", decodes(path), path)
    # beside the middle: the pointer that chose the window is there
    found = colours_over_time(path, size[0] // 4, size[1] // 4, [0.3, 1.3, 3.0], '1899b-window')
    check("with the window's own colours, grown or not", None not in found and len(set(found)) >= 2, found)
    check("and its corners are the window's, not the desktop", which(colour('1899b-window-0', 4, size[1] - 12)) is not None, colour('1899b-window-0', 4, size[1] - 12))
finally:
    close_programs()
    settings('')
check("no panic", "panicked" not in journal(), journal())
