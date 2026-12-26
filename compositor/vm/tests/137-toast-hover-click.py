# session: none
# Notification cards (Lane C, C3). A pointer resting on a pop-up keeps its time from running, and leaving gives it the full
# time again. A finger held on it does the same. A click on a card with no default action brings the window of its program
# forward (the card's `desktop-entry` is `sixty`, the window's app_id is SIXTY, and the window is minimised on desktop 2),
# and the card goes (NotificationClosed with reason 2). A card with a default action also sends ActionInvoked 'default'
# to its sender: `notify-send -w -A` prints the key it got. A card whose program has no window stays where it is.
# Run in the VM on 2026-12-25 (17/17). The card is found from a screenshot (box(), as test 35), and the pointer rests on
# (1100, 700) inside it. A Plasma session on the VM's other console owns the notification name, so it is stopped first.
# NOT TESTED: whether desktop 2 is shown after the click (only the window's `active` is read); a resident card; a shell's
# own card (the screenshot card); a card on the open list; a card under the lock; a touch screen (a finger only through
# finger.py); a second screen; a card's time running out while it is held.
import re, subprocess
from drive import HERE, ENV, SHOTS

bus = ENV + " export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; "
dest = "gdbus call --session --dest org.freedesktop.Notifications --object-path /org/freedesktop/Notifications --method org.freedesktop.Notifications."
POINT = (1100, 700)     # inside a pop-up in the bottom right corner, above the bar
AWAY = (640, 300)       # bare ground between the test windows
CONF = '~/.config/zohara/compositor.toml'
closed = lambda: sh('cat /tmp/wmtest/signals.log 2>/dev/null')

def notify(summary, hints='{}', actions='[]', timeout=0):
    out = sh(bus + dest + f'Notify test 0 "" "{summary}" "words" "{actions}" "{hints}" {timeout} 2>&1')
    found = re.search(r'uint32 (\d+)', out)
    return int(found.group(1)) if found else 0

def dismissed(cid):
    # dbus-monitor prints the signal's name, then its two arguments: the id, then the reason (2: dismissed by the person)
    return re.search(rf'member=NotificationClosed\n\s+uint32 {cid}\n\s+uint32 2', closed()) is not None

def park():
    # the pointer is in the screenshot and box() would count it. Moved twice, as the guest drops a position it has
    vm.move(600, 320); nap(0.2); vm.move(*AWAY); nap(0.5)

def box(a, b):
    # left, top, width, height of what differs between two shots, in the corner above the bar and right of the test windows
    r = subprocess.run(['magick', f'{SHOTS}/{a}.png', f'{SHOTS}/{b}.png', '-compose', 'difference', '-composite', '-crop', '380x752+900+0', '+repage', '-threshold', '6%', '-format', '%@', 'info:'], capture_output=True, text=True)
    m = re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+)', r.stdout)
    return (900 + int(m.group(3)), int(m.group(4)), int(m.group(1)), int(m.group(2))) if m else (0, 0, 0, 0)

# a Plasma session on another console shares the bus and answers for notifications: it is stopped for this test
user = 'export XDG_RUNTIME_DIR=/run/user/1000; '
try:
    sh(user + 'systemctl --user stop plasma-plasmashell.service'); nap(2)
    session('sh /tmp/wmtest/start-compositor-shell.sh', shell=True)
    sh(f'mkdir -p ~/.config/zohara && cat > {CONF}', b'[desktops]\nnames = ["Work", "Home"]\n[keyboard]\non_screen = "never"\n'); nap(3)
    sh(bus + "setsid dbus-monitor --session \"type='signal',interface='org.freedesktop.Notifications'\" > /tmp/wmtest/signals.log 2>&1 < /dev/null &"); nap(1)
    vm.move(*AWAY); nap(1); shot('1370-quiet')

    # the window of the card's program: on Home, minimised, so that a click must bring it back
    key('meta_l', '2'); nap(1.5)
    sh(ENV + " setsid python3 -u win.py SIXTY alone > sixty.log 2>&1 < /dev/null &"); nap(3)
    key('meta_l', 'm'); nap(1.5)
    key('meta_l', '1'); nap(1.5)
    check("the program's window is minimised, not active, on the other desktop", not state('sixty').get('active'), state('sixty'))

    # --- a pointer resting on a five second pop-up keeps it
    notify('Rest here', timeout=5000); nap(0.8)
    vm.move(*POINT); nap(0.5); shot('1371-pointer-on')
    nap(11); shot('1372-rested-11s')
    check("a pointer resting on a 5 s pop-up keeps it on the screen", box('1370-quiet', '1372-rested-11s')[2] > 300, box('1370-quiet', '1372-rested-11s'))
    vm.move(*AWAY); nap(0.3)
    nap(3.0); shot('1373-left-3s')
    check("leaving it, the full five seconds run again: still there 3 s later", box('1370-quiet', '1373-left-3s')[2] > 300, box('1370-quiet', '1373-left-3s'))
    nap(4.5); shot('1374-left-8s')
    check("and gone once they have run", box('1370-quiet', '1374-left-8s')[2] < 100, box('1370-quiet', '1374-left-8s'))

    # --- a finger held on a five second pop-up keeps it, and lifting it starts the full time again
    notify('Hold with a finger', timeout=5000); nap(0.8)
    finger('hold 1100 700'); nap(11); shot('1375-finger-held')
    check("a finger held on a 5 s pop-up keeps it", box('1370-quiet', '1375-finger-held')[2] > 300, box('1370-quiet', '1375-finger-held'))
    # the finger is lifted at once: `finger()` would wait 1.4 s before the next check
    sh("echo 'up' > /tmp/finger.fifo"); nap(2.0); park(); shot('1376-lifted-3s')
    check("lifted, the full time runs again: still there 3 s later", box('1370-quiet', '1376-lifted-3s')[2] > 300, box('1370-quiet', '1376-lifted-3s'))
    nap(4.5); shot('1377-lifted-8s')
    check("and gone after lifting", box('1370-quiet', '1377-lifted-8s')[2] < 100, box('1370-quiet', '1377-lifted-8s'))

    # --- a click on a card with no default action brings its window forward, and the card goes
    cid = notify('Open SIXTY', hints="{'desktop-entry': <'sixty'>}"); nap(1.5); park(); shot('1378-card')
    b = box('1370-quiet', '1378-card')
    check("the card is on the screen", b[2] > 300, b)
    click(b[0] + 120, b[1] + 18); nap(2.5); shot('1379-clicked')
    check("a click brings the window of its program forward: it is active", state('sixty').get('active') is True, state('sixty'))
    check("the card goes once its window is found", dismissed(cid), (cid, closed()[-300:]))

    # --- a card with a default action: the sender hears ActionInvoked (notify-send prints the key) and the window comes forward
    key('meta_l', 'm'); nap(1.5)
    key('meta_l', '1'); nap(1.5)
    sh(bus + "setsid notify-send -w -A default=Open -h string:desktop-entry:sixty 'Open again' words > /tmp/wmtest/chosen.log 2>&1 < /dev/null &"); nap(1.5)
    park(); shot('1380-default-card')
    b = box('1370-quiet', '1380-default-card')
    check("the card with a default action is on the screen", b[2] > 300, b)
    click(b[0] + 120, b[1] + 18); nap(2.5); shot('1381-default-clicked')
    check("ActionInvoked 'default' reached the sender", sh('cat /tmp/wmtest/chosen.log').strip() == 'default', sh('cat /tmp/wmtest/chosen.log'))
    check("the window of the program is active again", state('sixty').get('active') is True, state('sixty'))

    # --- a card whose program has no window: a click does nothing, the card stays
    # back to the empty first desktop, as the pictures are compared with the one taken there
    key('meta_l', 'm'); nap(1.5)
    key('meta_l', '1'); nap(1.5)
    nowhere = notify('No window for this', hints="{'desktop-entry': <'nowhere-app'>}"); nap(1.5); park(); shot('1382-nowhere')
    b = box('1370-quiet', '1382-nowhere')
    check("the card for a program without a window is on the screen", b[2] > 300, b)
    click(b[0] + 120, b[1] + 18); nap(2.5); park(); shot('1383-nowhere-clicked')
    check("a click on it dismisses nothing when no window is found", not dismissed(nowhere), closed()[-300:])
    check("and starts nothing: the card is still on the screen", box('1382-nowhere', '1383-nowhere-clicked')[2] < 100 and box('1370-quiet', '1383-nowhere-clicked')[2] > 300, box('1370-quiet', '1383-nowhere-clicked'))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    sh(f"pkill -f 'win[.]py SIXTY'; pkill -f 'dbus-monito[r] --session'; pkill -f 'notify-sen[d] -w'; rm -f {CONF} /tmp/wmtest/signals.log /tmp/wmtest/chosen.log; true")
    sh(user + 'systemctl --user start plasma-plasmashell.service')
