# session: none
# Screen sharing through the real sign-in script (packaging/zohara-session-start), run as the sign-in screen runs it: it
# gives the compositor `--shell --sharing` itself and brings the session target up, without which the portal service does
# not start. The other sharing tests stand in for the script (drive.session). The shell here writes no test log, so the
# picker is given a moment and worked with the keyboard.
# NOT TESTED: the sign-in screen itself and the installed package (package-test.sh).
import os
import drive
from drive import HERE, ENV
from sharing import BUS, answered, arriving, said, screen_mode, shared_file, sizes, stop

LOG = '/home/tester/.local/state/zohara/session.log'
log = lambda: sh(f'tail -30 {LOG}')

try:
    sh('sudo systemctl stop zt 2>/dev/null')
    drive.prepare()
    drive._prepared = True
    packaging = os.path.join(HERE, '../../packaging')
    for name, place in (('share-portal.conf', '/usr/share/zohara/'), ('zohara-portals.conf', '/usr/share/xdg-desktop-portal/'),
                        ('zohara-session.target', '/usr/lib/systemd/user/'), ('zohara-session-start', '/usr/local/bin/')):
        sh(f'sudo mkdir -p {place} && sudo tee {place}{name} >/dev/null', open(os.path.join(packaging, name), 'rb').read())
    sh('sudo chmod 755 /usr/local/bin/zohara-session-start')
    sh('export XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; systemctl --user daemon-reload; '
       'systemctl --user stop zohara-session.target xdg-desktop-portal plasma-plasmashell.service; rm -f ~/.config/zohara/autostart')
    sh(f"sudo chvt 1; sleep 1; sudo systemctl reset-failed zt 2>/dev/null; rm -f {LOG}; "
       "sudo systemd-run --unit=zt --collect -p User=tester -p PAMName=zohara-test -p TTYPath=/dev/tty3 -p TTYReset=yes "
       "-p TTYVHangup=yes -p TTYVTDisallocate=yes -p StandardInput=tty-fail -p StandardOutput=journal -p StandardError=journal "
       "-E LIBSEAT_BACKEND=logind -E MESA_LOADER_DRIVER_OVERRIDE=kms_swrast -E GSK_RENDERER=cairo "
       "/usr/local/bin/zohara-session-start >/dev/null 2>&1; sleep 3; sudo chvt 3")
    check("the script starts the session with sharing",
          wait_for(lambda: '--shell --sharing' in sh('pgrep -af "[z]ohara-session --drm"'), 30), (sh('pgrep -af zohara-session'), log()))
    check("and the sharing program", wait_for(lambda: sh("pgrep -f '^/usr/lib/xdg-desktop-portal-wlr'").strip() != '', 20), log())
    check("and the session target is up", wait_for(lambda: sh('XDG_RUNTIME_DIR=/run/user/1000 systemctl --user is-active zohara-session.target graphical-session.target').split() == ['active', 'active'], 20),
          sh('XDG_RUNTIME_DIR=/run/user/1000 systemctl --user is-active zohara-session.target graphical-session.target'))
    nap(8)
    display = sh(f"grep -o 'ready on wayland-[0-9]*' {LOG} | tail -1 | grep -o 'wayland-[0-9]*'").strip()
    env = f"cd /tmp/wmtest; export XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus WAYLAND_DISPLAY={display}; "
    sh(env + "rm -f last.ppm; SHARER_SAVE=/tmp/wmtest setsid python3 -u sharer.py 3 > sharer.out 2>&1 < /dev/null &")
    nap(8); shot('1870-picker')
    for k in (['tab'], ['spc'], ['shift', 'tab'], ['ret']):
        key(*k)
    check("the person's yes reaches the program", answered(0, 20), (said(), log()))
    check("pictures of the screen arrive", arriving() and wait_for(lambda: sizes()[-1] == screen_mode(), 10), (said()[-4:], log()))
    check("and the compositor says the screen is shared", wait_for(lambda: shared_file() == ["screen"], 5), shared_file())
    nap(2); shot('1871-sharing')
    stop(); nap(2)
    key('meta_l', 'shift', 'e')
finally:
    stop()
    sh('sudo systemctl stop zt 2>/dev/null')
    sh('export XDG_RUNTIME_DIR=/run/user/1000; systemctl --user stop zohara-session.target; systemctl --user start plasma-plasmashell.service; sudo rm -f /usr/local/bin/zohara-session-start; true')
check("no panic", "panicked" not in log(), log())
