# session: start-zshell.sh
# env: ZOHARA_BACKLIGHT_DIR=/tmp/fakebl
# Quick settings, second round of the panel: the network page (a hidden network joined by name, a wrong password leaving
# nothing behind, Disconnect, Forget, a WireGuard connection on and off, a hotspot made with its password kept off command
# lines and logs), the Edit page (tiles hidden and moved by arrows, keys and drag, kept in the state folder), a bad state
# file ignored, and the stay-awake, battery saver and text size tiles. Wi-Fi is the pretend radios of test 43: one is a
# router that does not show its name, the other is this computer's.
# The controls are clicked where the shell says they are (its `quick:at name=x,y,w,h` line in the event log).
# NOT TESTED: real radios, a real VPN with a peer, whether the screen stays lit with stay awake (the compositor's own
# state file is read), a device that joins the hotspot.
import base64, os, secrets
from drive import HERE, ENV, vm
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
PASSWORD = secrets.token_hex(8)      # made anew each run, only for the pretend network
STATE = '$HOME/.local/state/zohara/quick-tiles.txt'
ctl = lambda c: (sh(f'echo "{c}" > /tmp/wmtest/ctl'), nap(2))
tiles = lambda: sh(f'cat {STATE} 2>/dev/null').split()
joined = lambda: sh('nmcli -t -f DEVICE,STATE,CONNECTION device | grep "^wlan1:"').strip()
profiles = lambda: sh('nmcli -t -f NAME connection show').split('\n')
active = lambda: sh('nmcli -t -f NAME connection show --active').split('\n')
held = lambda: sh(ENV + ' cat $XDG_RUNTIME_DIR/zohara-stay-awake-$WAYLAND_DISPLAY').strip()
def places():
    lines = [e for e in events() if e.startswith('quick:at ')]
    return {n: tuple(map(int, b.split(','))) for n, b in (w.split('=') for w in lines[-1].split()[1:])} if lines else {}
def press(name, wait=3):
    box = places().get(name)
    if box is None:
        check(f'the control {name} is on the panel', False, sorted(places()))
        return
    x, y, w, h = box
    vm.move(x + w // 2, y + h // 2); nap(0.4); button(True); nap(0.1); button(False); nap(wait)
def reopen():
    ctl('quick-settings'); ctl('quick-settings'); nap(4)
def leaks(secret, what):
    # the pattern goes in a file: on the command line of the check it would be found by the check itself
    sh('cat > /tmp/wmtest/secret', data=(secret + '\n').encode())
    return sh(f'{{ {what}; }} | grep -a -c -F -f /tmp/wmtest/secret || true').strip()
def watch_commands():
    # every command line there is, ten times a second, while something is done: a password on one is gone by the end
    sh('setsid sh -c "for i in \\$(seq 300); do ps -eo args; sleep 0.1; done > /tmp/wmtest/args" > /dev/null 2>&1 < /dev/null &')
ARGS = 'grep -v wpa_supplicant /tmp/wmtest/args'

try:
    sh('sudo pkill -f "[w]pa_supplicant -B -i wlan0"; sudo pkill -f "[d]nsmasq --port=0"; sudo modprobe mac80211_hwsim radios=2; sleep 2; '
       'sudo nmcli device set wlan0 managed no; sudo nmcli radio wifi on; '
       'for n in $(nmcli -t -f NAME connection show | grep -E "^(ZoharaHidden|Zohara hotspot|testvpn)"); do sudo nmcli connection delete "$n"; done')
    sh('cat > /tmp/ap.conf', data=f'network={{\nssid="ZoharaHidden"\nignore_broadcast_ssid=1\nmode=2\nfrequency=2412\nkey_mgmt=WPA-PSK\nproto=RSN\npairwise=CCMP\npsk="{PASSWORD}"\n}}\n'.encode())
    sh('sudo wpa_supplicant -B -i wlan0 -c /tmp/ap.conf; sudo ip addr replace 10.99.0.1/24 dev wlan0; '
       'sudo dnsmasq --port=0 -i wlan0 --bind-interfaces -F 10.99.0.10,10.99.0.50 --dhcp-option=3; sleep 3')
    key_text = base64.b64encode(os.urandom(32)).decode()      # a throwaway WireGuard key, for this run
    sh(f'sudo nmcli connection add type wireguard ifname wgtest con-name testvpn autoconnect no ipv4.method disabled ipv6.method disabled wireguard.private-key "{key_text}"')

    # a state file that is not a list of tiles is ignored: the default panel is drawn
    sh('mkdir -p $HOME/.local/state/zohara && printf "\\000\\377junk\\n;;;\\n-\\n" > ' + STATE)
    ctl('quick-settings'); nap(4); shot('1150-bad-file')
    check("a bad tile file gives the default tiles", 'qs-tile-wifi' in places() and 'qs-tile-stay-awake' not in places(), sorted(places()))
    sh('rm -f ' + STATE)
    reopen()
    check("the file is not written until the person changes a tile", sh(f'test -e {STATE} && echo yes || echo no').strip() == 'no')

    # the network page: a hidden network by name, first with a wrong password
    press('qs-net', wait=4); shot('1151-network')
    press('qs-hidden-name', wait=1); typ('ZoharaHidden'); press('qs-hidden-password', wait=1); typ('wrongpassword')
    press('qs-hidden-join', wait=30); shot('1152-wrong')
    check("a wrong password does not join", 'ZoharaHidden' not in joined(), joined())
    check("and leaves no connection behind", 'ZoharaHidden' not in profiles(), profiles())
    reopen(); press('qs-net', wait=4)
    press('qs-hidden-name', wait=1); typ('ZoharaHidden'); press('qs-hidden-password', wait=1); typ(PASSWORD)
    watch_commands()
    press('qs-hidden-join', wait=25); shot('1153-joined')
    check("the hidden network is joined with its password", joined() == 'wlan1:connected:ZoharaHidden', joined())
    check("its password is on no command line while it is joined", leaks(PASSWORD, ARGS) == '0')

    reopen(); press('qs-net', wait=4); shot('1154-in-use')
    press('qs-net-disconnect', wait=8)
    check("Disconnect leaves the network", 'ZoharaHidden' not in joined(), joined())
    check("and keeps the connection", 'ZoharaHidden' in profiles(), profiles())
    sh('sudo nmcli --wait 20 connection up id ZoharaHidden'); nap(3)
    reopen(); press('qs-net', wait=4)
    press('qs-net-forget'); shot('1155-forget')
    check("Forget asks first", 'ZoharaHidden' in profiles(), profiles())
    press('qs-net-forget-yes', wait=8)
    check("and then the connection is gone", 'ZoharaHidden' not in profiles(), profiles())

    press('qs-vpn-0', wait=8)
    check("the VPN switch turns the connection on", 'testvpn' in active(), active())
    press('qs-vpn-0', wait=8)
    check("and off again", 'testvpn' not in active(), active())

    watch_commands()
    press('qs-hotspot-make', wait=20); shot('1156-hotspot')
    check("Make and turn on brings the hotspot up", 'Zohara hotspot' in active(), (profiles(), active()))
    check("and it is not listed as a network to leave or forget", 'qs-net-forget' not in places(), sorted(places()))
    secret = sh('nmcli -e no -s -g 802-11-wireless-security.psk connection show id "Zohara hotspot"').strip()
    check("it keeps a password of 8 to 63 characters", 8 <= len(secret) <= 63, len(secret))
    press('qs-hotspot-show'); shot('1157-password-shown')
    if secret:
        check("the password was on no command line while the hotspot was made", leaks(secret, ARGS) == '0')
        check("and is on none now", leaks(secret, 'ps -eo args') == '0')
        check("and in no log", leaks(secret, 'cat /tmp/wmtest/shell.log /tmp/wmtest/events.log; sudo journalctl -b --no-pager') == '0')
    press('qs-hotspot-switch', wait=10)
    check("the switch turns the hotspot off", 'Zohara hotspot' not in active(), active())

    # the Edit page: a tick hides a tile, the arrows, Alt+Down and a drag move one
    press('qs-back'); press('qs-edit'); shot('1158-edit')
    press('qs-check-quiet')
    check("unticking Quiet is kept in the state folder", '-quiet' in tiles(), tiles())
    press('qs-down-wifi')
    check("the down arrow moves Wi-Fi after Bluetooth", tiles()[:2] == ['bluetooth', 'wifi'], tiles())
    key('alt', 'down'); nap(3)
    check("Alt+Down moves the focused row once more", tiles()[:3] == ['bluetooth', 'power', 'wifi'], tiles())
    here, there = places().get('qs-check-night-light'), places().get('qs-check-bluetooth')
    if here and there:
        drag(here[0] + here[2] // 2, here[1] + here[3] // 2, there[0] + there[2] // 2, there[1] + there[3] // 2); nap(3)
    check("a row dragged onto the first one takes its place", tiles()[:1] == ['night-light'], tiles())
    press('qs-back'); shot('1159-changed')
    check("the hidden tile is off the panel", 'qs-tile-quiet' not in places(), sorted(places()))

    # the tiles that are hidden at the start
    sh('printf "wifi\\nbluetooth\\npower\\nquiet\\nairplane\\nnight-light\\nstay-awake\\nbattery-saver\\ntext-size\\n" > ' + STATE)
    reopen(); shot('1160-tiles')
    check("stay awake is off at first", held() == 'off', held())
    press('qs-tile-stay-awake')
    check("the stay-awake tile holds the screens on", held() == 'on', held())
    press('qs-tile-stay-awake')
    check("and again lets them go", held() == 'off', held())
    press('qs-tile-battery-saver')
    check("battery saver sets the power mode to power-saver", sh('powerprofilesctl get').strip() == 'power-saver', sh('powerprofilesctl get'))
    press('qs-tile-battery-saver')
    check("and back to balanced", sh('powerprofilesctl get').strip() == 'balanced', sh('powerprofilesctl get'))
    press('qs-tile-text-size', wait=4)
    size = sh('cat $HOME/.local/state/zohara/text-size.toml 2>/dev/null')
    check("the text size tile steps to 125 percent", '1.25' in size, size)
    # a shell that stops holds the screens on no longer
    press('qs-tile-stay-awake'); was = held()
    sh('pkill -x zohara-shell'); nap(4)
    check("stopping the shell lets the screens go", was == 'on' and held() == 'off', (was, held()))

    errs = sh("grep -i -E 'panic|CRITICAL' /tmp/wmtest/shell.log; sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    sh('rm -f ' + STATE + ' /tmp/wmtest/secret /tmp/wmtest/args $HOME/.local/state/zohara/text-size.toml; powerprofilesctl set balanced 2>/dev/null; '
       'for n in ZoharaHidden "Zohara hotspot" testvpn; do sudo nmcli connection delete id "$n" 2>/dev/null; done; '
       'sudo pkill -f "[w]pa_supplicant -B -i wlan0"; sudo pkill -f "[d]nsmasq --port=0"; sudo modprobe -r mac80211_hwsim')
