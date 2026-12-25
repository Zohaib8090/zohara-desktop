# session: start3.sh
# env: ZOHARA_BACKLIGHT_DIR=/tmp/wmtest/nolight
# Dim before the screens go off, the lock once they stayed off, and the light in software where there is no backlight.
# Settings: screen_off_after = 12, dim_before_off = 5, lock_delay = 4. The last 5 seconds before the screens go off are
# covered at half strength (dimmed from 7 s, off at 12 s). Moving the pointer while dimmed lights them again. Left alone
# they go dark at 12 s; a key then wakes them to the desktop with no lock. Left 20 s more, the lock screen is up at the
# next key (4 s after the screens went off). The software part (second compositor, lock_when_idle = false, the screens
# never off): the control line `screen-dim down` steps a known white pixel down by 10% each time, from full light to
# 20% and never lower; a grim capture keeps it at full white.
# NOT TESTED: a real panel and a real backlight; how the 200 ms fade looks (only its arithmetic is unit tested); the
# brightness keys themselves (the shell's path, which only sends the same control line); the quick settings slider; the
# lock screen's pixels here (only that the lock program runs).
import subprocess, time
from drive import HERE, ENV, SHOTS

cfg = '~/.config/zohara/compositor.toml'
PIXEL = (392, 400)      # a white part of the desktop (test 18 checks it is F6F5F4 when lit)
WHITE = 0xF6            # its red part at full light

def mean(name):
    out = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-format', '%[fx:mean]', 'info:'], capture_output=True, text=True).stdout
    return float(out or 1)

def red(name):
    return int(pixel(name, *PIXEL)[:2] or '00', 16)

def config(text):
    sh(f'mkdir -p ~/.config/zohara /tmp/wmtest/nolight && printf "{text}" > {cfg}')

def dim(word):
    """Sends `screen-dim WORD` to the compositor's control socket, as the shell does."""
    # this compositor's socket: those of earlier ones are still lying about
    code = ("import os,socket,sys; s=socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM); "
            "s.sendto(sys.argv[1].encode(), os.environ['XDG_RUNTIME_DIR']+'/zohara-control-'+os.environ['WAYLAND_DISPLAY'])")
    sh(ENV + f' python3 -c "{code}" \'screen-dim {word}\'')
    nap(1)

def lock_running():
    return sh('pgrep -x zohara-lock').strip() != ''

def at(t0, seconds):
    """Waits until `seconds` after t0 (a picture takes time, so each step is timed from the last input)."""
    time.sleep(max(0, t0 + seconds - time.time()))

try:
    # the idle time runs from the session's start (nobody has touched it): an input now, or the lock can be up before the
    # test begins and every picture below is of the lock screen
    vm.move(700, 500)
    config('[power]\\nscreen_off_after = 12\\ndim_before_off = 5\\nlock_delay = 4\\n'); nap(2.5)
    # first input: the screens are lit, then dimmed, then restored by a move
    t0 = time.time()
    vm.move(900, 600)
    at(t0, 4); shot('129-lit'); lit = mean('129-lit')
    check("the desktop is lit and not locked at the start", red('129-lit') == WHITE and not lock_running(), (red('129-lit'), lock_running()))
    at(t0, 8); shot('129-dim'); dimmed = mean('129-dim')
    check("the screens are dimmed about half in the last seconds before they go off", 0.35 * lit <= dimmed <= 0.65 * lit, (lit, dimmed))
    t1 = time.time()
    vm.move(905, 605); nap(0.5)
    shot('129-moved')
    check("moving the pointer while dimmed lights them again", mean('129-moved') >= 0.9 * lit, (lit, mean('129-moved')))

    # the move was the last input (t1): off 12 s after it, nothing locked until 16 s after it
    # (the lock comes 16 s after the input: the key below must be pressed before that)
    at(t1, 13); shot('129-dark')
    check("after 12 seconds without input the screens are dark", mean('129-dark') < 0.05, mean('129-dark'))
    t2 = time.time()
    vm.press('shift'); nap(1)
    shot('129-woke')
    check("a key wakes the screens to the desktop with no lock", mean('129-woke') >= 0.9 * lit and not lock_running(), (mean('129-woke'), lock_running()))

    # left alone for 20 s: dark at 12 s, locked 4 s after that
    at(t2, 20 + 1)
    vm.press('shift'); nap(1)
    shot('129-locked')
    check("the lock screen is up when someone comes back after the lock delay", lock_running(), sh('pgrep -a zohara-lock'))

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)

    # the software light: no backlight, a second compositor with the screens never switched off
    sh('pkill -x zohara-lock; true'); nap(2)
    config('[power]\\nscreen_off_after = 0\\nlock_when_idle = false\\n'); nap(1)
    session('sh /tmp/wmtest/start3.sh', env=['ZOHARA_BACKLIGHT_DIR=/tmp/wmtest/nolight', 'ZOHARA_ALLOW_CAPTURE=1'])
    nap(1)
    shot('129-full')
    check("full light is the full white", red('129-full') == WHITE, hex(red('129-full')))
    for step, want in [(90, 0.9), (80, 0.8), (70, 0.7)]:
        dim('down')
        shot(f'129-{step}')
        check(f"one step down makes it about {step} percent", abs(red(f'129-{step}') - WHITE * want) <= 10, (red(f'129-{step}'), WHITE * want))
    for _ in range(12):
        dim('down')
    shot('129-floor')
    check("the light stops at 20 percent and does not go dark", abs(red('129-floor') - WHITE * 0.2) <= 10, red('129-floor'))
    # a capture is never covered: grim (allowed by ZOHARA_ALLOW_CAPTURE, test 14) takes the picture without the cover
    sh(ENV + ' rm -f /tmp/wmtest/capture.png; grim /tmp/wmtest/capture.png')
    fetch('cat /tmp/wmtest/capture.png', '129-capture.png')
    check("a screenshot keeps the full white", red('129-capture') == WHITE, hex(red('129-capture')))
finally:
    sh(f'rm -f {cfg}; pkill -x zohara-lock; true')
