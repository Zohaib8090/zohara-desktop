# session: start-zshell.sh
# The keyboard layout button on the bar: it shows the two letters of the layout in use ("EN", "UR") when the keyboard has
# two or more layouts. A click takes the next one, as Super+Space does. The compositor writes the layout file
# (`zohara-layout-$WAYLAND_DISPLAY`: the count, the mark, the full name, a line each) and the shell's button is found by
# the clicks, so the file is what is read here. Not checked: the button's pixels, its hiding with one layout on screen,
# and the tooltip's words (those are seen only on a real screen). The click range is a guess until a picture is seen:
# a click on the clock opens its calendar, which is harmless here.
from drive import HERE, ENV, SHOTS, vm
import os
FILE = '$XDG_RUNTIME_DIR/zohara-layout-$WAYLAND_DISPLAY'
cfg = '~/.config/zohara/compositor.toml'
BAR_Y = 776
# left of the clock, a few pixels at a time
SCAN = range(1180, 1130, -8)
layout_text = lambda: sh(ENV + f' cat {FILE} 2>/dev/null')
def layout():
    lines = layout_text().splitlines()
    return tuple(lines[:3]) if len(lines) >= 3 else None
def ask(words):
    code = ("import os,socket,sys; s=socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM); "
            "s.sendto(sys.argv[1].encode(), os.environ['XDG_RUNTIME_DIR']+'/zohara-control-'+os.environ['WAYLAND_DISPLAY'])")
    sh(ENV + f' python3 -c "{code}" "{words}"'); nap(1)
def settings(text):
    sh(f'mkdir -p ~/.config/zohara && cat > {cfg}', text.encode()); nap(4)
journal = lambda: sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager')
sh(f'rm -f {cfg}'); nap(2)
try:
    session('sh /tmp/wmtest/start-zshell.sh')
    base = open(os.path.join(HERE, 'guest', 'session.toml')).read()
    with_part = base.replace('[[bar.part]]\ntype = "clock"', '[[bar.part]]\ntype = "keyboard-layout"\n\n[[bar.part]]\ntype = "clock"')
    sh('cat > /tmp/wmtest/conf/desktop.toml', with_part.encode()); nap(7)

    settings('[keyboard]\nlayout = "us"\n')
    check("one layout: the file says one layout", layout() is not None and layout()[0] == '1', layout_text())

    settings('[keyboard]\nlayout = "us,pk"\n')
    check("two layouts: the file names EN and English (US)", layout() == ('2', 'EN', 'English (US)'), layout_text())
    ask('layout next')
    check("the layout request takes the next one: UR, Urdu (Pakistan)", layout() == ('2', 'UR', 'Urdu (Pakistan)'), layout_text())
    key('meta_l', 'spc'); nap(1)
    check("Super+Space takes the next one back: EN", layout() == ('2', 'EN', 'English (US)'), layout_text())

    found = None
    for x in SCAN:
        click(x, BAR_Y)
        if layout() is not None and layout()[1] == 'UR':
            found = x
            break
    check("a click on the layout button takes the next layout", found is not None, layout_text())
    if found is not None:
        click(found, BAR_Y)
        check("a second click gives the first layout back: EN", layout() == ('2', 'EN', 'English (US)'), layout_text())
    shot('92-layout-bar')

    settings('[keyboard]\nlayout = "us"\n')
    check("back to one layout, the file says one again", layout() is not None and layout()[0] == '1', layout_text())
    errs = sh("grep -i -E 'panic|CRITICAL' /tmp/wmtest/shell.log")
    check("no panic in the shell", errs.strip() == '', errs)
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic in the compositor", errs.strip() == '', errs)
finally:
    sh(f'rm -f {cfg}'); nap(2)
    sh('rm -f /tmp/wmtest/conf/desktop.toml')
