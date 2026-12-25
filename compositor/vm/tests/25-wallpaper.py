# session: start3.sh
# env: ZOHARA_WALLPAPER=file:///tmp/wmtest/wall/four%20colours.png
# The picture behind everything: from Plasma's choice or the settings file; a bad file keeps the one in use.
cfg = '~/.config/zohara/compositor.toml'
sh(f'rm -f {cfg}')
def near(name, x, y, rgb, slack=6):
    p = pixel(name, x, y)
    return len(p) == 6 and all(abs(int(p[i:i + 2], 16) - c) <= slack for i, c in zip((0, 2, 4), rgb))
def middle(name):       # the four colours meet in the middle of the screen
    spots = (((620, 380), (192, 32, 32)), ((660, 380), (32, 160, 64)), ((620, 420), (32, 64, 192)), ((660, 420), (208, 192, 32)))
    return all(near(name, x, y, c) for (x, y), c in spots) or [pixel(name, x, y) for (x, y), _ in spots]
def settings(path):
    sh(f'mkdir -p ~/.config/zohara && printf "[appearance]\\nwallpaper = \\"{path}\\"\\n" > {cfg}'); nap(3.5)
journal = lambda: sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep wallpaper | tail -3')
try:
    nap(2); shot('210-four')
    # a square picture on a wide screen: top and bottom are cut away, the four colours meet in the middle
    check("the picture chosen in Plasma covers the screen", near('210-four', 40, 40, (192, 32, 32)) and near('210-four', 1240, 40, (32, 160, 64)) and near('210-four', 40, 760, (32, 64, 192)) and near('210-four', 1240, 760, (208, 192, 32)), [pixel('210-four', *p) for p in ((40, 40), (1240, 40), (40, 760), (1240, 760))])
    check("windows are drawn over it", near('210-four', 400, 400, (246, 245, 244)), pixel('210-four', 400, 400))
    settings('/tmp/wmtest/wall/violet.jpg'); shot('211-violet')
    check("a JPEG chosen in the settings file applies at once", near('211-violet', 1000, 600, (128, 64, 144)), (pixel('211-violet', 1000, 600), journal()))
    settings('/tmp/wmtest/wall/broken.png'); shot('212-broken')
    check("a file that is no picture is reported and the old one stays", near('212-broken', 1000, 600, (128, 64, 144)) and 'not used' in journal(), (pixel('212-broken', 1000, 600), journal()))
    settings('/tmp/wmtest/wall/plasma'); shot('213-folder')
    check("a Plasma wallpaper folder uses its largest picture", near('213-folder', 1000, 600, (0, 160, 160)), (pixel('213-folder', 1000, 600), journal()))
    settings('/dev/zero'); shot('214-dev'); check("a device is refused without hanging", near('214-dev', 1000, 600, (0, 160, 160)) and sh('timeout 5 systemctl is-active zt').strip() == 'active', journal())
    sh(f'printf "[display]\\nscale = 1.25\\n" > {cfg}'); nap(3.5); key('meta_l', 'm'); key('meta_l', 'm'); shot('215-scaled')
    check("and shows the whole picture, centred, at 125 per cent", middle('215-scaled') is True, middle('215-scaled'))
    check("it covers the whole screen at 125 per cent too", near('215-scaled', 1270, 790, (208, 192, 32)) and near('215-scaled', 5, 5, (192, 32, 32)), (pixel('215-scaled', 1270, 790), pixel('215-scaled', 5, 5)))
    sh(f'printf "[display]\\nscale = 2\\n" > {cfg}'); nap(3.5); shot('215b-double'); check("and at twice the size", middle('215b-double') is True, middle('215b-double'))
    sh(f'rm -f {cfg}'); nap(3.5); shot('215c-plain'); check("and at the usual size", middle('215c-plain') is True, middle('215c-plain'))
    # only the interface grows: the picture behind is the same to the pixel at every size, also at those where the
    # screen is not a whole number of points wide (150 and 175 per cent). The pointer is kept below the part compared.
    pictures = {}
    for i, size in enumerate(('1', '1.25', '1.5', '1.75', '2', '3')):
        sh(f'printf "[display]\\nscale = {size}\\n" > {cfg}'); nap(3.5)
        vm.move(1270 + i % 2, 790); nap(0.8); shot(f'217-{size}'); pictures[size] = f'{SHOTS}/217-{size}.png'
    def differing(a, b):
        crop = lambda f: ['(', f, '-crop', '1280x700+0+0', '+repage', ')']
        r = subprocess.run(['magick', 'compare', '-metric', 'AE', *crop(a), *crop(b), 'null:'], capture_output=True, text=True)
        return r.stderr.split()[0] if r.stderr else r.returncode
    changed = {size: differing(pictures['1'], f) for size, f in pictures.items() if size != '1'}
    check("the wallpaper is the same to the pixel at every interface size", all(str(v) == '0' for v in changed.values()), changed)
    sh(f'rm -f {cfg}'); nap(3.5)
    key('alt', 'tab'); key('meta_l', 'f'); shot('216-full'); check("a full-screen window hides it", near('216-full', 10, 10, (246, 245, 244), 30), pixel('216-full', 10, 10))
    key('meta_l', 'f'); click(1200, 700); typ('a'); check("a click on it is a click on empty ground", not state('two').get('active'), state('two'))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3"); check("no panic", errs.strip() == '', errs)
finally:
    sh(f'rm -f {cfg}')
