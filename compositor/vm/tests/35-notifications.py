# session: start-zshell.sh
# Zohara's shell shows notifications: popups in the corner above the bar, a list that opens and clears, sizes of
# their own that apply while it runs. Sent from inside the VM with gdbus, over the session's bus.
import os, re
from drive import HERE, ENV
bus = ENV + " export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; "
dest = "gdbus call --session --dest org.freedesktop.Notifications --object-path /org/freedesktop/Notifications --method org.freedesktop.Notifications."
def notify(summary, body, actions="[]", timeout=0, replaces=0):
    return sh(bus + dest + f'Notify test {replaces} "" "{summary}" "{body}" "{actions}" "{{}}" {timeout} 2>&1').strip()
def box(a, b):
    # left, top, width, height of what differs between two shots, above the bar and right of the test windows
        # (their text cursor blinks)
    r = subprocess.run(['magick', f'{SHOTS}/{a}.png', f'{SHOTS}/{b}.png', '-compose', 'difference', '-composite', '-crop', '580x752+700+0', '+repage', '-threshold', '6%', '-format', '%@', 'info:'], capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+)', r.stdout)
    return (700 + int(m.group(3)), int(m.group(4)), int(m.group(1)), int(m.group(2))) if m else (0, 0, 0, 0)
events = lambda: sh('cat /tmp/wmtest/events.log').split('\n')
log_tail = lambda: sh('tail -5 /tmp/wmtest/shell.log')
ctl = lambda c: (sh(f'echo "{c}" > /tmp/wmtest/ctl'), nap(1.5))
conf = '/tmp/wmtest/conf/desktop.toml'
base = open(os.path.join(HERE, 'guest', 'session.toml')).read()
with_bell = base.replace('[[bar.part]]\ntype = "clock"', '[[bar.part]]\ntype = "notifications"\n\n[[bar.part]]\ntype = "clock"')
def preset(text, wait=3):
    sh(f'cat > {conf}', text.encode()); nap(wait)

# a Plasma session on another console shares the bus and answers for notifications: it is stopped for this test,
# and our session started again so that our shell can take the name
user = 'export XDG_RUNTIME_DIR=/run/user/1000; '
try:
    sh(user + 'systemctl --user stop plasma-plasmashell.service'); nap(2)
    session('sh /tmp/wmtest/start-zshell.sh', ['ZOHARA_POWER_SUPPLY_DIR=/tmp/fakebat', 'ZOHARA_BATTERY_SECONDS=1'])
    preset(with_bell)
    caps = sh(bus + dest + 'GetCapabilities 2>&1')
    check("the shell answers for notifications", "'body'" in caps and "'body-markup'" in caps, (caps, log_tail()))
    vm.move(640, 300); nap(1); shot('350-quiet')
    first = notify('Hello', 'a <b>plain</b> body', "['default', 'Open', 'reply', 'Reply']")
    nap(1.5); shot('351-popup'); b = box('350-quiet', '351-popup')
    check("a notification is taken and pops up", first == '(uint32 1,)' and 'notifications:popup:1' in events(), (first, events()[-5:]))
    check("in the bottom right corner above the bar, as wide as it should be", 340 <= b[2] <= 400 and b[0] + b[2] >= 1262 and 720 <= b[1] + b[3] <= 748, b)
    check("it does not take the keyboard", state('two').get('active'), state('two'))
    preset(with_bell + '\n[ui.notifications]\nwidth = 520\nicon = 64\ntext = 20\nradius = 30\n'); shot('352-big'); c = box('350-quiet', '352-big')
    check("a changed size applies while it runs", 500 <= c[2] <= 560 and c[3] > b[3], (b, c, log_tail()))
    preset(with_bell + '\n[ui.notifications]\nwidth = 9000\n'); shot('353-wrong')
    # the mistake is told in a card of its own, which stands above the one that was there and leaves it as it was
    told = box('352-big', '353-wrong')
    check("a size out of range changes nothing and is reported", 500 <= told[2] <= 560 and told[1] + told[3] <= c[1] + 2 and 'out of range' in log_tail(), (told, c, log_tail()))
    preset(with_bell)
    long = notify('L' * 3000, 'word ' * 3000); nap(2); shot('354-long'); d = box('350-quiet', '354-long')
    check("very long text stays a small card", 340 <= d[2] <= 400 and d[3] < 500, (long, d))
    for i in range(8):
        notify(f'many {i}', 'x', timeout=2000)
    nap(1); shot('355-many')
    check("only a few popups at once", box('350-quiet', '355-many')[1] > 60, box('350-quiet', '355-many'))
    nap(8); vm.move(640, 300); shot('356-timed-out'); e = box('350-quiet', '356-timed-out')
    check("timed popups go, those that never time out stay", 0 < e[3] < box('350-quiet', '355-many')[3], e)
    ctl('notifications'); shot('357-list'); f = box('350-quiet', '357-list')
    check("the list opens with them", 'notifications:opened' in events() and f[2] >= 340 and f[3] > 300, (f, events()[-5:]))
    key('esc'); check("Escape closes it", 'notifications:closed' in events()[-4:], events()[-5:])
    ctl('notifications'); ctl('notifications-clear'); shot('358-cleared'); g = box('350-quiet', '358-cleared')
    check("clearing empties the list", 0 < g[3] < f[3] and g[3] < 200, g)
    ctl('notifications'); vm.move(640, 300); nap(1); shot('359-closed')
    check("and nothing is left on the screen", box('350-quiet', '359-closed')[2] < 100, box('350-quiet', '359-closed'))
    # Close by number
    n = notify('to close', 'x'); num = re.search(r'uint32 (\d+)', n); nap(1.5)
    sh(bus + dest + f'CloseNotification {num.group(1) if num else 0}'); nap(1.5); shot('360-closed-by-call')
    check("a program can close its own", box('359-closed', '360-closed-by-call')[2] < 100, (n, box('359-closed', '360-closed-by-call')))
    # do not disturb: nothing pops up, and it is still kept
    quiet_file = '/home/tester/.local/state/zohara/do-not-disturb'
    popped = lambda: sum(e.startswith('notifications:popup') for e in events())
    sh(f'mkdir -p $(dirname {quiet_file}); touch {quiet_file}'); before = popped(); notify('hushed', 'x', timeout=20000); nap(2)
    check("with do not disturb there is no pop-up", popped() == before, events()[-5:])
    ctl('notifications'); nap(1); shot('361-kept')
    check("the notification is still kept in the list", box('359-closed', '361-kept')[3] > 100, box('359-closed', '361-kept'))
    ctl('notifications'); sh(f'rm -f {quiet_file}'); notify('heard', 'x', timeout=3000); nap(2)
    check("without it there is one again", popped() == before + 1, events()[-5:])
    # the battery runs low: the shell says so, once. Each notification gets the next number, so the numbers around
    # show how many were sent in between
    numbered = lambda: int(re.search(r'uint32 (\d+)', notify('count', 'x', timeout=500)).group(1))
    first = numbered()
    sh('mkdir -p /tmp/fakebat/BAT0; cd /tmp/fakebat/BAT0; echo Battery > type; echo Discharging > status; echo 12 > capacity'); nap(4)
    second = numbered()
    check("a low battery is warned about", second - first == 2, (first, second, log_tail()))
    nap(4); third = numbered()
    check("once", third - second == 1, (second, third))
    sh('rm -rf /tmp/fakebat')
    check("the shell is still running", sh('pgrep -cf "[z]ohara-shell --config-dir"').strip() == '1', log_tail())
    errs = sh("grep -i -E 'panic|CRITICAL' /tmp/wmtest/shell.log"); check("no panic", errs.strip() == '', errs)
finally:
    sh(user + 'systemctl --user start plasma-plasmashell.service')
    # the low battery switched the battery saver on, and no charger comes to switch it off again
    sh('powerprofilesctl set balanced 2>/dev/null')
