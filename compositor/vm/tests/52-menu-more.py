# session: start3.sh
# The rest of the window menu: Move and Resize with the arrow keys, keeping a window above the others, and on all
# desktops.
import re
cfg = '~/.config/zohara/compositor.toml'
ACTIVE = '#26283A'
def bar(name):
    # the box of the framed terminal's title bar: (x, y, width, height), or None
    vm.move(1275, 795); nap(0.9); shot(name)
    r = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-fill', 'black', '+opaque', ACTIVE, '-fill', 'white', '-opaque', ACTIVE, '-bordercolor', 'black', '-border', '1', '-format', '%@', 'info:'], capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+)', r.stdout)
    if not m or int(m.group(1)) == 0 or int(m.group(1)) >= 1282: return None
    w, h, x, y = (int(v) for v in m.groups()); return (x - 1, y - 1, w, h)
feet = lambda: sh('pgrep -cx foot').strip()
def open_foot():
    sh(ENV + " rm -f /tmp/wmtest/typed; setsid foot --title=FRAMED -- sh -c 'cat >> /tmp/wmtest/typed' > foot.log 2>&1 < /dev/null &"); nap(4)
typed = lambda: sh('cat /tmp/wmtest/typed')
MOVE, RESIZE, ABOVE, ALL = 5, 6, 7, 9
def alt_space(downs):
    key('alt', 'spc')
    for _ in range(downs): key('down')
    key('ret'); nap(0.5)
sh('pkill -f "[w]in.py"'); nap(1.5); open_foot()
home = bar('520-framed'); check("a framed window", home is not None, home)

alt_space(MOVE); key('right'); key('right'); key('down'); nap(0.5)
moved = bar('521-moving'); check("Move: the arrows move it a step each", moved == (home[0] + 32, home[1] + 16, home[2], home[3]), (home, moved))
key('ctrl', 'left'); nap(0.5); fine = bar('522-fine'); check("and with Ctrl one pixel", fine is not None and fine[0] == moved[0] - 1, (moved, fine))
key('ret'); nap(0.3); typ('ab'); key('ret'); nap(0.5)
check("Enter keeps it there, and the keys type again", bar('523-kept') == fine and typed().strip() == 'ab', (bar('523-kept'), typed()))
alt_space(MOVE); key('down'); key('down'); key('esc'); nap(0.6)
check("Escape puts it back", bar('524-put-back') == fine, (fine, bar('524-put-back')))

alt_space(RESIZE); key('right'); key('right'); nap(1)
wide = bar('525-wider'); check("Resize: the right arrow makes it wider", wide is not None and wide[:2] == fine[:2] and wide[2] > fine[2], (fine, wide))
key('left'); key('left'); key('left'); key('left'); key('ret'); nap(1)
thin = bar('526-thinner'); check("and the left arrow narrower, kept by Enter", thin is not None and thin[2] < fine[2], (fine, thin))
alt_space(RESIZE); key('right'); key('right'); key('right'); key('esc'); nap(1)
check("Escape gives the old size back", bar('527-old-size') == thin, (thin, bar('527-old-size')))
typ('cd'); key('ret'); check("the arrows were not typed into the terminal", typed().split() == ['ab', 'cd'], typed())

# a second terminal, a step down and right of the first
alt_space(MOVE); [key('left') for _ in range(4)]; key('ret'); nap(0.5)
first = bar('528-first'); alt_space(ABOVE)
sh(ENV + " setsid foot --title=OTHER -- sh -c 'cat >> /tmp/wmtest/other' > other.log 2>&1 < /dev/null &"); nap(4)
other = lambda: sh('cat /tmp/wmtest/other 2>/dev/null')
second = bar('529-second'); check("a second window", second is not None and second != first, (first, second))
x = first[0] + 200; y = first[1] + 200
click(x, y); typ('ef'); key('ret'); nap(0.5)
check("the window kept above takes the click where they overlap", typed().split()[-1] == 'ef' and 'ef' not in other(), (typed(), other()))
side = (first[0] + first[2] + 50, y); title = (first[0] + 200, first[1] + 16)
click(*side); key('meta_l', 'f'); nap(1); shot('5295-full')
check("a full-screen window covers the one kept above", pixel('5295-full', *title) == pixel('5295-full', 1000, 700), (pixel('5295-full', *title), pixel('5295-full', 1000, 700)))
key('meta_l', 'f'); nap(1); click(x, y)
alt_space(ABOVE); click(first[0] + first[2] + 50, y); click(x, y); typ('gh'); key('ret'); nap(0.5)
check("no longer kept above, it stays behind the one clicked", 'gh' in other() and 'gh' not in typed(), (typed(), other()))

sh('pkill -f "[t]itle=OTHER"'); nap(1.5); click(x, y)
alt_space(ALL); key('meta_l', '2'); nap(0.8)
there = bar('5210-second-desktop'); check("On all desktops: it is on the second too", there == first, (first, there))
typ('ij'); key('ret'); nap(0.4); check("and takes the keys there", typed().split()[-1] == 'ij', typed())
key('meta_l', '1'); nap(0.8); check("and still on the first", bar('5211-first-again') == first, bar('5211-first-again'))
alt_space(ALL); key('meta_l', '2'); nap(0.8)
check("only this desktop again: it stays behind", bar('5212-gone') is None, bar('5212-gone'))
key('meta_l', '1'); nap(0.8)
sh('pkill -x foot'); nap(1)
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("no panics", errs.strip() == '', errs)
