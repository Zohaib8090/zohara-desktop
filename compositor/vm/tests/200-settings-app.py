# session: start-zshell.sh
# env: XDG_CURRENT_DESKTOP=Zohara
# The Settings app in the session, used with the mouse: what is clicked is in the file and on the desktop. Needs the app as
# out/zohara-settings-new (a build of zohara-settings); without it nothing is checked. Look at 200-*.png too.
# NOT TESTED: every row by a click (the app's own `live_zohara` test gives every value to the desktop), a finger.
import os
import re
import subprocess

from drive import ENV, HERE, SHOTS, check, click, key, nap, sh, shot, vm

APP = os.path.join(HERE, 'out', 'zohara-settings-new')
RUN = ENV + ' export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus XDG_CURRENT_DESKTOP=Zohara GDK_BACKEND=wayland; '
DIR = '/home/tester/.config/zohara'
read = lambda name: sh(f'cat {DIR}/{name}.toml 2>/dev/null')


def differ(a, b, crop):
    r = subprocess.run(['magick', f'{SHOTS}/{a}.png', f'{SHOTS}/{b}.png', '-compose', 'difference', '-composite', '-crop', crop,
                        '+repage', '-threshold', '8%', '-format', '%[fx:mean*w*h]', 'info:'], capture_output=True, text=True)
    return float(r.stdout or 0)


def open_page(page):
    """A new window, filling the screen, at the top of its page."""
    sh('pkill -f "^zohara-settings-new"; sleep 1')
    sh(RUN + f'(setsid zohara-settings-new --page "{page}" > /tmp/wmtest/settings.out 2>&1 </dev/null &); '
       "for i in $(seq 40); do grep -q . /tmp/wmtest/settings.out && break; sleep 0.25; done; sleep 6")
    key('meta_l', 'up'); nap(1)


if os.path.exists(APP):
    sh('cat > /tmp/zs-new && sudo install -m755 /tmp/zs-new /usr/local/bin/zohara-settings-new', open(APP, 'rb').read())
    # one of the Plasma session on the other console would take the page to itself; the shell reads the folder the app writes
    sh(f'pkill -x zohara-settings; mkdir -p {DIR}; rm -f {DIR}/compositor.toml; cp /tmp/wmtest/conf/desktop.toml {DIR}/; '
       f'rm -rf /tmp/wmtest/conf; ln -s {DIR} /tmp/wmtest/conf')
    try:
        open_page('Personalization'); shot('200-top')
        click(1019, 380); nap(1.5); shot('200-taskbar')
        click(1213, 709); nap(2); shot('200-clock')
        check("24-hour clock off is written", re.search(r'(?m)^(twenty_four_hours|hours24|format|.*24.*) *=', read('desktop')), read('desktop')[-400:])
        check("and the clock on the taskbar changes", differ('200-taskbar', '200-clock', '120x40+1160+756') > 60, differ('200-taskbar', '200-clock', '120x40+1160+756'))
        click(1180, 353); nap(1); shot('200-words'); click(1163, 472); nap(2); shot('200-no-words')
        check("no words on the buttons is written", 'labels' in read('desktop'), read('desktop')[-400:])
        check("and they go from the taskbar", differ('200-clock', '200-no-words', '400x40+100+756') > 200, differ('200-clock', '200-no-words', '400x40+100+756'))
        open_page('Personalization'); click(521, 426); nap(1.5); shot('200-windows')
        open_page('Personalization'); click(1019, 426); nap(1.5); shot('200-parts')
        open_page('Keyboard'); click(1213, 471); nap(2); shot('200-numlock')
        check("Num Lock is written for the compositor", 'num' in read('compositor').lower(), read('compositor'))
        note = sh(ENV + ' cat $XDG_RUNTIME_DIR/zohara-settings-notice-$WAYLAND_DISPLAY 2>/dev/null')
        check("which takes it", note == '', note)
        click(770, 225); nap(3); shot('200-shortcuts')
        check("the app still runs", sh('pgrep -f "^zohara-settings-new"') != '', sh('tail -5 /tmp/wmtest/settings.out'))
        check("no panic", 'panicked' not in sh('cat /tmp/wmtest/settings.out; sudo journalctl -u zt --no-pager'))
    finally:
        sh(f'pkill -f "^zohara-settings-new"; rm -f {DIR}/compositor.toml {DIR}/desktop.toml')
