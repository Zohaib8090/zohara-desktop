# session: start3.sh
# New windows start at the size the preset sets, and snapped windows keep its gap. Both apply while running.
import os, re
preset = '~/.config/zohara/desktop.toml'
def write(text):
    sh(f"mkdir -p ~/.config/zohara; printf '{text}' > {preset}"); nap(2.5)
def title(name):
    # the box of the title bar of the framed terminal: (x, y, width, height), or None
    vm.move(1275, 795); nap(0.9); shot(name)
    r = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-fill', 'black', '+opaque', '#26283A', '-fill', 'white', '-opaque', '#26283A', '-bordercolor', 'black', '-border', '1', '-format', '%@', 'info:'], capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+)', r.stdout)
    if not m or int(m.group(1)) == 0 or int(m.group(1)) >= 1282: return None
    w, h, x, y = (int(v) for v in m.groups()); return (x - 1, y - 1, w, h)
def open_foot():
    sh(ENV + " setsid foot --title=FRAMED -- sh -c 'sleep 600' > foot.log 2>&1 < /dev/null &"); nap(4)
close_foot = lambda: (sh('pkill -x foot'), nap(1.5))
size = lambda: (state('two').get('w'), state('two').get('h'))
sh(f'rm -f {preset}')
try:
    write('[ui.window]\\nwidth = 900\\nheight = 500\\n')
    open_foot(); b = title('340-sized'); check("a new window starts as wide as set", b is not None and b[2] == 900, (b, sh('tail -3 /tmp/wmtest/foot.log')))
    close_foot()
    write('[ui.window]\\nwidth = 3000\\nheight = 2000\\n')
    open_foot(); b = title('341-huge'); check("a size larger than the screen is kept to the screen", b is not None and b[2] <= 1280 and b[2] > 1200, b)
    close_foot()
    write('[ui.window]\\ngap = 16\\n')
    click(392, 250)
    key('meta_l', 'left'); shot('342-left'); check("a snapped window leaves the gap", size() == (616, 768), size())
    check("the ground shows in the gap", pixel('342-left', 8, 400) == '1A1C24' and pixel('342-left', 640, 4) == '1A1C24', (pixel('342-left', 8, 400), pixel('342-left', 640, 4)))
    key('meta_l', 'right'); check("and on the right half", size() == (616, 768), size())
    write('[ui.window]\\ngap = 40\\n'); check("a new gap moves a snapped window at once", size() == (580, 720), size())
    key('meta_l', 'up'); check("a quarter leaves the gap", size() == (580, 340), size())
    key('meta_l', 'up'); check("a maximised window has no gap", size() == (1280, 800), size())
    key('meta_l', 'down')
    write('[ui.window]\\ngap = 900\\n'); key('meta_l', 'left'); check("a gap out of range changes nothing", size() == (580, 720), size())
    check("and it is reported", 'ui.window.gap' in sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | tail -20'))
finally:
    close_foot()
    sh(f'rm -f {preset}')
