# session: start3.sh
# The pointer has its own size, set in the preset's [ui.cursor]; it applies at once and a wrong value changes nothing.
preset = '~/.config/zohara/desktop.toml'
sh(f'mkdir -p ~/.config/zohara; rm -f {preset}')
def pointer_height(name):
    # what the pointer covers on empty ground: the difference between a picture with it there and one with it far away
    vm.move(1100, 650); nap(1); shot(f'{name}-on'); vm.move(1270, 100); nap(1); shot(f'{name}-off')
    r = subprocess.run(['magick', f'{SHOTS}/{name}-on.png', f'{SHOTS}/{name}-off.png', '-compose', 'difference', '-composite', '-crop', '170x150+1060+620', '+repage', '-threshold', '4%', '-format', '%@', 'info:'], capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)', r.stdout)
    return int(m.group(2)) if m else 0
journal = lambda: sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep sizes | tail -2')
def write(text):
    sh(f"printf '{text}' > {preset}"); nap(2.5)
try:
    key('meta_l', 'm'); key('meta_l', 'm')
    usual = pointer_height('260'); check("the pointer is drawn", 8 <= usual <= 48, usual)
    write('[ui.cursor]\\nsize = 96\\n')
    big = pointer_height('261'); check("its own size applies at once", big >= usual * 2, (usual, big, journal()))
    write('[ui.cursor]\\nsize = 4000\\n')
    kept = pointer_height('262'); check("a size out of range is reported and the old one stays", kept == big and 'ui.cursor.size' in journal(), (big, kept, journal()))
    sh(f'rm -f {preset}'); nap(2.5)
    back = pointer_height('263'); check("without the entry it is the usual size again", back == usual, (usual, back))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3"); check("no panic", errs.strip() == '', errs)
finally:
    sh(f'rm -f {preset}')
