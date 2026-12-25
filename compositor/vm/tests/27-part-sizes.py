# session: start-shell-live.sh
# Every bar and the start menu has sizes of its own, which apply while they run. Measured from the screen and from
# the size a maximised window gets.
import os, re
from drive import HERE
base = open(os.path.join(HERE, 'guest', 'shell.toml')).read()
def preset(text, wait=3.5):
    sh('cat > /tmp/wmtest/shell.toml', text.encode()); sh('pkill -USR1 -f "[z]ohara-surface-runner"'); nap(wait)
def room():
    # the size a maximised window gets: what the bars leave
    click(640, 400); key('meta_l', 'up'); nap(1); s = state('two'); key('meta_l', 'down'); return s.get('w'), s.get('h')
def box(a, b, crop='1280x800+0+0'):
    r = subprocess.run(['magick', f'{SHOTS}/{a}.png', f'{SHOTS}/{b}.png', '-compose', 'difference', '-composite', '-crop', crop, '+repage', '-threshold', '6%', '-format', '%@', 'info:'], capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)', r.stdout); return (int(m.group(1)), int(m.group(2))) if m else (0, 0)
def ink(name, crop):
    # the height of what is brighter than the bar: the writing on it
    r = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-crop', crop, '+repage', '-colorspace', 'gray', '-threshold', '55%', '-format', '%@', 'info:'], capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)', r.stdout); return int(m.group(2)) if m else 0
ctl = lambda c: (sh(f'echo "{c}" > /tmp/wmtest/ctl'), nap(1.5))
log_tail = lambda: sh('tail -5 /tmp/wmtest/shell.log')
# the next test in the same run gets the preset as it was
try:
    nap(2)
    r0 = room(); check("the bar takes its own thickness", r0 == (1280, 752), (r0, log_tail()))
    shot('270-usual'); usual = ink('270-usual', '300x48+980+752')
    preset(base.replace('size = 48', 'size = 80').replace('visibility = "always"', 'visibility = "always"\n[bar.sizes.part.clock]\ntext = 30'))
    shot('271-big'); big = ink('271-big', '300x80+980+720')
    r1 = room(); check("a thicker bar applies at once", r1 == (1280, 720), (r1, log_tail()))
    # a digit is 11 or 12 pixels high, depending on which one it is
    check("the clock has a text size of its own", usual > 5 and big >= usual * 1.8, (usual, big))
    preset(base.replace('floating = false', 'floating = true').replace('margin = 0', 'margin = 12'))
    r2 = room(); shot('272-floating'); check("a floating bar leaves exactly its margin and itself", r2 == (1280, 740), r2)
    left = '\n[[bar]]\nid = "side-bar"\nscreen = "primary"\nedge = "left"\nsize = 64\nlength = "fill"\nalign = "center"\nfloating = false\nmargin = 0\nvisibility = "always"\n[bar.sizes]\nicon = 30\nspacing = 20\npadding = 6\n[[bar.part]]\ntype = "dock"\napps = ["zohara-test-app1", "zohara-test-app2", "zohara-test-app3"]\n[[bar.part]]\ntype = "spacer"\n[[bar.part]]\ntype = "clock"\n'
    preset(base.replace('\n[launcher]', left + '\n[launcher]'))
    r3 = room(); shot('273-side'); check("a side bar keeps its own width beside the bottom one", r3 == (1216, 752), (r3, log_tail()))
    preset(base.replace('\n[launcher]', left.replace('edge = "left"', 'edge = "right"').replace('size = 64', 'size = 96').replace('icon = 30', 'icon = 64') + '\n[launcher]'))
    r4 = room(); shot('274-right'); check("and so does a bar at the right with larger icons", r4 == (1184, 752), (r4, log_tail()))
    preset(base.replace('size = 48', 'size = 900'))
    r5 = room(); check("a size out of range changes nothing and is reported", r5 == (1184, 752) and 'out of range' in log_tail(), (r5, log_tail()))
    # the menu
    preset(base); key('meta_l', 'm'); vm.move(1270, 20); nap(1); shot('275-closed'); ctl('open'); shot('276-menu'); small = box('275-closed', '276-menu', '1280x752+0+0')
    ctl('close')
    preset(base.replace('width = 520', 'width = 900') + '\n[ui.menu]\nheight = 680\nicon = 56\ntext = 18\ncolumns = 3\nradius = 30\n')
    vm.move(1270, 20); nap(1); shot('277-closed'); ctl('open'); shot('278-menu-big'); large = box('277-closed', '278-menu-big', '1280x752+0+0')
    check("the start menu is the size set for it", abs(small[0] - 520) < 40 and abs(small[1] - 520) < 40 and large[0] >= 880 and large[1] >= 660, (small, large, log_tail()))
    typ('Brow'); nap(1); shot('279-search'); key('esc'); nap(1)
    events = lambda: sh('cat /tmp/wmtest/events.log').split()
    check("Escape closes the menu while searching", events()[-1] == 'menu:closed' or 'menu:closed' in events()[-3:], events()[-5:])
    key('alt', 'tab'); typ('z'); check("and typing goes back to the window", last('two', 'text').endswith('z'), last('two', 'text'))
    check("the shell is still running", sh('pgrep -cf "[z]ohara-surface-runner"').strip() == '1', log_tail())
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3; grep -i panic /tmp/wmtest/shell.log"); check("no panic", errs.strip() == '', errs)
finally:
    sh('cat > /tmp/wmtest/shell.toml', base.encode())
