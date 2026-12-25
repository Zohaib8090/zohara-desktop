# session: start-zshell.sh
# Small protocols (feature F): the system bell of a program (xdg-system-bell-v1) plays a sound through the stand-in
# canberra-gtk-play (logged to /tmp/wmtest/sounds.log, put in /usr/local/bin for this test only) at most three times in a
# second, so a window that rings six times at 100 ms apart makes three sounds; `[sounds] bell = "off"` is silent, and
# `"flash"` flashes the title bar of the ringing window (looked at in the picture only). The globals of the protocols
# this build adds are advertised (wayland-info): xdg_system_bell_v1, xdg_toplevel_icon_manager_v1, fifo_manager_v1,
# wp_commit_timing_manager_v1 and zwlr_output_power_manager_v1. A window that paces itself with fifo and commit timing
# (guest/pacing.py) has every held commit applied.
# NOT TESTED here: wlopm turning a screen off (no client in the guest does it; the screen needs a second card to be
# checked without a black picture), edge resistance (needs two screens and the pointer's place, which no log gives),
# the icon's picture in the switcher (not built), and a real sound.
import os
LOG = '/tmp/wmtest/sounds.log'
CFG = '~/.config/zohara/compositor.toml'
lines = lambda: sh(f'cat {LOG} 2>/dev/null').splitlines()
bell = lambda count, gap=100: sh(ENV + f' setsid python3 -u bell-ring.py {count} {gap} BELL > /tmp/wmtest/bell.log 2>&1 < /dev/null &'); nap(0.5)
ringing = lambda: [l for l in lines() if 'bell-window-system' in l]
# the settings file is read again when it changes
def setting(text):
    sh(f"mkdir -p ~/.config/zohara && printf '{text}' > {CFG}")
    nap(2)
try:
    session('sh /tmp/wmtest/start-zshell.sh'); nap(3)
    sh("printf '#!/bin/sh\\necho \"$*\" >> /tmp/wmtest/sounds.log\\n' | sudo tee /usr/local/bin/canberra-gtk-play > /dev/null && sudo chmod 755 /usr/local/bin/canberra-gtk-play")
    sh(f'rm -f {LOG}')
    protos = sh(ENV + ' wayland-info 2>/dev/null')
    for name in ['xdg_system_bell_v1', 'xdg_toplevel_icon_manager_v1', 'fifo_manager_v1', 'wp_commit_timing_manager_v1', 'zwlr_output_power_manager_v1']:
        check(f"{name} is advertised", name in protos, protos[:200])

    sh(ENV + ' timeout 30 python3 -u pacing.py /tmp/wmtest/pacing.log > /tmp/wmtest/pacing.err 2>&1')
    paced = sh('cat /tmp/wmtest/pacing.log /tmp/wmtest/pacing.err 2>/dev/null')
    check("a first commit held for its time is applied", 'timed first commit answered' in paced, paced)
    check("thirty commits that wait for each other are all applied", 'fifo 30 of 30' in paced, paced)
    check("a window goes on after its held subsurface is destroyed", 'window answered after a held subsurface was destroyed' in paced, paced)
    check("a commit held for half a second is applied then", 'timed frame answered' in paced, paced)

    bell(6, 100); nap(3)
    check("six rings in 0.6 s make three sounds", len(ringing()) == 3, lines())
    shot('1010-bell-sound')
    sh(f'rm -f {LOG}'); bell(1, 100); nap(2)
    check("one ring makes one sound", len(ringing()) == 1, lines())

    setting('[sounds]\\nbell = "off"\\n'); sh(f'rm -f {LOG}')
    bell(3, 100); nap(3)
    check("bell = off is silent", ringing() == [], lines())

    setting('[sounds]\\nbell = "flash"\\n'); sh(f'rm -f {LOG}')
    bell(1, 100); nap(0.1); shot('1011-bell-flash')
    check("bell = flash plays no sound", ringing() == [], lines())
    nap(1)
finally:
    sh('sudo rm -f /usr/local/bin/canberra-gtk-play; rm -f /tmp/wmtest/bell.log')
    sh('rm -f ~/.config/zohara/compositor.toml')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("no panic", errs.strip() == '', errs)
