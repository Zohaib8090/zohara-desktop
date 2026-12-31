# session: start-zshell.sh
# env: ZOHARA_BACKLIGHT_DIR=/tmp/fakebl
# The volume and brightness keys change the level and show it, also on the lock screen; the start menu's power entries
# do what they say.
import re
events = lambda: sh('cat /tmp/wmtest/events.log').split('\n')
import os
from drive import HERE
sh('sudo tee /etc/pam.d/zohara-lock >/dev/null', open(os.path.join(HERE, '../../packaging/zohara-lock.pam'), 'rb').read())
RT = 'export XDG_RUNTIME_DIR=/run/user/1000; '
volume = lambda: sh(RT + 'wpctl get-volume @DEFAULT_AUDIO_SINK@ 2>/dev/null').strip()
light = lambda: sh('cat /tmp/fakebl/panel/brightness').strip()
def press(*names):
    sh('sudo python3 /tmp/wmtest/hotkey.py ' + ' '.join(names))
def osd_count():
    return sum(1 for e in events() if e.startswith('osd '))

sh('mkdir -p /tmp/fakebl/panel && echo 1000 > /tmp/fakebl/panel/max_brightness && echo 500 > /tmp/fakebl/panel/brightness')
sh(RT + 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0; wpctl set-volume @DEFAULT_AUDIO_SINK@ 50%')
vm.move(640, 300); nap(1); shot('420-before')

press('volumedown'); shot('421-osd')
check("volume down is one step", volume() == 'Volume: 0.45', volume())
# the notice names the output after the numbers
told = lambda what: any(e == what or e.startswith(what + ' ') for e in events())
check("the pop-up is told", told('osd volume 45 0'), events()[-6:])
check("and is on the screen", pixel('420-before', 510, 640) != pixel('421-osd', 510, 640), (pixel('421-osd', 510, 640)))
nap(2); shot('422-gone')
check("the pop-up goes away by itself", pixel('420-before', 510, 640) == pixel('422-gone', 510, 640), pixel('422-gone', 510, 640))
press('volumeup', 'volumeup')
check("volume up, twice", volume() == 'Volume: 0.55', volume())
press('mute'); shot('423-muted')
check("mute", volume() == 'Volume: 0.55 [MUTED]' and told('osd volume 55 1'), (volume(), events()[-4:]))
press('volumeup')
check("volume up takes the mute off", volume() == 'Volume: 0.60', volume())
sh(RT + 'wpctl set-volume @DEFAULT_AUDIO_SINK@ 98%'); press('volumeup', 'volumeup')
check("never above 100%", volume() == 'Volume: 1.00', volume())
press('brightnessup'); shot('424-light')
# the light follows an even curve (D126): 500 of 1000 reads as 70%, and a step is 5 of those
check("brightness up", light() == '567' and 'osd brightness 75 0' in events(), (light(), events()[-4:]))
press('brightnessdown', 'brightnessdown')
check("brightness down", light() == '428', light())

# the Lock entry of the power menu
ctl = lambda c: (sh(f'echo "{c}" > /tmp/wmtest/ctl'), nap(1.5))
ctl('open'); nap(1); shot('425-menu')
POWER, LOCK, LOGOUT = (478, 712), (477, 657), (477, 619)
click(*POWER); nap(1); shot('426-power')
click(*LOCK); nap(3); shot('427-locked')
check("Lock locks the screen", 'power:lock' in events() and sh('pgrep -x zohara-lock | wc -l').strip() == '1', (events()[-5:], sh('tail -5 /tmp/wmtest/shell.log')))
before = volume(); press('volumedown')
check("volume works on the lock screen", volume() == 'Volume: 0.95', (before, volume()))
press('brightnessup')
check("brightness too", light() == '495', light())
import os; typ(open(os.path.join(D, 'password')).read().strip()); key('ret'); nap(3); shot('428-unlocked')
check("the password opens it again", sh('pgrep -x zohara-lock | wc -l').strip() == '0', sh('pgrep -a zohara-lock'))

# Log out ends the session, so it is last
ctl('open'); nap(1); click(*POWER); nap(1); click(*LOGOUT); nap(3); shot('428-asks')
check("Log out asks first, in a box of its own", sh('pgrep -cx zohara-session').strip() == '1' and 'power-menu:asked' in events(), events()[-5:])
key('ret'); nap(2)
check("Enter is Cancel: still signed in", sh('pgrep -cx zohara-session').strip() == '1' and 'power:logout' not in events(), events()[-5:])
ctl('open'); nap(1); click(*POWER); nap(1); click(*LOGOUT); nap(3); key('tab'); nap(0.5); key('ret'); nap(4); shot('429-loggedout')
check("Log out ends the session", sh('pgrep -cx zohara-session').strip() == '0', (events()[-5:], sh('tail -5 /tmp/wmtest/shell.log')))
