# session: start3.sh
# The shadow of a framed window: darker near the frame, darker below it than above, gone further away, none when the
# window is maximised, none with `shadow = false` in the settings or in a rule, and in the colour the settings give.
# WRITTEN WITHOUT A VM AND NOT RUN YET.
import re
cfg = '~/.config/zohara/compositor.toml'
ACTIVE, BORDER = '#26283A', '#464A68'
def settings(text):
    sh(f"mkdir -p ~/.config/zohara; printf '{text}' > {cfg}"); nap(2.5)
def outer(name):
    # the box round every pixel of the border's colour
    vm.move(1275, 795); nap(0.9); shot(name)
    r = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-fill', 'black', '+opaque', BORDER, '-fill', 'white', '-opaque', BORDER, '-bordercolor', 'black', '-border', '1', '-format', '%@', 'info:'], capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+)', r.stdout)
    w, h, x, y = (int(v) for v in m.groups()) if m else (0, 0, 1, 1)
    return x - 1, y - 1, w, h
def foot():
    sh(ENV + " setsid foot --title=SHADE -- sh -c 'cat' > foot.log 2>&1 < /dev/null &"); nap(4)
def light(name, x, y):
    c = pixel(name, x, y); return sum(int(c[i:i + 2], 16) for i in (0, 2, 4))
sh(f'rm -f {cfg}')
try:
    sh('pkill -f "[w]in.py"'); nap(1.5); foot()
    x, y, w, h = outer('1320-shadow'); mid = x + w // 2
    ground = light('1320-shadow', 1200, 600)
    below, above, side = light('1320-shadow', mid, y + h + 2), light('1320-shadow', mid, y - 3), light('1320-shadow', x - 3, y + h // 2)
    check("a framed window", w > 200, (x, y, w, h))
    check("it throws a shadow on every side", max(below, above, side) < ground, (below, above, side, ground))
    check("darker below than above", below < above, (below, above))
    check("lighter further away, and then gone", below < light('1320-shadow', mid, y + h + 20) <= ground and light('1320-shadow', mid, y + h + 40) == ground, (below, light('1320-shadow', mid, y + h + 20), ground))
    settings('[appearance]\\nshadow = false\\n'); outer('1321-off')
    check("shadow = false takes it away at once", light('1321-off', mid, y + h + 2) == ground, light('1321-off', mid, y + h + 2))
    settings('[appearance]\\nshadow_colour = "#ff0000"\\nshadow_strength = 1\\nshadow_size = 40\\n'); outer('1322-red')
    c = pixel('1322-red', mid, y + h + 2)
    check("its colour, strength and size can be set", int(c[:2], 16) > 200 and int(c[2:4], 16) < 40 and light('1322-red', mid, y + h + 30) != ground, (c, light('1322-red', mid, y + h + 30)))
    key('meta_l', 'up'); nap(2); vm.move(1275, 795); nap(0.9); shot('1323-max')
    check("a maximised window has none", pixel('1323-max', 640, 16)[:2] != 'FF' and not any(pixel('1323-max', *p)[:2] == 'FF' for p in ((1, 400), (1278, 400), (640, 798))), [pixel('1323-max', *p) for p in ((1, 400), (1278, 400), (640, 798))])
    sh('pkill -x foot'); nap(1.5)
    settings('[window_rules]\\nfoot = { shadow = false }\\n'); foot(); x, y, w, h = outer('1324-rule')
    check("a rule leaves it out for one program", w > 200 and light('1324-rule', x + w // 2, y + h + 2) == ground, (x, y, w, h, light('1324-rule', x + w // 2, y + h + 2)))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic\\|no shadow' | tail -3"); check("no panic, and the shader was built", errs.strip() == '', errs)
finally:
    sh(f'rm -f {cfg}; pkill -x foot')
