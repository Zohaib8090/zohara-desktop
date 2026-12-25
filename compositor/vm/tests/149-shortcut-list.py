# session: start-zshell.sh
# The list of the shortcuts (Super+/ and Super+F1): it opens, closes, and follows the settings file.
# NOT RUN YET (written without a virtual machine at hand). Look at 149-*.png too: the columns and the words.
cfg = '/home/tester/.config/zohara/compositor.toml'
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
listed = lambda: [l.split('\t') for l in sh(ENV + ' cat $XDG_RUNTIME_DIR/zohara-shortcuts-$WAYLAND_DISPLAY').splitlines()]
sh(f'rm -f {cfg}'); nap(2)
try:
    mark = len(events()); key('meta_l', 'slash'); nap(2.5); shot('149-list')
    check("Super+/ opens it, with rows", 'shortcuts:opened' in events()[mark:] and any(e.startswith('shortcuts:rows:') and int(e.rsplit(':', 1)[1]) > 20 for e in events()[mark:]), events()[mark:])
    key('esc'); check("Escape closes it", 'shortcuts:closed' in events()[mark:], events()[mark:])
    mark = len(events()); key('meta_l', 'f1'); nap(2); key('meta_l', 'f1'); nap(2)
    check("Super+F1 opens and closes it", [e for e in events()[mark:] if e in ('shortcuts:opened', 'shortcuts:closed')] == ['shortcuts:opened', 'shortcuts:closed'], events()[mark:])
    files = [l for l in listed() if 'Super+E' in l[-1]]; check("the file manager's keys are in it", len(files) == 1, listed()[:8])
    sh(f"mkdir -p /home/tester/.config/zohara; printf '[shortcuts]\\nfiles = \"Super+Shift+J\"\\n' > {cfg}"); nap(3.5)
    check("a moved shortcut is listed with its new keys", any('Super+Shift+J' in l[-1] for l in listed()) and not any(l[-1] == 'Super+E' for l in listed()), [l for l in listed() if 'J' in l[-1]])
finally:
    sh(f'rm -f {cfg}')
