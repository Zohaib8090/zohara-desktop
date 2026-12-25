# session: start-zshell.sh
# Notification sounds: a notification plays a sound through canberra-gtk-play; suppress-sound, do not disturb, a second
# sound within a second and `notifications = false` in the preset are silent. The VM may have no sound card: a stand-in
# canberra-gtk-play is put in /usr/local/bin for this test only and logs what it is asked to play to
# /tmp/wmtest/sounds.log. Removed at the end.
# NOT TESTED: a real sound, the other sound programs (pw-play, paplay) and the 5 MiB limit of sound-file, which the unit
# tests cover.
import os
from drive import HERE, ENV
LOG = '/tmp/wmtest/sounds.log'
DND = '/home/tester/.local/state/zohara/do-not-disturb'
BUS = ENV + ' export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; '
USER = 'export XDG_RUNTIME_DIR=/run/user/1000; '
lines = lambda: sh(f'cat {LOG} 2>/dev/null').splitlines()
def notify(args=''):
    sh(BUS + f'notify-send -a sound-test {args} test sound'); nap(1.5)

try:
    # a Plasma session on another console shares the bus and answers for notifications: it is stopped for this test,
    # and our session started again so that our shell can take the name (as in test 35)
    sh(USER + 'systemctl --user stop plasma-plasmashell.service'); nap(2)
    session('sh /tmp/wmtest/start-zshell.sh'); nap(3)
    sh("printf '#!/bin/sh\\necho \"$*\" >> /tmp/wmtest/sounds.log\\n' | sudo tee /usr/local/bin/canberra-gtk-play > /dev/null && sudo chmod 755 /usr/local/bin/canberra-gtk-play")
    sh(f'rm -f {LOG} {DND}; echo ping > /tmp/wmtest/ping.oga'); nap(1)
    check("notify-send is there", sh('command -v notify-send').strip() != '', sh('command -v notify-send'))

    notify()
    check("a notification plays the default sound", lines() == ['--id message-new-instant'], lines())

    n = len(lines()); notify('-h boolean:suppress-sound:true')
    check("suppress-sound is silent", len(lines()) == n, lines()[n:])

    n = len(lines()); notify('-h string:sound-file:/tmp/wmtest/ping.oga')
    check("a sound-file that is a regular file is played", lines()[n:] == ['--file /tmp/wmtest/ping.oga'], lines()[n:])

    n = len(lines())
    sh(BUS + 'notify-send one a; notify-send two b; notify-send three c'); nap(2.5)
    check("three notifications in a second make one sound", len(lines()) - n == 1, lines()[n:])

    sh(f'mkdir -p $(dirname {DND}) && touch {DND}'); nap(1)
    n = len(lines()); notify()
    check("do not disturb is silent", len(lines()) == n, lines()[n:])
    sh(f'rm -f {DND}'); nap(1)
    n = len(lines()); notify()
    check("and sound is back when do not disturb is off", len(lines()) == n + 1, lines()[n:])

    base = open(os.path.join(HERE, 'guest', 'session.toml')).read()
    sh('cat > /tmp/wmtest/conf/desktop.toml', (base + '\n[sounds]\nnotifications = false\n').encode()); nap(3)
    n = len(lines()); notify()
    check("the preset switches the sound off while the shell runs", len(lines()) == n, lines()[n:])
finally:
    sh(f'rm -f {DND} /tmp/wmtest/ping.oga; sudo rm -f /usr/local/bin/canberra-gtk-play')
    sh(USER + 'systemctl --user start plasma-plasmashell.service')

errs = sh("grep -i -E 'panic|CRITICAL' /tmp/wmtest/shell.log")
check("no panic", errs.strip() == '', errs)
