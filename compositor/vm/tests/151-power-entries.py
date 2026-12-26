# session: none
# Hibernate, sleep-then-hibernate, restart to the firmware's settings, and programs that block shown by name (D125).
# The stand-ins for systemctl and loginctl are first on the session's PATH and only append to /tmp/wmtest/power.log: the
# test stops unless the shell's own PATH says so, so the machine is never asked to stop or sleep by the shell.
# Part A: a stand-in logind on a private bus says what the machine can do. 1: "yes" to hibernate, firmware setup and
# suspend-then-hibernate: the power menu lists the two new rows, they run their commands, and with
# sleep_mode = "sleep-then-hibernate" the power key and the menu's Sleep both ask for that. 2: "na": no new row.
# Part B: the VM's own logind, with a real block inhibitor held by systemd-inhibit (who=Backup). Sleep shows the card and
# runs nothing; when the inhibitor goes away the sleep runs by itself. Shut down shows the card after the windows closed;
# "anyway" runs with --check-inhibitors=no; with no inhibitor Shut down runs at once.
# The power key is pressed only while the VM's own logind is held off it by the test (as test 130).
# Run in the VM: NOT RUN. Pictures 1510 to 1512.
# NOT TESTED: a real hibernation, suspend-then-hibernate or firmware restart; the password dialog logind asks for when a
# block is overridden (only the stand-in runs); the start menu's Power list.
import os
import subprocess
from drive import SHOTS

STAND = '/tmp/wmtest/stand'
POWER = '/tmp/wmtest/power.log'
BUS = 'unix:path=/tmp/zl151/bus'
CFG = '~/.config/zohara/compositor.toml'
lines = lambda name: sh(f'cat {name} 2>/dev/null').splitlines()
power = lambda: lines(POWER)
events = lambda: lines('/tmp/wmtest/events.log')
said = lambda: lines('/tmp/wmtest/shell.log').count('zohara-shell: the card says: A program asks to wait | Backup: Copying')


def corner(name):
    # where the card stands, bottom right above the bar; no window of the test reaches there
    shot(name)
    subprocess.run(['magick', f'{SHOTS}/{name}.png', '-crop', '300x110+965+625', '+repage', f'{SHOTS}/{name}-corner.png'], check=True)
    return f'{SHOTS}/{name}-corner.png'


def differ(a, b):
    r = subprocess.run(['magick', a, b, '-compose', 'difference', '-composite', '-colorspace', 'gray', '-threshold', '4%',
                        '-format', '%[fx:mean*w*h]', 'info:'], capture_output=True, text=True, check=True)
    return float(r.stdout)
logind = lambda: lines('/tmp/zl151/logind.log')
spots = [(640, 300), (700, 340)]


def entries():
    found = [l for l in events() if l.startswith('power-menu:entries ')]
    return found[-1].split(' ', 1)[1].split('|') if found else []


def choose(label, asks=False):
    """Super+X and the entry, found by its place in the list the shell logged: rows are 40 apart and Shut down at 716;
    where more than 17 rows do not fit the 800 lines, they close up to 32 apart (Shut down at 718)."""
    path = sh("sudo cat /proc/$(pgrep -nf '[z]ohara-shell --config-dir')/environ | tr '\\0' '\\n' | grep '^PATH='").strip()
    if not path.startswith(f'PATH={STAND}:'):
        raise RuntimeError(f'the stand-ins are not first on the shell\'s PATH: {path!r}')
    key('meta_l', 'x'); nap(3)
    shown = entries()
    if label not in shown:
        check(f'the menu has {label}', False, shown)
        key('esc'); nap(1)
        return
    # the guest drops a position it already has
    spots.reverse(); vm.move(*spots[0]); nap(0.5)
    foot, pitch = (718, 32) if len(shown) > 17 else (716, 40)
    click(130, foot - pitch * (len(shown) - 1 - shown.index(label))); nap(1.5)
    if asks:
        key('tab'); nap(0.5)
        key('ret'); nap(1)


def guarded():
    blocked = sh('busctl get-property org.freedesktop.login1 /org/freedesktop/login1 org.freedesktop.login1.Manager BlockInhibited')
    return 'handle-power-key' in blocked


def start(answer):
    """A fresh stand-in logind that answers `answer`, and a session that talks to it."""
    sh('sudo systemctl stop zt 2>/dev/null; pkill -f "[f]ake_logind.py"; rm -f /tmp/zl151/logind.*')
    sh(f'setsid python3 -u /tmp/wmtest/fake_logind.py {BUS} /tmp/zl151/logind.log /tmp/zl151/logind.fifo > /tmp/zl151/logind.err 2>&1 < /dev/null &')
    nap(2)
    for method in ('CanHibernate', 'CanRebootToFirmwareSetup', 'CanSuspendThenHibernate'):
        sh(f'echo "can {method} {answer}" > /tmp/zl151/logind.fifo')
    nap(1)
    session('sh /tmp/wmtest/start-zshell.sh', env=[f'PATH={STAND}:/usr/local/bin:/usr/bin:/bin', f'ZOHARA_LOGIND_BUS={BUS}'])
    nap(5)


sh(f'rm -rf /tmp/zl151; mkdir -p /tmp/zl151 ~/.config/zohara; rm -f {CFG}')
sh(f'dbus-daemon --session --address={BUS} --fork >/dev/null')
# the first session copies the programs to the VM; the stand-ins go in after it
session('sh /tmp/wmtest/start-zshell.sh')
sh(f'mkdir -p {STAND} && rm -f {POWER}')
for name in ('systemctl', 'loginctl'):
    sh(f'cat > {STAND}/{name} && chmod +x {STAND}/{name}', f'#!/bin/sh\necho "{name} $*" >> {POWER}\n'.encode())

try:
    # the keys only: a block on sleep here would hold back part B's sleep for ever
    sh('sudo sh -c "setsid systemd-inhibit --what=handle-power-key:handle-lid-switch --who=zt151 sleep 900 >/dev/null 2>&1 </dev/null &"')
    if not wait_for(guarded, 10):
        raise RuntimeError('the real logind could not be held off: nothing is pressed')

    # Part A, "yes"
    sh(f'printf "[power]\\nsleep_mode = \\"sleep-then-hibernate\\"\\n" > {CFG}')
    start('yes')
    key('meta_l', 'x'); nap(3); shot('1510-rows')
    check("the menu lists hibernate and the firmware restart",
          entries()[-6:] == ['Sleep', 'Hibernate', 'Sign out', 'Restart to firmware settings', 'Restart', 'Shut down'], entries())
    key('esc'); nap(1)
    choose('Hibernate')
    check("Hibernate runs systemctl hibernate", wait_for(lambda: 'systemctl hibernate' in power(), 8), power())
    choose('Restart to firmware settings', asks=True)
    check("the firmware restart asks, then runs", wait_for(lambda: 'systemctl reboot --firmware-setup' in power(), 8), power())
    choose('Sleep')
    check("the menu's Sleep sleeps then hibernates", wait_for(lambda: 'systemctl suspend-then-hibernate' in power(), 8), power())
    if not wait_for(lambda: 'what handle-power-key block' in logind(), 15) or not guarded():
        raise RuntimeError('a power-key block is not held: the press is not sent')
    key('power')
    check("the power key asks logind to suspend then hibernate", wait_for(lambda: 'suspendthenhibernate' in logind(), 10), logind())

    # Part A, "na"
    sh(f'rm -f {CFG} {POWER}')
    start('na')
    key('meta_l', 'x'); nap(3)
    check("without the answers there is no new row", 'Hibernate' not in entries() and 'Restart to firmware settings' not in entries()
          and entries()[-4:] == ['Sleep', 'Sign out', 'Restart', 'Shut down'], entries())
    key('esc'); nap(1)
    choose('Sleep')
    check("and Sleep only suspends", wait_for(lambda: 'systemctl suspend' in power(), 8), power())

    # Part B: the real logind and a real block
    sh(f'rm -f {POWER}; pkill -f "[f]ake_logind.py"')
    session('sh /tmp/wmtest/start-zshell.sh', env=[f'PATH={STAND}:/usr/local/bin:/usr/bin:/bin'])
    nap(5)
    block = 'sudo sh -c "setsid systemd-inhibit --what=shutdown:sleep --who=Backup --why=Copying --mode=block sleep 600 >/dev/null 2>&1 </dev/null &"'
    unblock = "sudo pkill -f '[s]ystemd-inhibit --what=shutdown:sleep --who=Backup'"
    sh(block); nap(2)
    blocked_by = lambda word: f'zohara-shell: {word} is blocked by Backup' in lines('/tmp/wmtest/shell.log')
    bare = corner('1511-before')
    choose('Sleep'); nap(2); card = corner('1511-sleep-card')
    check("Sleep names the program that blocks", blocked_by('sleep'), lines('/tmp/wmtest/shell.log')[-5:])
    check("on a card that says who and why", said() == 1, lines('/tmp/wmtest/shell.log')[-5:])
    check("and the card is on the screen", differ(bare, card) > 3000, differ(bare, card))
    check("and nothing runs", power() == [], power())
    check("and no window was asked to close", not any('closed' in l for l in lines('/tmp/wmtest/one.log')), lines('/tmp/wmtest/one.log')[-3:])
    sh(unblock)
    check("when the block goes the sleep runs", wait_for(lambda: 'systemctl suspend' in power(), 10), power())

    sh(f'rm -f {POWER}'); sh(block); nap(2)
    choose('Shut down', asks=True); nap(8); card = corner('1512-shutdown-card')
    check("Shut down names it too", blocked_by('shutdown'), lines('/tmp/wmtest/shell.log')[-5:])
    check("on its card", said() == 2 and differ(bare, card) > 3000, (said(), differ(bare, card)))
    check("and nothing runs", power() == [], power())
    key('tab'); nap(0.5)
    key('ret'); nap(2)
    check("Shut down anyway goes over the block", 'systemctl --check-inhibitors=no poweroff' in power(), power())
    sh(unblock); sh(f'rm -f {POWER}'); nap(2)
    choose('Shut down', asks=True)
    check("with no block it runs at once", wait_for(lambda: 'systemctl poweroff' in power(), 8), power())

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    sh("sudo pkill -f '[s]ystemd-inhibit --what=shutdown:sleep --who=Backup'")
    sh("sudo pkill -f '[s]ystemd-inhibit --what=handle-power-key:handle-lid-switch --who=zt151'")
    sh(f'rm -f {CFG} {POWER}; rm -rf /tmp/zl151; pkill -f "[f]ake_logind.py"; pkill -f "[d]bus-daemon --session --address={BUS}"; true')
