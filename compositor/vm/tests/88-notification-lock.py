# session: start-zshell.sh
# env: ZOHARA_LOCK=sh /tmp/wmtest/autolock.sh
# Notification settings: while the screen is locked a notification is drawn without its text (the shell is told by the
# compositor's `zohara-locked` file), after the unlock with it; `popup_seconds` sets how long a pop-up stays; with
# `hide_when_locked = false` the text is not left out. Nothing of the shell is on the screen while it is locked, so the
# hiding is checked by the shell's events and the state file, not by a picture of the lock screen.
# NOT TESTED: the words of the hidden card (no text reading), zohara-lock itself (the test lock program is used).
import os, re
from drive import HERE, ENV
bus = ENV + " export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; "
user = 'export XDG_RUNTIME_DIR=/run/user/1000; '
events = lambda: sh('cat /tmp/wmtest/events.log').split('\n')
count = lambda what: sum(e.startswith(what) for e in events())
locked_file = lambda: sh(ENV + ' cat $XDG_RUNTIME_DIR/zohara-locked-$WAYLAND_DISPLAY').strip()
notify = lambda summary: (sh(bus + f'notify-send -a lock-test {summary} secret-words'), nap(2))
conf = '/tmp/wmtest/conf/desktop.toml'
base = open(os.path.join(HERE, 'guest', 'session.toml')).read()
preset = lambda extra: (sh(f'cat > {conf}', (base + extra).encode()), nap(3))
def box(a, b):
    r = subprocess.run(['magick', f'{SHOTS}/{a}.png', f'{SHOTS}/{b}.png', '-compose', 'difference', '-composite', '-crop', '580x752+700+0', '+repage', '-threshold', '6%', '-format', '%@', 'info:'], capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+)', r.stdout)
    return (int(m.group(1)), int(m.group(2))) if m else (0, 0)
def shown(name):
    vm.move(640, 300); nap(0.5); shot(name); return box('880-quiet', name)
def unlock():
    typ('open'); key('ret'); nap(3)

try:
    sh(user + 'systemctl --user stop plasma-plasmashell.service'); nap(2)
    session('sh /tmp/wmtest/start-zshell.sh', ['ZOHARA_LOCK=sh /tmp/wmtest/autolock.sh']); nap(3)
    vm.move(640, 300); nap(1); shot('880-quiet')
    check("the state file says unlocked", locked_file() == 'off', locked_file())
    preset('\n[notifications]\npopup_seconds = 60\n')
    key('meta_l', 'l'); nap(5)
    check("the state file says locked", locked_file() == 'on', locked_file())
    notify('one')
    check("a notification that comes while locked is drawn without its text", count('notifications:hidden:') == 1, events()[-6:])
    unlock()
    check("unlocked again", locked_file() == 'off' and 'notifications:unlocked' in events(), (locked_file(), events()[-6:]))
    nap(8)
    check("a pop-up stays as long as the preset says", shown('881-still')[1] > 60, shown('881-still'))
    sh('echo notifications-clear > /tmp/wmtest/ctl'); nap(1.5)

    preset('\n[notifications]\npopup_seconds = 2\n')
    notify('two'); nap(4)
    check("and goes when that time is up", shown('882-gone')[1] < 20, shown('882-gone'))
    sh('echo notifications-clear > /tmp/wmtest/ctl'); nap(1)

    preset('\n[notifications]\nhide_when_locked = false\npopup_seconds = 60\n')
    before = count('notifications:hidden:'); popped = count('notifications:popup:')
    key('meta_l', 'l'); nap(5); notify('three')
    check("with the setting off the text is not left out", count('notifications:popup:') == popped + 1 and count('notifications:hidden:') == before, events()[-6:])
    unlock()
    errs = sh("grep -i -E 'panic|CRITICAL' /tmp/wmtest/shell.log")
    check("no panic", errs.strip() == '', errs)
finally:
    sh(user + 'systemctl --user start plasma-plasmashell.service')
