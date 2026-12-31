# session: start-zshell.sh
# env: ZOHARA_LEDS_DIR=/tmp/fakeleds
# env: ZOHARA_BACKLIGHT_DIR=/tmp/nobacklight
# Quick settings, second round, with stand-ins from guest/fake-devices.py: a Bluetooth adapter with two paired devices and
# one that is not, a music player, a microphone that records, and a keyboard light folder. The controls are clicked and
# what reaches the stand-ins is read from their logs. The panel grows upwards, so its lower rows are at fixed places.
# Not checked: real Bluetooth, a real player, and the keyboard light's writes (they go through logind to a real light).
import os
from drive import HERE, ENV, vm
RT = 'export XDG_RUNTIME_DIR=/run/user/1000; '
events = lambda: sh('cat /tmp/wmtest/events.log').split('\n')
journal = lambda what: int(sh(f"sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -c '{what}' || true").strip() or 0)
bluez = lambda: sh('cat /tmp/fake-bluez.log')
player = lambda: sh('cat /tmp/fake-player.log')
mic = lambda: sh(RT + 'wpctl get-volume @DEFAULT_AUDIO_SOURCE@').strip()
def ask(words):
    code = ("import os,socket,sys; s=socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM); "
            "s.sendto(sys.argv[1].encode(), os.environ['XDG_RUNTIME_DIR']+'/zohara-control-'+os.environ['WAYLAND_DISPLAY'])")
    sh(ENV + f' python3 -c "{code}" \'{words}\''); nap(2)
def click(x, y, wait=2):
    vm.move(x, y); nap(0.4); button(True); nap(0.1); button(False); nap(wait)
def press(name, wait=4):
    lines = [e for e in events() if e.startswith('quick:at ')]
    places = dict(w.split('=') for w in lines[-1].split()[1:]) if lines else {}
    if name not in places:
        check(f'the control {name} is on the panel', False, sorted(places))
        return
    x, y, w, h = map(int, places[name].split(','))
    click(x + w // 2, y + h // 2, wait)
source = sh(RT + 'pactl get-default-source').strip()
# A folder with a light that says nothing: no brightness slider, neither the backlight's nor (the VM has no backlight)
# the software one, so the rows stand where the clicks expect them.
sh('mkdir -p /tmp/nobacklight/none')
try:
    sh('mkdir -p /tmp/fakeleds/asus::kbd_backlight && echo 1 > /tmp/fakeleds/asus::kbd_backlight/brightness && echo 3 > /tmp/fakeleds/asus::kbd_backlight/max_brightness')
    # the real service starts by itself when an adapter appears, and would take the name
    sh('sudo systemctl mask --runtime --now bluetooth.service 2>&1; sudo modprobe hci_vhci; '
       'sudo setsid python3 /tmp/wmtest/fake-devices.py bluez /tmp/fake-bluez.log > /tmp/fake-bluez.err 2>&1 < /dev/null &')
    sh(ENV + ' setsid python3 /tmp/wmtest/fake-devices.py player /tmp/fake-player.log > /tmp/fake-player.err 2>&1 < /dev/null &')
    sh(RT + 'pactl unload-module module-null-sink 2>/dev/null; pactl load-module module-null-sink media.class=Audio/Source/Virtual sink_name=testmic; pactl set-default-source testmic; sleep 1; '
       'wpctl set-volume @DEFAULT_AUDIO_SOURCE@ 100%')
    sh(RT + 'setsid pw-record /tmp/rec.wav > /tmp/rec.err 2>&1 < /dev/null &')
    nap(3)
    ready = sh('busctl --no-pager tree org.bluez | grep -c dev_').strip()
    check("the stand-ins are there", ready == '3', (ready, sh('cat /tmp/fake-bluez.err /tmp/fake-player.err /tmp/rec.err')))

    before = journal('a request was not understood')
    ask('screenshot-area now')
    check("a screenshot request with a word too many is refused", journal('a request was not understood') == before + 1)

    key('meta_l', 'a'); nap(4); shot('860-quick-panel')
    check("Super+A draws the panel", 'quick:drawn' in events(), events()[-5:])
    # pw-record runs: the line "Microphone: pw-record" stands under the player and moves it and the tiles up by 29
    click(1102, 463)
    check("the pause button reaches the player", 'PlayPause' in player(), player())
    click(1146, 463)
    check("and so does next", 'Next ()' in player(), player())
    click(1173, 423)
    seeks = [l for l in player().split('\n') if 'SetPosition' in l]
    place = int(seeks[-1].split(',')[-1].strip(' )')) / 1e6 if seeks else 0
    check("a click on the seek bar seeks in this track", 160 < place < 200 and '/test/track/1' in seeks[-1], (place, seeks[-2:]))
    click(1090, 580)
    check("the microphone slider moves the microphone", mic() != 'Volume: 1.00' and '0.' in mic(), mic())
    shot('861-moved')

    press('qs-tile-bluetooth'); shot('862-bluetooth')
    # the page: a header with the switch, one row for each paired device, then the devices nearby
    press('qs-bt-connect-0')
    check("Disconnect reaches the headset", 'dev_AA_00_00_00_00_01 Disconnect' in bluez(), bluez())
    press('qs-bt-connect-1')
    check("Connect reaches the other one", 'dev_BB_00_00_00_00_01 Connect' in bluez(), bluez())
    press('qs-bt-switch')
    check("the switch turns Bluetooth off", 'hci0 Powered=False' in bluez(), bluez())
    shot('863-bluetooth-off')
    key('esc'); nap(2)

    pictures = lambda: sh('ls ~/Pictures/Screenshots 2>/dev/null | wc -l').strip()
    had = pictures()
    key('meta_l', 'a'); nap(4)
    click(1195, 711, 3); shot('864-pick')
    check("the camera button closes the panel", 'quick:closed' in events()[-3:], events()[-4:])
    vm.move(300, 200); nap(0.3); button(True); nap(0.2); vm.move(400, 260); nap(0.2); vm.move(500, 320); nap(0.3); button(False); nap(1); key('ret'); nap(3)
    check("and an area drawn after it becomes a picture", int(pictures()) == int(had) + 1, (had, pictures()))
    errs = sh("grep -i -E 'panic|CRITICAL' /tmp/wmtest/shell.log; sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    sh('sudo pkill -f "[f]ake-devices.py"; pkill -x pw-record; rm -rf /tmp/fakeleds /tmp/rec.wav; sudo systemctl unmask --runtime bluetooth.service 2>&1')
    sh(RT + f'pactl unload-module module-null-sink; pactl set-default-source {source}')
