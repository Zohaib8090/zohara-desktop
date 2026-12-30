# session: start-zshell.sh
# env: ZOHARA_BACKLIGHT_DIR=/tmp/fakebl
# env: ZOHARA_POWER_SUPPLY_DIR=/tmp/fakebat
# The taskbar's status button shows network, sound and battery; its panel opens the Wi-Fi page, switches the power mode, moves the
# sliders and joins a secured Wi-Fi network after asking for the password. The network is made of the VM's two pretend
# radios: one is the router, the other joins it.
import os, re, secrets
from drive import HERE, ENV, vm
events = lambda: sh('cat /tmp/wmtest/events.log').split('\n')
RT = 'export XDG_RUNTIME_DIR=/run/user/1000; '
PASSWORD = secrets.token_hex(8)      # made anew each run, only for the pretend network
ctl = lambda c: (sh(f'echo "{c}" > /tmp/wmtest/ctl'), nap(2))
volume = lambda: sh(RT + 'wpctl get-volume @DEFAULT_AUDIO_SINK@ 2>/dev/null').strip()
joined = lambda: sh('nmcli -t -f DEVICE,STATE,CONNECTION device | grep "^wlan1:"').strip()

# the router: a second radio that the network manager leaves alone, with its own access point and address server
sh('sudo pkill -f "[w]pa_supplicant -B -i wlan0"; sudo pkill -f "[d]nsmasq --port=0"; sudo modprobe mac80211_hwsim radios=2; sleep 2; '
   'sudo nmcli device set wlan0 managed no; sudo nmcli radio wifi on; '
   'for n in $(nmcli -t -f NAME connection show | grep -E "^(router|ZoharaTest)"); do sudo nmcli connection delete "$n"; done')
sh('cat > /tmp/ap.conf', f'network={{\nssid="ZoharaTest"\nmode=2\nfrequency=2412\nkey_mgmt=WPA-PSK\nproto=RSN\npairwise=CCMP\npsk="{PASSWORD}"\n}}\n'.encode())
sh('sudo wpa_supplicant -B -i wlan0 -c /tmp/ap.conf; sudo ip addr replace 10.99.0.1/24 dev wlan0; '
   'sudo dnsmasq --port=0 -i wlan0 --bind-interfaces -F 10.99.0.10,10.99.0.50 --dhcp-option=3; sleep 3; sudo nmcli device wifi rescan')
sh('mkdir -p /tmp/fakebl/panel /tmp/fakebat/BAT0 && echo 1000 > /tmp/fakebl/panel/max_brightness && echo 500 > /tmp/fakebl/panel/brightness && '
   'echo Battery > /tmp/fakebat/BAT0/type && echo 73 > /tmp/fakebat/BAT0/capacity && echo Discharging > /tmp/fakebat/BAT0/status')
sh(RT + 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0; wpctl set-volume @DEFAULT_AUDIO_SINK@ 40%')
base = open(os.path.join(HERE, 'guest', 'session.toml')).read()
with_status = base.replace('[[bar.part]]\ntype = "clock"', '[[bar.part]]\ntype = "quick-settings"\n\n[[bar.part]]\ntype = "clock"')
sh('cat > /tmp/wmtest/conf/desktop.toml', with_status.encode()); nap(5)
shot('430-bar')
check("the preset with the status button is taken", any(e.startswith('preset:reloaded') for e in events()), events()[-5:])
wait_for(lambda: 'ZoharaTest' in sh('nmcli -t -f SSID device wifi list ifname wlan1 --rescan yes'), 40, 3)
ctl('quick-settings'); nap(5); shot('431-panel')
check("the panel opens and is filled", 'quick:drawn' in events(), (events()[-5:], sh('tail -5 /tmp/wmtest/shell.log')))

# the Wi-Fi controls are clicked where the shell says they are (`quick:at name=x,y,w,h` in the event log)
def places():
    lines = [e for e in events() if e.startswith('quick:at ')]
    return {n: tuple(map(int, b.split(','))) for n, b in (w.split('=') for w in lines[-1].split()[1:])} if lines else {}
def press(name, wait=3):
    box = places().get(name)
    if box is None:
        check(f'the control {name} is on the panel', False, sorted(places()))
        return
    x, y, w, h = box
    vm.move(x + w // 2, y + h // 2); nap(0.4); click(x + w // 2, y + h // 2); nap(wait)
# the pretend network's row on the Wi-Fi page: the first one that is not a switch or a button of the page
row = lambda: next((n for n in sorted(places()) if n.startswith('qs-net-row')), 'qs-net-row-0')
check("the main page names no network", not any(n.startswith('qs-net-row') for n in places()), sorted(places()))
connections = lambda: sh('nmcli -t -f NAME connection show').split('\n')
check("the network is not joined", joined() in ('wlan1:disconnected:',), joined())
def wifi_page():
    ctl('quick-settings'); ctl('quick-settings'); nap(4)
    press('qs-tile-wifi', 6)
press('qs-tile-wifi', 6); shot('432-wifi-page')
check("the Wi-Fi button opens the page that lists the networks", any(n.startswith('qs-join-') for n in places()) and 'qs-wifi-switch' in places(), sorted(places()))
join = lambda: press(next((n for n in sorted(places()) if n.startswith('qs-join-')), 'qs-join-0'))
join(); shot('432-password')
check("a new secured network asks for its password", 'quick:password' in events(), events()[-4:])
typ('wrongpassword'); key('ret'); nap(30); shot('433-wrong')
check("a wrong password does not join", 'ZoharaTest' not in joined(), joined())
check("and leaves nothing behind that would be tried again", 'ZoharaTest' not in connections(), connections())
wifi_page()
join(); typ(PASSWORD); key('ret'); nap(20); shot('434-joined')
check("the right password joins", joined() == 'wlan1:connected:ZoharaTest', joined())
check("the password is on no command line", PASSWORD not in sh('sudo journalctl --no-pager _COMM=sudo -n 0; ps -eo args | grep -v wpa_supplicant | grep -v grep'), 'seen in ps')

# an earlier test's low battery may have left the battery saver on, with no charger to switch it off
sh('powerprofilesctl set balanced'); nap(1)
ctl('quick-settings'); ctl('quick-settings'); nap(4)
press('qs-tile-power')
check("the power mode button changes the mode", sh('powerprofilesctl get').strip() == 'power-saver', sh('powerprofilesctl get'))
press('qs-tile-power')
check("and again brings it back", sh('powerprofilesctl get').strip() == 'balanced', sh('powerprofilesctl get'))
def at(name, fx=0.5):
    x, y, w, h = places().get(name, (0, 0, 0, 0))
    check(f'the control {name} is on the panel', w > 0, sorted(places()))
    click(x + int(w * fx), y + h // 2); nap(2)
at('qs-volume', 0.8); shot('435-volume')
got = volume()
check("the volume slider sets the volume", re.match(r'Volume: 0\.[6-9]', got), got)
press('qs-mute')
check("the speaker button mutes", '[MUTED]' in volume(), volume())
press('qs-mute')
check("and unmutes", '[MUTED]' not in volume(), volume())
at('qs-brightness', 0.2)
lit = int(sh('cat /tmp/fakebl/panel/brightness').strip())
# 10 to 30% on the slider, on the even curve (D126)
check("the brightness slider sets the light", 19 <= lit <= 101, lit)
click(300, 600); nap(1)
check("a click outside closes the panel", events().count('quick:closed') >= 2, events()[-5:])
closed = events().count('quick:closed')
click(1105, 775); nap(5); shot('436-by-button')
check("the status button opens it", events()[-5:].count('quick:drawn') >= 1, events()[-5:])
key('esc'); nap(1)
check("Escape closes it", events().count('quick:closed') == closed + 1, events()[-5:])
def mark(name):
    # a point of the tile's own colour, above its icon
    x, y, w, h = places().get(name, (0, 0, 20, 20))
    return (x + 8, y + 8)
def lit(shot_name):
    return pixel(shot_name, *mark('qs-tile-airplane')) != pixel(shot_name, *mark('qs-tile-night-light'))
ctl('quick-settings'); nap(4); press('qs-tile-wifi', 6); press('qs-wifi-switch', 6); shot('437-wifi-off')
check("the switch on the Wi-Fi page switches Wi-Fi off", sh('nmcli radio wifi').strip() == 'disabled', sh('nmcli radio wifi'))
press('qs-back', 4); shot('437-wifi-off-main')
check("switching Wi-Fi off does not light the airplane button", not lit('437-wifi-off-main'), places())
press('qs-tile-wifi', 6); press('qs-wifi-switch', 6); shot('438-wifi-on')
check("and on again", sh('nmcli radio wifi').strip() == 'enabled', sh('nmcli radio wifi'))
# airplane mode: the Wi-Fi goes off and the button is lit; again, and Wi-Fi comes back
key('esc'); nap(8); ctl('quick-settings'); nap(6); shot('438-before-airplane'); press('qs-tile-airplane', 6); shot('438-airplane')
check("the airplane button switches the radios off", sh('nmcli radio wifi').strip() == 'disabled', sh('nmcli radio wifi'))
check("and is lit", lit('438-airplane'), places())
press('qs-tile-airplane', 6)
check("again, and Wi-Fi is back", sh('nmcli radio wifi').strip() == 'enabled', sh('nmcli radio wifi'))
key('esc'); vm.move(600, 300); nap(1); shot('439-before-calendar')
click(1240, 775); nap(2); shot('440-calendar')
check("a click on the clock shows the month", pixel('439-before-calendar', 1150, 640) != pixel('440-calendar', 1150, 640), pixel('440-calendar', 1150, 640))
click(300, 600); nap(2); shot('441-calendar-gone')
check("a click elsewhere closes it", pixel('439-before-calendar', 1150, 640) == pixel('441-calendar-gone', 1150, 640), pixel('441-calendar-gone', 1150, 640))
# do not disturb: with it on a notification makes no pop-up, with it off it does
quiet_file = '/home/tester/.local/state/zohara/do-not-disturb'
send = lambda title: sh(ENV + f' gdbus call --session --dest org.freedesktop.Notifications --object-path /org/freedesktop/Notifications --method org.freedesktop.Notifications.Notify t 0 "" "{title}" body [] {{}} 20000')
popped = lambda: sum(e.startswith('notifications:popup') for e in events())
key('esc'); ctl('quick-settings'); nap(5); press('qs-tile-quiet', 4); shot('442-quiet-on')
check("the Quiet button switches do not disturb on", sh(f'ls {quiet_file} 2>/dev/null').strip() == quiet_file, events()[-5:])
press('qs-tile-quiet', 4)
check("and off again", sh(f'ls {quiet_file} 2>/dev/null').strip() == '', events()[-5:])
key('esc')
# a second sound output appears as a button, and choosing it moves the sound there
for name in ('first', 'second'):
    sh(RT + f'pactl load-module module-null-sink sink_name={name} sink_properties=device.description={name}Output')
nap(2); sh(RT + 'pactl set-default-sink second')
first = sh(RT + 'pactl get-default-sink').strip()
ctl('quick-settings'); nap(5); shot('443-outputs')
# the two buttons stand between the volume and the brightness sliders
# the output that is not in use: of the two made here, one of them is
other = next((n for n in sorted(places()) if n.startswith('qs-out-') and n != 'qs-out-0'), 'qs-out-1')
press('qs-out-0', 4); was = sh(RT + 'pactl get-default-sink').strip()
press(other, 4); shot('444-chosen')
check("choosing an output switches the sound to it", sh(RT + 'pactl get-default-sink').strip() != was, (was, sh(RT + 'pactl list short sinks')))
sh(RT + 'pactl unload-module module-null-sink')
key('esc')
errs = sh("grep -i -E 'panic|CRITICAL' /tmp/wmtest/shell.log"); check("no panic", errs.strip() == '', errs)
sh('sudo pkill -f "[w]pa_supplicant -B -i wlan0"; sudo pkill -f "[d]nsmasq --port=0"; sudo nmcli connection delete ZoharaTest; sudo modprobe -r mac80211_hwsim')
