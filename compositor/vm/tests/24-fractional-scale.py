# session: start3.sh
# env: ZOHARA_DEFAULT_SCALE=1.25
# 125 per cent, as on the laptop: sizes, positions, input and sharp programs.
cfg = '~/.config/zohara/compositor.toml'
sh(f'rm -f {cfg}')
def at(x, y):          # a point of the desktop in the pixels of the 1280x800 screen
    return round(x * 1.25), round(y * 1.25)
ground = lambda n, x, y: pixel(n, x, y) == '1A1C24'
try:
    shot('201-quarter')
    check("the size chosen elsewhere is used when the settings say nothing", not ground('201-quarter', *at(660, 440)) and ground('201-quarter', *at(700, 440)), (pixel('201-quarter', *at(660, 440)), pixel('201-quarter', *at(700, 440))))
    check("programs are told to draw at 1.25", 'drawn at size 1.25' in '\n'.join(log('two')), [l for l in log('two') if 'size' in l])
    click(*at(392, 220)); typ('a'); check("a click lands where it points", last('two', 'text').endswith('a'), last('two', 'text'))
    key('meta_l', 'up'); s = state('two'); check("maximised fills the smaller desktop", s.get('max') and (s['w'], s['h']) == (1024, 640), s)
    key('meta_l', 'down'); key('meta_l', 'left'); s = state('two'); check("half a screen", (s['w'], s['h']) == (512, 640), s)
    key('meta_l', 'down'); key('meta_l', 'down')   # the bottom quarter, then not snapped
    click(*at(158, 115)); shot('202-menu'); check("menus open at this size", last('two', 'menu visible').endswith('True'), last('two', 'menu visible'))
    click(*at(900, 500))
    finger('tap %d %d' % at(392, 220)); typ('b'); check("touch lands where it points", last('two', 'text').endswith('b'), last('two', 'text'))
    drag(*at(470, 115), *at(600, 300)); shot('203-moved'); check("windows can be dragged", not ground('203-moved', *at(600, 320)) , pixel('203-moved', *at(600, 320)))
    vm.press('print'); nap(3); mine = fetch('cat ~/Pictures/Screenshots/*.png | head -c 3000000', '204-print.png')
    size = subprocess.run(['magick', 'identify', '-format', '%wx%h', mine], capture_output=True, text=True).stdout
    check("a screenshot has the screen's own pixels", size == '1280x800', size)
    sh(f'mkdir -p ~/.config/zohara && printf "[display]\\nscale = 1\\n" > {cfg}'); nap(3); key('meta_l', 'up'); s = state('two')
    check("the settings file wins over it", (s['w'], s['h']) == (1280, 800), s)
    sh(f'printf "[display]\\nscale = 1.5\\n" > {cfg}'); nap(3); s = state('two'); check("and changes apply at once", abs(s['w'] - 854) <= 1 and abs(s['h'] - 533) <= 1, s)
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic\\|settings not used' | tail -3"); check("no errors", errs.strip() == '', errs)
finally:
    sh(f'rm -f {cfg}; rm -rf ~/Pictures/Screenshots')
