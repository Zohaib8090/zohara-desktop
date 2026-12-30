# session: start-compositor-shell.sh
# shell: compositor
# `[taskbar] indicator`: the mark under a task button as a bar (the usual), dots, lines or nothing. The setting applies
# while the shell runs. Looked at in the screenshots `205-pill`, `205-dot`, `205-line` and `205-none`; `205-card` shows
# the outline around the window in use (TWO) in the card of window pictures. Checked: the shell takes each value, and
# the screen under the buttons changes with it.
BUTTON = (132, 776)
CONF = '/tmp/wmtest/conf/desktop.toml'
events = lambda: sh('cat /tmp/wmtest/events.log').split()
def foot(name):
    """The pixels of the bar's foot under the two task buttons."""
    from PIL import Image
    shot(name)
    return Image.open(os.path.join(SHOTS, name + '.png')).convert('RGB').crop((100, 785, 260, 800)).tobytes()
try:
    import os
    from drive import SHOTS, HERE
    vm.move(400, 300); nap(1)
    base = open(os.path.join(HERE, 'guest', 'session.toml')).read()
    seen = {}
    for style in ('pill', 'dot', 'line', 'none'):
        sh(f'mkdir -p /tmp/wmtest/conf; cat > {CONF}', (base + f'\n[taskbar]\nindicator = "{style}"\n').encode()); nap(7)
        seen[style] = foot('205-' + style)
    check("each style draws something else under the buttons", len(set(seen.values())) == 4,
          {s: hash(v) for s, v in seen.items()})
    sh(f'cat > {CONF}', base.encode()); nap(6)
    vm.move(400, 300); nap(0.5)
    mark = len(events())
    vm.move(*BUTTON); nap(3)
    check("the card of window pictures opens", any(w.startswith('thumbs:opened') for w in events()[mark:]), events()[mark:][-6:])
    shot('205-card')
    errs = sh("grep -i -E 'panic|CRITICAL' /tmp/wmtest/shell.log")
    check("no panic or error in the shell", errs.strip() == '', errs)
finally:
    vm.move(400, 300)
    sh(f'rm -f {CONF}')
