# session: start-zshell.sh
# Quick settings (D127): volume above 100% only when allowed, and the network page's details.
# 1. With the switch off many volume-up keys stop at 1.00. The switch on the sound page is clicked where the shell says
#    it is: the keys then reach 1.50 and stop there. Switching off brings the volume back to 1.00.
# 2. Wi-Fi is the pretend radios of test 43 and 115 (wlan0 a router, wlan1 this computer's): joined, the network page's
#    logged details are compared with what nmcli says of the address and the channel.
# Run in the VM: NOT RUN. Pictures 1530 and 1531.
# NOT TESTED: distortion on real speakers, real Wi-Fi rates and bands, "No internet" and "Sign-in page needed" (only the
# words' unit test), the warning's look (only pictures are saved).
import secrets

events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
RT = 'export XDG_RUNTIME_DIR=/run/user/1000; '
BOOST = '$HOME/.local/state/zohara/volume-boost'
PASSWORD = secrets.token_hex(8)      # made anew each run, only for the pretend network
volume = lambda: sh(RT + 'wpctl get-volume @DEFAULT_AUDIO_SINK@ 2>/dev/null').strip()
ctl = lambda c: (sh(f'echo "{c}" > /tmp/wmtest/ctl'), nap(2))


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


def keys(name, times):
    sh('sudo python3 /tmp/wmtest/hotkey.py ' + ' '.join([name] * times)); nap(3)


try:
    sh(f'rm -f {BOOST}')
    sh(RT + 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0; wpctl set-volume @DEFAULT_AUDIO_SINK@ 80%')
    nap(3)
    keys('volumeup', 8)
    check("with the switch off the keys stop at 100%", volume() == 'Volume: 1.00', volume())

    ctl('quick-settings'); nap(3)
    press('qs-chevron', wait=4)
    press('qs-volume-boost', wait=3)
    check("the switch allows more", sh(f'test -e {BOOST} && echo yes || echo no').strip() == 'yes')
    ctl('quick-settings')
    keys('volumeup', 14)
    check("the keys reach 150% and stop", volume() == 'Volume: 1.50', volume())
    check("the card is told the value", any(e.startswith('osd volume 150 ') for e in events()), events()[-6:])
    ctl('quick-settings'); nap(3); shot('1530-loud')
    press('qs-chevron', wait=4)
    press('qs-volume-boost', wait=4)
    check("switching it off brings the volume back to 100%", volume() == 'Volume: 1.00', volume())
    ctl('quick-settings')

    sh('sudo pkill -f "[w]pa_supplicant -B -i wlan0"; sudo pkill -f "[d]nsmasq --port=0"; sudo modprobe mac80211_hwsim radios=2; sleep 2; '
       'sudo nmcli device set wlan0 managed no; sudo nmcli radio wifi on; sudo nmcli connection delete ZoharaDetail; true')
    sh('cat > /tmp/ap.conf', data=f'network={{\nssid="ZoharaDetail"\nmode=2\nfrequency=2412\nkey_mgmt=WPA-PSK\nproto=RSN\npairwise=CCMP\npsk="{PASSWORD}"\n}}\n'.encode())
    sh('sudo wpa_supplicant -B -i wlan0 -c /tmp/ap.conf; sudo ip addr replace 10.99.0.1/24 dev wlan0; '
       'sudo dnsmasq --port=0 -i wlan0 --bind-interfaces -F 10.99.0.10,10.99.0.50 --dhcp-option=3,10.99.0.1; sleep 5')
    # radios just loaded take a while to hear each other (as test 43 waits)
    wait_for(lambda: 'ZoharaDetail' in sh('nmcli -t -f SSID device wifi list ifname wlan1 --rescan yes'), 40, 3)
    # the password goes by standard input, not on a command line
    sh('sudo nmcli --ask device wifi connect ZoharaDetail ifname wlan1', data=(PASSWORD + '\n').encode())
    address = lambda: sh('nmcli -g IP4.ADDRESS device show wlan1').strip()
    check("the pretend network is joined", wait_for(lambda: address().startswith('10.99.0.'), 30), address())
    ctl('quick-settings'); nap(3)
    press('qs-net', wait=8); shot('1531-network')
    told = lambda: next((e for e in reversed(events()) if e.startswith('quick:net-details ')), '')
    check("the page names the address nmcli has", wait_for(lambda: f'IP address {address()}' in told(), 10), (told(), address()))
    check("and the band and channel", '2.4 GHz, channel 1' in told(), told())
    check("and the security and signal", 'Security: WPA2' in told() and 'Signal ' in told(), told())
    check("the password is in no log", PASSWORD not in sh('cat /tmp/wmtest/events.log /tmp/wmtest/shell.log'))

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    sh(f'rm -f {BOOST} /tmp/ap.conf; sudo nmcli connection delete ZoharaDetail; sudo pkill -f "[w]pa_supplicant -B -i wlan0"; '
       'sudo pkill -f "[d]nsmasq --port=0"; sudo modprobe -r mac80211_hwsim; true')
    sh(RT + 'wpctl set-volume @DEFAULT_AUDIO_SINK@ 50%')
