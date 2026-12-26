# session: start-zshell.sh
# env: ZOHARA_ANIMATION_MS=2000
# D121. Full screen grows and shrinks like maximise; `[appearance] animation_speed` (0.25 to 4) makes all movement faster
# or slower; with `animations = false` other programs are told too (GNOME's `enable-animations`, put back afterwards only
# if the shell set it). The duration is 2 s at speed 1, so 8 s at 0.25 and 0.5 s at 4. Pictures are taken straight after
# the key (`key()` would sleep first). The point sampled is at the left edge of the screen, which the window does not reach
# until it is full screen. NOT TESTED: smoothness, X11 and slow programs, Qt programs, the desktop slide at other speeds.
# Tests 57 and 58 (maximise and snap animations) must still pass.
import subprocess
from drive import SHOTS
CFG = '~/.config/zohara/compositor.toml'
NOTE = '~/.local/state/zohara/motion.shell'
SCHEMA = 'org.gnome.desktop.interface enable-animations'
def conf(text):
    sh(f'mkdir -p ~/.config/zohara && cat > {CFG}', text.encode()); nap(3)
gset = lambda value: sh(f'gsettings set {SCHEMA} {value}')
gget = lambda: sh(f'gsettings get {SCHEMA}').strip()
EDGE = (4, 400)
def edge(name):
    shot(name); return pixel(name, *EDGE)
def press():
    vm.press('meta_l', 'f')
def differ(a, b):
    # the number of pixels of two pictures that differ by more than a little
    r = subprocess.run(['magick', f'{SHOTS}/{a}.png', f'{SHOTS}/{b}.png', '-compose', 'difference', '-composite', '-colorspace', 'gray', '-threshold', '8%', '-format', '%[fx:mean*w*h]', 'info:'], capture_output=True, text=True)
    return float(r.stdout or 0)
try:
    sh(f'rm -f {NOTE}'); gset('true')
    conf('[appearance]\nanimation_speed = 0.25\n')
    vm.move(900, 600)
    before = edge('1470-window')
    press(); nap(0.8)
    early = edge('1471-growing')
    check("at a quarter of the speed full screen is still growing after a second", early == before, (before, early))
    nap(9)
    full = edge('1472-full')
    check("and fills the screen in the end", full != before and state('two').get('full'), (before, full, state('two')))
    press(); nap(0.8); shot('1473-shrinking'); nap(9); shot('1474-back')
    # neither full screen any more nor back yet: an instant change would give one of the two
    on_the_way = (differ('1473-shrinking', '1472-full'), differ('1473-shrinking', '1474-back'))
    check("leaving full screen is caught on the way", min(on_the_way) > 5000, on_the_way)
    check("and ends where it was", edge('1474-back') == before, (before, edge('1474-back')))

    conf('[appearance]\nanimation_speed = 4\n')
    press(); nap(1.0)
    check("at four times the speed it is full after a second", edge('1475-fast') == full, (full, edge('1475-fast')))
    press(); nap(2)

    conf('[appearance]\nanimations = false\n')
    press()
    check("with animations off the change is at once", edge('1476-still') == full, (full, edge('1476-still')))
    press(); nap(2)
    check("the GNOME key is switched off", gget() == 'false', gget())
    seen = sh(ENV + ' python3 gtk-motion.py').strip()
    check("a GTK program started now sees no animations", seen.endswith('False'), seen)
    conf('[appearance]\nanimations = true\n')
    check("and switched on again it is put back", gget() == 'true', gget())
    gset('false')
    conf('[appearance]\nanimations = false\n')
    conf('[appearance]\nanimations = true\n')
    check("a key that was off by hand stays off", gget() == 'false', gget())
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3; grep -i panic /tmp/wmtest/shell.log")
    check("no panic", errs.strip() == '', errs)
finally:
    gset('true'); sh(f'rm -f {CFG} {NOTE}')
