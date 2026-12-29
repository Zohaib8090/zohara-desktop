# session: start-zshell.sh
# The list of the shortcuts (Super+/ and Super+F1): it opens, closes, and follows the settings file.
# Look at 164-*.png too: the columns and the words.
import subprocess
cfg = '/home/tester/.config/zohara/compositor.toml'
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
listed = lambda: [l.split('\t') for l in sh(ENV + ' cat $XDG_RUNTIME_DIR/zohara-shortcuts-$WAYLAND_DISPLAY').splitlines()]
sh(f'rm -f {cfg}'); nap(2)
try:
    mark = len(events()); key('meta_l', 'slash'); nap(2.5); shot('164-list')
    check("Super+/ opens it, with rows", 'shortcuts:opened' in events()[mark:] and any(e.startswith('shortcuts:rows:') and int(e.rsplit(':', 1)[1]) > 20 for e in events()[mark:]), events()[mark:])
    key('esc'); check("Escape closes it", 'shortcuts:closed' in events()[mark:], events()[mark:])
    # the search box has the keyboard: the list under it moves by the page keys and the arrows (the picture below the box)
    def lines(n):
        shot(n); return subprocess.run(['magick', f'{SHOTS}/{n}.png', '-crop', '840x380+220+240', '-format', '%#', 'info:'], capture_output=True, text=True).stdout
    key('meta_l', 'slash'); nap(2); top = lines('164-top'); key('pgdn'); paged = lines('164-paged'); key('pgup'); back = lines('164-back')
    check("Page Down moves the list and Page Up brings it back", paged != top and back == top, (top[:8], paged[:8], back[:8]))
    key('down'); stepped = lines('164-stepped'); key('up'); again = lines('164-again')
    check("so do the arrows", stepped != top and again == top, (top[:8], stepped[:8], again[:8]))
    key('esc'); nap(1)
    mark = len(events()); key('meta_l', 'f1'); nap(2); key('meta_l', 'f1'); nap(2)
    check("Super+F1 opens and closes it", [e for e in events()[mark:] if e in ('shortcuts:opened', 'shortcuts:closed')] == ['shortcuts:opened', 'shortcuts:closed'], events()[mark:])
    files = [l for l in listed() if 'Super+E' in l[2:]]    # not Super+Esc
    check("the file manager's keys are in it", files == [['Programs', 'Files', 'Super+E']], files or listed()[:8])
    sh(f"mkdir -p /home/tester/.config/zohara; printf '[shortcuts]\\nfiles = \"Super+Shift+J\"\\n' > {cfg}"); nap(3.5)
    check("a moved shortcut is listed with its new keys", any('Super+Shift+J' in l[-1] for l in listed()) and not any('Super+E' in l[2:] for l in listed()), [l for l in listed() if 'J' in l[-1]])
finally:
    sh(f'rm -f {cfg}')
