# session: start-zshell.sh
# Notification text: bold, italic and links are read, other markup goes, a link opens only by a click on it (a stand-in
# xdg-open logs what it is given) and that click is not also the card's; a click elsewhere on the card is the default
# action; a long one opens with "More"; "Snooze" puts it away and it comes back (ZOHARA_SNOOZE_SECONDS, not an hour).
# Where the buttons are is worked out from the popup's box in a screenshot: a miss fails a check, it cannot pass one.
# NOT TESTED: the list's own buttons, the "5 min ago" text (unit tests; the screenshot shows "now"), a real browser.
import os, re
from drive import HERE, ENV
bus = ENV + " export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; "
user = 'export XDG_RUNTIME_DIR=/run/user/1000; '
LOG = '/tmp/wmtest/opened.log'
events = lambda: sh('cat /tmp/wmtest/events.log').split('\n')
opened = lambda: sh(f'cat {LOG} 2>/dev/null').split()
acted = lambda: sh('cat /tmp/wmtest/actions.log 2>/dev/null').count('member=ActionInvoked')
ctl = lambda c: (sh(f'echo "{c}" > /tmp/wmtest/ctl'), nap(1.5))
SEND = '''import sys
from gi.repository import Gio, GLib
summary, body, actions = sys.argv[1], sys.argv[2], sys.argv[3:]
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
print(bus.call_sync('org.freedesktop.Notifications', '/org/freedesktop/Notifications', 'org.freedesktop.Notifications',
    'Notify', GLib.Variant('(susssasa{sv}i)', ('test', 0, '', summary, body, actions, {}, 0)), None, 0, -1, None)[0])
'''
def notify(summary, body, actions=()):
    words = ' '.join("'" + w.replace("'", "'\\''") + "'" for w in (summary, body, *actions))
    return sh(bus + f'python3 /tmp/wmtest/send.py {words} 2>&1').strip()
def box(a, b):
    r = subprocess.run(['magick', f'{SHOTS}/{a}.png', f'{SHOTS}/{b}.png', '-compose', 'difference', '-composite', '-crop', '580x752+700+0', '+repage', '-threshold', '6%', '-format', '%@', 'info:'], capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+)', r.stdout)
    return (700 + int(m.group(3)), int(m.group(4)), int(m.group(1)), int(m.group(2))) if m else (0, 0, 0, 0)
def shown(name):
    vm.move(640, 300); nap(1.5); shot(name); return box('870-quiet', name)

try:
    sh(user + 'systemctl --user stop plasma-plasmashell.service'); nap(2)
    session('sh /tmp/wmtest/start-zshell.sh', ['ZOHARA_SNOOZE_SECONDS=8']); nap(3)
    sh('cat > /tmp/wmtest/send.py', SEND.encode())
    sh(f"rm -f {LOG} /tmp/wmtest/actions.log; printf '#!/bin/sh\\necho \"$@\" >> {LOG}\\n' | sudo tee /usr/local/bin/xdg-open >/dev/null && sudo chmod 755 /usr/local/bin/xdg-open")
    sh(bus + "setsid dbus-monitor --session \"type='signal',interface='org.freedesktop.Notifications'\" > /tmp/wmtest/actions.log 2>&1 < /dev/null &"); nap(1)
    vm.move(640, 300); nap(1); shot('870-quiet')
    notify('Links', '<a href="https://example.org/zohara">a long link to the page of this test</a>', ('default', 'Open'))
    b = shown('871-link')
    check("a notification with a link pops up", b[2] >= 340 and b[3] > 60, (b, events()[-5:]))
    check("nothing is opened by showing it", opened() == [], opened())
    # the column begins after the padding, the icon and the spacing; the buttons are the last row
    left, bottom = b[0] + 12 + 40 + 8, b[1] + b[3] - 13
    click(left + 40, bottom - 38); nap(2)
    check("a click on the link opens its address", opened() == ['https://example.org/zohara'], (b, opened()))
    check("and is not also the default action", acted() == 0, acted())
    click(b[0] + 24, b[1] + b[3] - 20); nap(2)
    check("a click on the card is the default action", acted() == 1 and len(opened()) == 1, (acted(), opened()))
    ctl('notifications-clear')

    notify('Files', '<a href="file:///etc/passwd">a long link to a file of this system</a>')
    b = shown('872-file')
    click(b[0] + 12 + 48 + 40, b[1] + b[3] - 13 - 38); nap(2)
    check("a link to a file cannot be opened", b[3] > 60 and len(opened()) == 1, (b, opened()))
    ctl('notifications-clear')

    notify('Long', 'many words of a long notification ' * 25)
    short = shown('873-long')
    # "More" is the first button of the row
    click(short[0] + 12 + 48 + 20, short[1] + short[3] - 13 - 12); nap(1)
    tall = shown('874-more')
    check("a long one opens", any(e.startswith('notifications:more:') for e in events()) and tall[3] > short[3] + 40, (short, tall, events()[-5:]))
    ctl('notifications-clear')

    notify('Later', 'see me again')
    b = shown('875-before')
    click(b[0] + 12 + 48 + 30, b[1] + b[3] - 13 - 12); nap(1)
    gone = shown('876-snoozed')
    check("Snooze takes it away", any(e.startswith('notifications:snoozed:') for e in events()) and gone[3] < 20, (b, gone, events()[-5:]))
    nap(9)
    back = shown('877-back')
    check("and it comes back", back[2] >= 340 and back[3] > 60, back)
    errs = sh("grep -i -E 'panic|CRITICAL' /tmp/wmtest/shell.log")
    check("no panic", errs.strip() == '', errs)
finally:
    sh("pkill -f 'dbus-monito[r] --session'; sudo rm -f /usr/local/bin/xdg-open; rm -f /tmp/wmtest/send.py " + LOG)
    sh(user + 'systemctl --user start plasma-plasmashell.service')
