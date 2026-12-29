# session: start3.sh
# env: ZOHARA_ALLOW_CAPTURE=1
# A framed window has round corners, at the title bar and at the bottom, where the desktop shows through; maximised it
# is square. `corner_radius = 0` in the settings file makes them square.
import re
conf = '/home/tester/.config/zohara/compositor.toml'
def settings(radius):
    sh(f'mkdir -p /home/tester/.config/zohara; printf "[appearance]\\nshadow = false\\ncorner_radius = {radius}\\n" > {conf}'); nap(2.5)
def outer(name):
    # the box around every pixel of the border's colour
    r = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-fill', 'black', '+opaque', '#464A68', '-fill', 'white', '-opaque', '#464A68', '-bordercolor', 'black', '-border', '1', '-format', '%@', 'info:'], capture_output=True, text=True)
    w, h, x, y = (int(v) for v in re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+)', r.stdout).groups())
    return x - 1, y - 1, w, h
def look(name):
    vm.move(1275, 795); nap(0.9)
    # the GPU's screen cannot be photographed from outside: the compositor is asked instead
    if GPU:
        fetch(ENV + ' grim -t png -', name + '.png')
    else:
        shot(name)

sh('rm -f ~/.config/zohara/desktop.toml'); settings(12)
try:
    key('meta_l', 'm'); key('meta_l', 'm')
    sh(ENV + " setsid foot --title=ROUND -- sh -c 'cat' > foot.log 2>&1 < /dev/null &"); nap(5)
    look('450-round')
    x, y, w, h = outer('450-round')
    desk = pixel('450-round', 1200, 600)
    corners = [(x + 2, y + 2), (x + w - 3, y + 2), (x + 2, y + h - 3), (x + w - 3, y + h - 3)]
    seen = [pixel('450-round', *c) for c in corners]
    check("all four corners show the desktop behind", w > 200 and all(s == desk for s in seen), (outer('450-round'), desk, seen))
    check("between them the window is all there", pixel('450-round', x + w // 2, y + h - 3) != desk and pixel('450-round', x + w // 2, y + 1) != desk, pixel('450-round', x + w // 2, y + h - 3))
    settings(0); look('451-square')
    seen = [pixel('451-square', *c) for c in corners]
    check("corner_radius = 0 makes them square", all(s != desk for s in seen), (desk, seen))
    settings(12); key('meta_l', 'up'); nap(2); look('452-max')
    check("a maximised window is square", pixel('452-max', 0, 0) != desk and pixel('452-max', 1279, 799) != desk and pixel('452-max', 1, 798) != desk, (pixel('452-max', 0, 0), pixel('452-max', 1, 798), desk))
finally:
    sh(f'rm -f {conf}')
