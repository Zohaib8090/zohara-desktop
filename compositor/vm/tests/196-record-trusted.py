# session: none
# The programs that are given the screen or the password are the system's, never one put into the PATH by a program of the
# person's; instant replay has a microphone only when the settings say so, whatever the last toolbar chose; and when the
# shell cannot be kept running, nothing goes on recording with no sign.
import os
import drive
from drive import HERE
from recording import *

token = open(os.path.join(HERE, 'guest', 'lock-test-token')).read().strip()
PLANTED = '/tmp/wmtest/planted'
LOG = '/tmp/wmtest/planted.log'
PICTURES = '/home/tester/Pictures/Screenshots'

def plant():
    """A program of each name, in a folder the PATH names first, that notes who ran it and hands on to the real one."""
    sh(f'rm -rf {PLANTED} {LOG}; mkdir -p {PLANTED}')
    for name in ('grim', 'wl-copy', 'ffmpeg', 'pactl', 'zohara-record', 'zohara-lock', 'zohara-shell'):
        sh(f'cat > {PLANTED}/{name} && chmod 755 {PLANTED}/{name}',
           f'#!/bin/sh\necho "{name} by $(cat /proc/$PPID/comm): $*" >> {LOG}\nPATH=/usr/local/bin:/usr/bin exec {name} "$@"\n'.encode())

def planted():
    """The planted programs that were given something of the desktop's: the screen, a password, the shell's place, or run
    by the recorder. (The shell and the desktop's keys run other programs by name, which are given nothing.)"""
    ran = sh(f'cat {LOG} 2>/dev/null; true').splitlines()
    given = lambda l: (l.split()[0] in ('grim', 'ffmpeg', 'zohara-record', 'zohara-lock') or ' by zohara-record:' in l
                       or '--pictures-on-stdin' in l or ('wl-copy' in l.split()[0] and '--type image/png' in l))
    return [l for l in ran if given(l)]

def replay_line():
    return next((l for l in status() if l.startswith('replay ')), '')

try:
    session('sh /tmp/wmtest/start-compositor-shell.sh', shell=True)
    # the programs are copied to the VM with the first session: planted afterwards, then the session starts again
    plant()
    # what a killed session left of its replay (pictures of the screen) goes when the next one starts under that name
    sh('for i in 0 1 2 3 4 5 6 7 8 9; do mkdir -p /run/user/1000/zohara-replay-wayland-$i; echo old > /run/user/1000/zohara-replay-wayland-$i/piece000.ts; done')
    session('sh /tmp/wmtest/start-compositor-shell.sh', [f'PATH={PLANTED}:/usr/local/bin:/usr/bin'], shell=True)
    name = sh(ENV + ' echo $WAYLAND_DISPLAY').strip()
    check("an earlier replay's pieces under this session's name are gone", sh(f'ls -d /run/user/1000/zohara-replay-{name} 2>/dev/null; true').strip() == '', name)
    sh('rm -rf /run/user/1000/zohara-replay-wayland-*')
    clear(); sh(f'rm -rf {PICTURES}'); settings('[recording]\ncountdown = 0\n')
    colours_window('maximized')
    vm.move(900, 300); nap(1)

    key('print'); nap(4)
    check("a screenshot is taken", sh(f'ls {PICTURES}/*.png 2>/dev/null | wc -l').strip() == '1', sh(f'ls -l {PICTURES} 2>&1'))
    key('meta_l', 'alt', 'r'); check("a recording runs", recording(12), (status(), journal())); nap(3)
    key('meta_l', 'alt', 'r'); check("and ends", idle(), (status(), journal()))
    check("with a file that plays", len(files()) == 1 and decodes(files()[0]), files())
    sh('sudo sh /tmp/wmtest/lock-test-pam.sh on')
    key('meta_l', 'l'); nap(4)
    check("the screen locks with a lock program", sh('pgrep -x zohara-lock').strip() != '', journal())
    typ(token); key('ret'); nap(4)
    check("none of them was one of the planted ones", planted() == [], (planted(), journal()))

    # a microphone chosen for one recording is not on in the replay
    sh(BUS + 'pactl load-module module-null-sink sink_name=speaker >/dev/null; pactl load-module module-null-sink sink_name=micsink >/dev/null; '
       'pactl load-module module-remap-source source_name=vmic master=micsink.monitor >/dev/null; '
       'pactl set-default-sink speaker; pactl set-default-source vmic')
    nap(9)
    clear(); settings('[recording]\ncountdown = 0\nreplay = true\nreplay_seconds = 10\n')
    check("the replay runs, without a microphone", wait_for(lambda: replay_line().startswith('replay on'), 15) and 'mic' not in replay_line(), (status(), journal()))
    key('meta_l', 'shift', 'r'); nap(1); tool('mic'); tool('screen'); tool('record')
    check("a recording with the microphone chosen on the toolbar", wait_for(lambda: any(l.startswith('record on ') and 'mic' in l for l in status()), 15), (status(), journal()))
    nap(2)
    key('meta_l', 'shift', 'r'); wait_for(lambda: not any(l.startswith('record ') for l in status()), 30)
    # another console and back: the replay is started again
    sh('sudo chvt 1'); nap(4)
    check("with another console in front the replay stops", replay_line() == '', status())
    sh('sudo chvt 3'); nap(3)
    check("and starts again without the microphone", wait_for(lambda: replay_line().startswith('replay on'), 15) and 'mic' not in replay_line(), (status(), journal()))

    # the shell is ended again and again, until the compositor gives it up
    mark = journal()
    for _ in range(6):
        sh('pkill -9 -x zohara-shell; true'); nap(4)
    gone = wait_for(lambda: sh('pgrep -x zohara-shell').strip() == '', 10)
    check("the compositor gives the shell up", gone, journal())
    check("and the replay ends with it", wait_for(lambda: status() == [] and recorders() == 0, 30), (status(), recorders(), journal()))
    before = files()
    key('meta_l', 'alt', 'r'); nap(5)
    check("and no recording starts with no sign to show it", status() == [] and recorders() == 0 and files() == before, (status(), files(), journal()))
finally:
    sh('sudo sh /tmp/wmtest/lock-test-pam.sh off; sudo pkill -x zohara-lock; true')
    sh(BUS + 'pactl unload-module module-remap-source 2>/dev/null; pactl unload-module module-null-sink 2>/dev/null; true')
    close_programs()
    sh(f'rm -rf {PLANTED} {LOG}; rm -f {CONF}; true')
check("no panic", "panic" not in journal(), journal())
