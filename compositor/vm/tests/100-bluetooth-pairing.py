# session: start-zshell.sh
# env: ZOHARA_BACKLIGHT_DIR=/tmp/nobacklight
# Bluetooth pairing in quick settings, with a pretend org.bluez (guest/fake-devices.py bluez, which logs to
# /tmp/fake-bluez.log). "Add a device" starts discovery and registers the agent; the speaker is found only while the page
# is open. Stranger asks for a number to compare (Yes), Kitchen speaker asks for a PIN that is typed (its digits must not
# reach the shell's log). A question that the person did not start from the page is refused. Cancel on the card stops
# discovery and takes the agent away. Forget asks first, and only Forget removes the device.
# The click positions were read from the pictures 100-*; the panel grows upwards from the bar. The checks read the logs, so they
# do not depend on where a click lands, but a click that misses fails them.
from drive import HERE, ENV, vm
import os
RT = 'export XDG_RUNTIME_DIR=/run/user/1000; '
bluez = lambda: sh('cat /tmp/fake-bluez.log')
shell_log = lambda: sh('cat /tmp/wmtest/shell.log')
# the quick panel's card is right-aligned; rows below are those of test 86
TILE_BLUETOOTH = (995, 514)
# in the Bluetooth page's header, which stands 44 points higher for each paired device
add_device = lambda paired: (1110, 712 - 44 * paired)
PAIR_LAST = (1215, 711)        # the pairing page's last row: Stranger at first (a number), then Kitchen speaker (a PIN)
YES = (974, 552)
FORGET_OLD_PHONE = (1117, 669)  # Forget on Old phone: the third paired row once Kitchen speaker is paired too
FORGET_YES = (984, 668)
def click(x, y, wait=2):
    vm.move(x, y); nap(0.4); button(True); nap(0.1); button(False); nap(wait)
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
    click(*add_device(2), wait=4); shot('100-pairing')
    check("the search starts with the page", 'StartDiscovery' in bluez() and 'agent registered' in bluez(), bluez())

    ask('ask CC confirm')
    check("an agent question nobody started is refused", 'unsolicited CC confirm refused' in bluez() and
          'Rejected' in bluez(), bluez())

    click(*PAIR_LAST, wait=4); shot('100-compare')
    click(*YES, wait=4)
    check("the number is confirmed and the device trusted and connected",
          'agent RequestConfirmation answered' in bluez() and 'Trusted=True' in bluez() and 'Connect ()' in bluez(), bluez())
    shot('100-paired')

    key('esc'); nap(2)
    check("closing the card stops the search and takes the agent away",
          'StopDiscovery' in bluez() and 'agent unregistered' in bluez(), bluez())

    # a PIN: the digits are typed here, and must not reach the log
    key('meta_l', 'a'); nap(4)
    click(*TILE_BLUETOOTH, wait=4)
    click(*add_device(3), wait=4)
    click(*PAIR_LAST, wait=3); shot('100-pin')
    typ('1234'); key('ret'); nap(4)
    check("the PIN is handed to the device", 'agent RequestPinCode answered' in bluez(), bluez())
    key('esc'); nap(2)

    key('meta_l', 'a'); nap(4)
    click(*TILE_BLUETOOTH, wait=4)
    click(*FORGET_OLD_PHONE, wait=3); shot('100-forget-question')
    check("Forget asks first", 'RemoveDevice' not in bluez(), bluez())
    click(*FORGET_YES, wait=3)
    check("and only then the device is removed", 'RemoveDevice' in bluez(), bluez())

    # the device takes back its question while it is open (Agent1.Cancel, no arguments), then BlueZ releases the agent
    key('esc'); nap(2)
    pid = sh('pgrep -x zohara-shell').strip()
    ask('unpair EE')
    key('meta_l', 'a'); nap(4)
    click(*TILE_BLUETOOTH, wait=4)
    click(*add_device(2), wait=4)
    click(*PAIR_LAST, wait=3); shot('100-cancel-question')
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
