# session: start-compositor-shell.sh
# shell: compositor
# env: ZOHARA_LOCK=sh /tmp/wmtest/autolock.sh
# Smarter notifications: at most three pop-ups of one program and the rest counted; a `value` bar changed where it is
# (same id, its time not restarted); `replaces_id` of another program's gives a new one; the reply box (the pop-up does not
# take the keyboard by appearing, a click in the box does, Enter sends NotificationReplied to the asker, a card taken
# over from another connection gets nothing; none while locked); the settings file of the programs (priority comes
# through, pop-ups off); right click opens the settings; do not disturb by hand (it outlasts a full-screen window), by a
# full-screen window and by the schedule, critical ones coming through. The compositor's own shell, as in a session.
# Read from the shell's events and the bus. The places clicked are worked out from the pop-up's box in a screenshot: a
# miss fails a check, it cannot pass one.
# NOT TESTED: the group's Show, Hide and Clear buttons in the list, the three switches, action icons, transient and
# resident on the screen (unit tests of the store, the drafts and the file), the pictures of the bar and of the moon,
# a click on a button of a pop-up giving the keyboard back, touch, a second screen.
import os, re
from drive import HERE, ENV, SHOTS
bus = ENV + " export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; "
user = 'export XDG_RUNTIME_DIR=/run/user/1000; '
dest = "gdbus call --session --dest org.freedesktop.Notifications --object-path /org/freedesktop/Notifications --method org.freedesktop.Notifications."
STATE = '/home/tester/.local/state/zohara'
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
bus_log = lambda: sh('cat /tmp/wmtest/signals.log 2>/dev/null')
ctl = lambda c: (sh(f'echo "{c}" > /tmp/wmtest/ctl'), nap(1.5))
conf = '/tmp/wmtest/conf/desktop.toml'
base = open(os.path.join(HERE, 'guest', 'session.toml')).read()
preset = lambda extra: (sh(f'cat > {conf}', (base + extra).encode()), nap(3))

def notify(summary, app='test', actions='[]', hints='{}', timeout=0, replaces=0):
    out = sh(bus + dest + f'Notify {app} {replaces} "" "{summary}" "words" "{actions}" "{hints}" {timeout} 2>&1')
    found = re.search(r'uint32 (\d+)', out)
    return int(found.group(1)) if found else 0

# a question from a program that stays on the bus to hear the answer: one that leaves takes its reply box with it
ASK = '''import sys
from gi.repository import Gio, GLib
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
print(bus.call_sync('org.freedesktop.Notifications', '/org/freedesktop/Notifications', 'org.freedesktop.Notifications',
    'Notify', GLib.Variant('(susssasa{sv}i)', ('test', int(sys.argv[2]), '', sys.argv[1], 'words', ['inline-reply', 'Answer'], {}, 0)), None, 0, -1, None)[0], flush=True)
GLib.MainLoop().run()
'''

def ask(summary, replaces=0):
    sh(bus + f'setsid python3 -u /tmp/wmtest/ask.py {summary} {replaces} > /tmp/wmtest/ask.log 2>&1 < /dev/null &'); nap(2)
    out = sh('cat /tmp/wmtest/ask.log').strip()
    return int(out) if out.isdigit() else 0

full = lambda: (sh(ENV + ' cd /tmp/wmtest; setsid python3 -u win.py FULL fullscreen > full.log 2>&1 < /dev/null &'), nap(5))
shell_pid = lambda: sh('pgrep -f "[z]ohara-shell .*--config-dir"').strip()

# what the front test window's own box holds, as it logs each change
texts = lambda: [l for l in log('two') if ' text ' in l]

def since(mark, word):
    return [e for e in events()[mark:] if e.startswith(word)]

def box(a, b):
    r = subprocess.run(['magick', f'{SHOTS}/{a}.png', f'{SHOTS}/{b}.png', '-compose', 'difference', '-composite', '-crop', '580x752+700+0', '+repage', '-threshold', '6%', '-format', '%@', 'info:'], capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+)', r.stdout)
    return (700 + int(m.group(3)), int(m.group(4)), int(m.group(1)), int(m.group(2))) if m else (0, 0, 0, 0)

def shown(name):
    vm.move(640, 300); nap(1.5); shot(name); return box('1110-quiet', name)

def fresh():
    ctl('notifications-clear'); nap(1)
    return len(events())

try:
    sh(user + 'systemctl --user stop plasma-plasmashell.service'); nap(2)
    # flags: pop-ups, sound, lock screen, priority. The shell reads the file as it starts
    sh(f"mkdir -p {STATE}; rm -f {STATE}/do-not-disturb; printf 'prio\\t1101\\nmuted\\t0100\\nbad line\\n' > {STATE}/notification-programs.txt")
    began = sh('date +%s').strip()
    session('sh /tmp/wmtest/start-compositor-shell.sh', ['ZOHARA_LOCK=sh /tmp/wmtest/autolock.sh'], shell=True); nap(3)
    pid = shell_pid()
    sh('cat > /tmp/wmtest/ask.py', ASK.encode())
    sh(bus + "setsid dbus-monitor --session \"type='signal',interface='org.freedesktop.Notifications'\" > /tmp/wmtest/signals.log 2>&1 < /dev/null &"); nap(1)
    vm.move(640, 300); nap(1); shot('1110-quiet')
    caps = sh(bus + dest + 'GetCapabilities 2>&1')
    check("inline reply and action icons are said", "'inline-reply'" in caps and "'action-icons'" in caps, caps)

    mark = fresh()
    for i in range(6):
        notify(f'many {i}', app='many')
    nap(1.5); shot('1111-many')
    check("six of one program: three pop up and three are counted", 'notifications:left-out:3' in since(mark, 'notifications:left-out:'), events()[mark:][-8:])

    mark = fresh()
    bar = notify('copying', app='copy', hints="{'value': <int32 10>}", timeout=12000)
    low = shown('1112-low')
    nap(5)
    again = notify('copying', app='copy', hints="{'value': <int32 90>}", timeout=12000, replaces=bar)
    high = shown('1113-high')
    check("the card is changed where it is, not drawn anew", 'notifications:updated' in events()[mark:], events()[mark:][-6:])
    # the card alone: the windows' carets blink
    x, y, w, h = low
    for name in ('1112-low', '1113-high'):
        subprocess.run(['magick', f'{SHOTS}/{name}.png', '-crop', f'{w}x{h}+{x}+{y}', '+repage', f'{SHOTS}/{name}-card.png'])
    r = subprocess.run(['magick', 'compare', '-metric', 'AE', '-fuzz', '6%', f'{SHOTS}/1112-low-card.png', f'{SHOTS}/1113-high-card.png', 'null:'], capture_output=True, text=True)
    check("a new value keeps the id and the place, and the bar moves", again == bar and low == high and w > 0 and float((r.stderr.split() or ['0'])[0]) > 100, (bar, again, low, high, r.stderr))
    nap(3)
    gone = shown('1114-gone')
    check("and does not restart the pop-up's time", gone[3] < 20, gone)
    mine = notify('mine', app='one')
    other = notify('not yours', app='two', replaces=mine)
    check("another program's id in replaces_id gives a new notification", mine and other and other != mine, (mine, other))

    mark = fresh()
    asked = ask('Question')
    b = shown('1115-reply')
    typ('zz'); nap(1)
    check("a pop-up with a reply box does not take the keyboard: typing still reaches the window",
          f'notifications:reply-box:{asked}' in events()[mark:] and texts()[-1:] and texts()[-1].endswith('zz') and not since(mark, 'notifications:typing:'),
          (texts()[-3:], events()[mark:][-6:]))
    # the box is the row above the buttons
    click(b[0] + 12 + 40 + 8 + 60, b[1] + b[3] - 58); nap(1.5)
    check("a click in the box takes it", f'notifications:typing:{asked}' in events()[mark:], (b, events()[mark:][-6:]))
    typ('hello'); key('ret'); nap(2)
    heard = bus_log()
    check("Enter sends NotificationReplied with the text", 'member=NotificationReplied' in heard and f'uint32 {asked}' in heard and 'string "hello"' in heard, heard[-600:])
    check("the answered one goes", shown('1116-answered')[3] < 20, shown('1116-answered'))
    check("what was typed in the box did not reach the window", not any('hello' in l for l in texts()), texts()[-3:])
    had = len(texts())
    typ('q'); nap(1)
    check("and the window has the keyboard again", len(texts()) > had and texts()[-1].endswith('q'), texts()[-3:])

    mark = fresh()
    second = ask('Second')
    b = shown('1116-second')
    click(b[0] + 12 + 40 + 8 + 60, b[1] + b[3] - 58); nap(1.5)
    typ('sec'); nap(1)
    # another connection under the same program name: it may replace the card, not have the words
    took = ask('Changed', replaces=second)
    key('ret'); nap(2)
    check("a card taken over from another connection does not get what was typed",
          f'notifications:typing:{second}' in events()[mark:] and took == second and 'string "sec"' not in bus_log(),
          (second, took, events()[mark:][-6:]))
    had = len(texts())
    typ('w'); nap(1)
    check("and the keyboard is back with the window", len(texts()) > had and texts()[-1].endswith('w'), texts()[-3:])

    mark = fresh()
    one = notify('Set me')
    b = shown('1117-set')
    vm.move(b[0] + 30, b[1] + b[3] // 2); nap(0.5)
    vm.click(b[0] + 30, b[1] + b[3] // 2, button='right'); nap(1.5)
    tall = shown('1118-settings')
    check("a right click opens the program's settings", f'notifications:settings:{one}' in events()[mark:] and tall[3] > b[3] + 60, (b, tall, events()[mark:][-5:]))

    mark = fresh()
    notify('silent one', app='muted'); nap(1.5)
    check("a program with pop-ups off gets none", not since(mark, 'notifications:popup:'), events()[mark:][-5:])
    sh(f'touch {STATE}/do-not-disturb'); nap(2)
    mark = fresh()
    notify('hushed'); nap(1.5)
    check("do not disturb holds a usual one back", not since(mark, 'notifications:popup:'), events()[mark:][-5:])
    urgent = notify('urgent', hints="{'urgency': <byte 2>}"); nap(1.5)
    check("a critical one comes through", f'notifications:popup:{urgent}' in events()[mark:], events()[mark:][-5:])
    mark = fresh()
    first = notify('first', app='prio'); nap(1.5)
    check("a priority program comes through", f'notifications:popup:{first}' in events()[mark:], events()[mark:][-5:])
    mark = len(events())
    full()
    sh("pkill -f 'win[.]py FULL'"); nap(4)
    check("switched on by hand, it outlasts a full-screen window",
          sh(f'test -f {STATE}/do-not-disturb && echo there').strip() == 'there' and 'notifications:quiet:off' not in events()[mark:],
          events()[mark:][-6:])
    sh(f'rm -f {STATE}/do-not-disturb'); nap(2)

    mark = fresh()
    full()
    check("a full-screen window in use turns do not disturb on", 'notifications:quiet:on' in events()[mark:], (events()[mark:][-6:], state('full')))
    held = len(events())
    notify('during the film'); nap(1.5)
    check("and no pop-up comes", not since(held, 'notifications:popup:'), events()[held:][-5:])
    sh("pkill -f 'win[.]py FULL'"); nap(4)
    check("off again when it goes", 'notifications:quiet:off' in events()[held:], events()[held:][-6:])

    mark = fresh()
    preset('\n[notifications]\nquiet_fullscreen = false\n')
    full()
    check("quiet_fullscreen = false: a full-screen window changes nothing", 'notifications:quiet:on' not in events()[mark:], events()[mark:][-6:])
    sh("pkill -f 'win[.]py FULL'"); nap(3)
    start, end = sh("date -d '-1 hour' +%H:%M; date -d '+1 hour' +%H:%M").split()
    mark = len(events())
    preset(f'\n[notifications]\nquiet_from = "{start}"\nquiet_to = "{end}"\n')
    check("the schedule turns it on", 'notifications:quiet:on' in events()[mark:], (start, end, events()[mark:][-6:]))
    preset('')
    check("and off when it is taken out", 'notifications:quiet:off' in events()[mark:], events()[mark:][-6:])

    mark = fresh()
    key('meta_l', 'l'); nap(5)
    secret = ask('Secret')
    check("while locked the card is drawn without its text and with no reply box",
          f'notifications:hidden:{secret}' in events()[mark:] and f'notifications:reply-box:{secret}' not in events()[mark:],
          events()[mark:][-6:])
    typ('open'); key('ret'); nap(3)
    errs = sh(f"sudo journalctl --since @{began} --no-pager | grep -a 'panicked' || true")
    check("no panic, and the same shell as at the start", errs.strip() == '' and pid != '' and shell_pid() == pid, (errs, pid, shell_pid()))
finally:
    sh(f"pkill -f 'win[.]py FULL'; pkill -f 'ask[.]py'; pkill -f 'dbus-monito[r] --session'; rm -f {STATE}/do-not-disturb {STATE}/notification-programs.txt /tmp/wmtest/signals.log /tmp/wmtest/ask.py /tmp/wmtest/ask.log")
    sh(user + 'systemctl --user start plasma-plasmashell.service')
