# session: start3.sh
# How the picture lies on the screen (`wallpaper_fit`) and the colour beside it (`wallpaper_colour`).
# NOT RUN YET (written without a virtual machine at hand). See 146-*.png first when a check fails.
cfg = '~/.config/zohara/compositor.toml'
RED, GREEN, BLUE, YELLOW, SIDE = (192, 32, 32), (32, 160, 64), (32, 64, 192), (208, 192, 32), (51, 102, 153)
def near(name, x, y, rgb, slack=6):
    p = pixel(name, x, y)
    return len(p) == 6 and all(abs(int(p[i:i + 2], 16) - c) <= slack for i, c in zip((0, 2, 4), rgb))
def settings(fit):
    sh(f'mkdir -p ~/.config/zohara && cat > {cfg}', f'[appearance]\nwallpaper = "/tmp/wmtest/wall/four colours.png"\nwallpaper_fit = "{fit}"\nwallpaper_colour = "#336699"\n'.encode()); nap(3.5)
    vm.move(1275, 795); shot(f'146-{fit}'); return f'146-{fit}'
def corners(name):
    return [pixel(name, *p) for p in ((5, 5), (1270, 5), (5, 780), (1270, 780))]
size = subprocess.run(['magick', 'identify', '-format', '%w %h', os.path.join(HERE, 'guest/wall/four colours.png')], capture_output=True, text=True).stdout
wide, high = (int(n) for n in size.split())
sh('pkill -f "[w]in.py"'); nap(1.5)
try:
    n = settings('fill'); check("fill covers the screen", near(n, 5, 5, RED) and near(n, 1270, 5, GREEN) and near(n, 5, 780, BLUE), corners(n))
    n = settings('stretch'); check("stretch covers it too, with the middle in the middle", near(n, 5, 5, RED) and near(n, 630, 390, RED) and near(n, 650, 410, YELLOW), corners(n))
    # the picture is square: 800 by 800 in the middle of 1280 by 800
    n = settings('fit'); check("fit shows all of it, with the colour at the sides", near(n, 5, 400, SIDE) and near(n, 1270, 400, SIDE) and near(n, 250, 5, RED) and near(n, 1030, 780, YELLOW), corners(n))
    n = settings('center'); x0, y0 = (1280 - wide) // 2, (800 - high) // 2
    check("center keeps its own size", near(n, 630, 390, RED) and near(n, 650, 410, YELLOW) and (x0 < 10 or near(n, x0 - 6, 400, SIDE)), (size, corners(n)))
    n = settings('tile'); check("tile leaves no colour to see", not any(near(n, x, y, SIDE) for x in range(20, 1260, 90) for y in range(20, 780, 95)), corners(n))
    sh(f"printf '[appearance]\\nwallpaper_fit = \"sideways\"\\n' > {cfg}"); nap(3.5); shot('146-wrong')
    check("a word that is not a placement is refused and nothing changes", corners('146-wrong') == corners(n) and 'settings not used' in sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager'), corners('146-wrong'))
finally:
    sh(f'rm -f {cfg}')
