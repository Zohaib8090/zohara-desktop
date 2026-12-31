# session: start-zshell.sh
# env: ZOHARA_BACKLIGHT_DIR=/tmp/nobacklight
# Bluetooth pairing in quick settings, with a pretend org.bluez (guest/fake-devices.py bluez, which logs to
# /tmp/fake-bluez.log). The Bluetooth page starts discovery and registers the agent by itself; the speaker is found only while the page
# is open. Stranger asks for a number to compare (Yes), Kitchen speaker asks for a PIN that is typed (its digits must not
# reach the shell's log). A question that the person did not start from the page is refused. Cancel on the card stops
# discovery and takes the agent away. Forget asks first, and only Forget removes the device.
# The controls are clicked where the shell says they are (its `quick:at` line).
from drive import HERE, ENV, vm
import os
RT = 'export XDG_RUNTIME_DIR=/run/user/1000; '
bluez = lambda: sh('cat /tmp/fake-bluez.log')
shell_log = lambda: sh('cat /tmp/wmtest/shell.log')
# the quick panel's card is right-aligned; rows below are those of test 86
TILE_BLUETOOTH = (995, 514)
def click(x, y, wait=2):
    vm.move(x, y); nap(0.4); button(True); nap(0.1); button(False); nap(wait)
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
def places():
    lines = [e for e in events() if e.startswith('quick:at ')]
    return {n: tuple(map(int, b.split(','))) for n, b in (w.split('=') for w in lines[-1].split()[1:])} if lines else {}
def press(name, wait=2):
    box = places().get(name)
    if box is None:
        check(f'the control {name} is on the panel', False, sorted(places()))
        return
    x, y, w, h = box
    click(x + w // 2, y + h // 2, wait)
# the last of the devices nearby: Stranger at first (a number), then Kitchen speaker (a PIN)
def pair_last(wait):
    rows = sorted(n for n in places() if n.startswith('qs-bt-pair-'))
    press(rows[-1] if rows else 'qs-bt-pair-0', wait)
def ask(line):
    sh(f'echo "{line}" >> /tmp/fake-bluez.cmd'); nap(2)
# A folder with a light that says nothing: no brightness slider, neither the backlight's nor (the VM has no backlight)
# the software one, so the rows stand where the clicks expect them.
sh('mkdir -p /tmp/nobacklight/none')
# And no pretend Wi-Fi card left by a Wi-Fi test: its tile would move the Bluetooth one.
sh('sudo modprobe -r mac80211_hwsim')
try:
    sh('sudo systemctl mask --runtime --now bluetooth.service 2>&1; sudo modprobe hci_vhci; '
       'sudo setsid python3 /tmp/wmtest/fake-devices.py bluez /tmp/fake-bluez.log > /tmp/fake-bluez.err 2>&1 < /dev/null &')
    nap(3)
    ready = sh('busctl --no-pager tree org.bluez | grep -c dev_').strip()
    check("the stand-in service is there", ready == '3', (ready, sh('cat /tmp/fake-bluez.err')))

    key('meta_l', 'a'); nap(4); shot('100-panel')
    click(*TILE_BLUETOOTH, wait=4); shot('100-bluetooth')
    shot('100-nearby')
    check("devices nearby are offered without being asked for", any(n.startswith('qs-bt-pair-') for n in places()), sorted(places()))
    check("the search starts with the page", 'StartDiscovery' in bluez() and 'agent registered' in bluez(), bluez())

    ask('ask CC confirm')
    check("an agent question nobody started is refused", 'unsolicited CC confirm refused' in bluez() and
          'Rejected' in bluez(), bluez())

    pair_last(4); shot('100-compare')
    press('qs-bt-yes', 4)
    check("the number is confirmed and the device trusted and connected",
          'agent RequestConfirmation answered' in bluez() and 'Trusted=True' in bluez() and 'Connect ()' in bluez(), bluez())
    shot('100-paired')

    key('esc'); nap(2)
    check("closing the card stops the search and takes the agent away",
          'StopDiscovery' in bluez() and 'agent unregistered' in bluez(), bluez())

    key('meta_l', 'a'); nap(4)
    click(*TILE_BLUETOOTH, wait=4)
    stops = bluez().count('StopDiscovery')
    press('qs-back', 3)
    check("going back stops the search too", bluez().count('StopDiscovery') == stops + 1, bluez())
    key('esc'); nap(2)

    # a PIN: the digits are typed here, and must not reach the log
    key('meta_l', 'a'); nap(4)
    click(*TILE_BLUETOOTH, wait=4)
    pair_last(3); shot('100-pin')
    typ('1234'); key('ret'); nap(4)
    check("the PIN is handed to the device", 'agent RequestPinCode answered' in bluez(), bluez())
    key('esc'); nap(2)

    key('meta_l', 'a'); nap(4)
    click(*TILE_BLUETOOTH, wait=4)
    press('qs-bt-forget-2', 3); shot('100-forget-question')
    check("Forget asks first", 'RemoveDevice' not in bluez(), bluez())
    press('qs-bt-forget-yes', 3)
    check("and only then the device is removed", 'RemoveDevice' in bluez(), bluez())

    # the device takes back its question while it is open (Agent1.Cancel, no arguments), then BlueZ releases the agent
    key('esc'); nap(2)
    pid = sh('pgrep -x zohara-shell').strip()
    ask('unpair EE')
    key('meta_l', 'a'); nap(4)
    click(*TILE_BLUETOOTH, wait=4)
    pair_last(3); shot('100-cancel-question')
    ask('cancel'); shot('100-cancelled')
    check("the shell answers the device's Cancel", 'agent Cancel answered' in bluez(), bluez())
    check("and the open question is refused", 'agent RequestPinCode refused' in bluez(), bluez())
    ask('release')
    check("and Release", 'agent Release answered' in bluez(), bluez())
    check("the shell still runs", pid != '' and sh('pgrep -x zohara-shell').strip() == pid, (pid, shell_log()))
    key('esc'); nap(2)

    errs = sh("grep -i -E 'panic|CRITICAL' /tmp/wmtest/shell.log; sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3")
    check("no panic", errs.strip() == '', errs)
    check("no PIN reaches the shell's log", '1234' not in shell_log(), 'the PIN digits were logged')
finally:
    sh('sudo pkill -f "[f]ake-devices.py"; rm -f /tmp/fake-bluez.cmd; sudo systemctl unmask --runtime bluetooth.service 2>&1')
