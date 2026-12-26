# session: start-compositor-shell.sh
# shell: compositor
# The picture editor, opened from the screenshot card's Edit button: a pen stroke dragged on the picture, Ctrl+Z takes it
# back and Ctrl+Y brings it again, then a box and a blur are dragged with their tools (chosen by Tab and Space, the
# toolbar's order: Pen, Highlight, Arrow, Box, Text, Blur, Crop), Ctrl+S asks before it replaces the file, and the saved
# file has the box's line in red, the text under the blur changed and the rest as it was. The editor's picture is found by
# a subimage search of the screenshot at a quarter of its size, so the drags land on the picture wherever the window was
# put (to about 4 pixels).
# The card's Edit button is found by clicking from the left, Copy first, until the shell
# logs shot:edit. Look at 1270-card.png and 1271-editor.png when a check misses. A miss fails a check, it cannot pass one.
# The pointer is put beside the editor before a picture that is compared: it is part of the screenshot.
# NOT TESTED: Save as new file, Copy, Close with changes (the question), the lock hiding the editor, Highlight, Arrow,
# Text, Crop, the sizes and colours.
import re, subprocess
from drive import SHOTS
DIR = '$HOME/Pictures/Screenshots'
pictures = lambda: [l for l in sh(f'ls -tr {DIR}/*.png 2>/dev/null').split('\n') if l]
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
# the test screen is 1280 by 800: the editor draws the picture within 1000 by 600, so at three quarters
SCALE = 0.75

def magick(*args):
    r = subprocess.run(['magick', *args], capture_output=True, text=True)
    return r.stdout + r.stderr

def locate(window_png, picture_png):
    """Where the scaled picture sits in the window's screenshot, searched at a quarter of both, or None."""
    small_window, small_picture = f'{SHOTS}/127-w.png', f'{SHOTS}/127-p.png'
    magick(window_png, '-resize', '25%', small_window)
    magick(picture_png, '-resize', '25%', small_picture)
    m = re.search(r'@ (\d+),(\d+)', magick('compare', '-metric', 'RMSE', '-subimage-search', small_window, small_picture, 'null:'))
    return (int(m.group(1)) * 4, int(m.group(2)) * 4) if m else None

def differ(a, b, area):
    """How many pixels differ in `area` (WxH+X+Y) of two pictures."""
    one, two = f'{SHOTS}/127-a.png', f'{SHOTS}/127-b.png'
    magick(a, '-crop', area, '+repage', one)
    magick(b, '-crop', area, '+repage', two)
    out = magick('compare', '-metric', 'AE', '-fuzz', '4%', one, two, 'null:').split()
    return float(out[0]) if out else 1e9

def reds(path, x, y):
    """Whether there is the box's red within a few pixels of x, y (cairo rounds it to 230,25,25 or so)."""
    text = magick(path, '-crop', f'21x1+{x - 10}+{y}', '+repage', '-depth', '8', 'txt:-')
    found = [tuple(map(int, m)) for m in re.findall(r'\((\d+),(\d+),(\d+)', text)]
    return any(all(abs(a - b) <= 3 for a, b in zip(p, (230, 26, 26))) for p in found)

def aside():
    vm.move(1250, 300); nap(0.3)

def card_box():
    text = magick(f'{SHOTS}/1270-rest.png', f'{SHOTS}/1270-card.png', '-compose', 'difference', '-composite', '-crop', '640x452+0+300', '+repage',
                  '-threshold', '6%', '-format', '%@', 'info:')
    m = re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+)', text)
    return (int(m.group(3)), int(m.group(4)) + 300, int(m.group(1)), int(m.group(2))) if m else (8, 572, 312, 220)

def tab(times):
    for _ in range(times):
        key('tab'); nap(0.3)

try:
    sh(f'rm -rf {DIR}; wl-copy --clear 2>/dev/null; true'); nap(2)
    vm.move(900, 300); nap(1); shot('1270-rest')
    mark = len(events())
    key('print'); seen = lambda word: any(e.startswith(word) for e in events()[mark:])
    nap(3)
    check("Print saves one picture and the card comes", len(pictures()) == 1 and seen('shot:card'), (pictures(), events()[mark:][-5:]))
    shot('1270-card')
    original = pictures()[-1]
    before = fetch(f'cat "{original}"', '1270-original.png')
    x, y, w, h = card_box()
    mark = len(events())
    for across in (80, 95, 110):
        click(x + across, y + h - 26)
        if seen('shot:edit'):
            break
    check("Edit opens the editor", seen('shot:edit'), events()[mark:][-4:])
    nap(3)
    check("the card goes when the editor opens, so it does not cover its buttons", seen('shot:closed'), events()[mark:][-4:])
    aside(); shot('1271-editor')
    editor = f'{SHOTS}/1271-editor.png'
    scaled = f'{SHOTS}/127-scaled.png'
    magick(before, '-resize', '960x600!', scaled)
    at = locate(editor, scaled)
    check("the picture is found in the window", at is not None, at)
    ox, oy = at or (0, 0)
    inside = f'940x580+{ox + 10}+{oy + 10}'

    # a pen stroke (the default tool), then Ctrl+Z takes it back and Ctrl+Y brings it again
    drag(ox + 560, oy + 60, ox + 760, oy + 60); nap(1); aside(); shot('1272-pen')
    check("a stroke is drawn on the picture", differ(editor, f'{SHOTS}/1272-pen.png', inside) > 200, differ(editor, f'{SHOTS}/1272-pen.png', inside))
    key('ctrl', 'z'); nap(1); aside(); shot('1273-undo')
    check("Ctrl+Z takes it back", differ(editor, f'{SHOTS}/1273-undo.png', inside) < 50, differ(editor, f'{SHOTS}/1273-undo.png', inside))
    key('ctrl', 'y'); nap(1); aside(); shot('1273-redo')
    check("Ctrl+Y brings it back", differ(f'{SHOTS}/1273-undo.png', f'{SHOTS}/1273-redo.png', inside) > 200, differ(f'{SHOTS}/1273-undo.png', f'{SHOTS}/1273-redo.png', inside))
    key('ctrl', 'z'); nap(1)
    # the box: Tab from Pen to Box is three steps, then Space picks it
    tab(3); key('spc'); nap(1)
    drag(ox + 120, oy + 260, ox + 420, oy + 360); nap(1)
    # the blur: two more steps, Blur. Over the words and the field of window TWO
    tab(2); key('spc'); nap(1)
    drag(ox + 188, oy + 112, ox + 405, oy + 202); nap(1); shot('1274-marks')
    # Save over the file: the question, then Replace (Tab to it, Space)
    key('ctrl', 's'); nap(2); shot('1275-question')
    check("Save asks before it replaces the file", differ(f'{SHOTS}/1274-marks.png', f'{SHOTS}/1275-question.png', '1280x800+0+0') > 500, '')
    check("and has not written it yet", differ(before, fetch(f'cat "{original}"', '1275-unsaved.png'), '1280x800+0+0') == 0, '')
    tab(1); key('spc'); nap(3)
    check("no second file is made", pictures() == [original], pictures())
    saved = fetch(f'cat "{original}"', '1276-saved.png')
    # a window pixel d is d / SCALE in the file
    to_file = lambda d: round(d / SCALE)
    check("the box's line is red in the file", reds(saved, to_file(120), to_file(310)) and not reds(before, to_file(120), to_file(310)), '')
    # well inside the blur
    blurred = f'{to_file(190)}x{to_file(65)}+{to_file(202)}+{to_file(125)}'
    check("what is under the blur is changed in the file", differ(before, saved, blurred) > 200, differ(before, saved, blurred))
    check("and a part without a mark is as it was", differ(before, saved, '200x200+960+100') == 0, differ(before, saved, '200x200+960+100'))
finally:
    vm.move(640, 300)
    sh('rm -rf $HOME/Pictures/Screenshots; rm -f ~/.config/zohara/compositor.toml')
