# session: start-zshell.sh
# `[desktops] switch_style = "cube"`: a change of desktop turns a cube. Pictures are taken half way through a slowed turn.
# Look at 202*.png too: the checks see that something turns, not that it looks like a cube.
# Three fingers on a pretend touchpad turn it too.
# NOT TESTED: two screens, a full-screen window, a real graphics card.
import time

from drive import SHOTS, check, nap, pixel, sh, shot, vm, wait_for

CONF = '/home/tester/.config/zohara/compositor.toml'
ROOM = '08090D'


def near(a, b):
    return all(abs(int(a[i:i + 2], 16) - int(b[i:i + 2], 16)) <= 3 for i in (0, 2, 4))


def turn(key, name):
    """Presses Super+key and pictures the middle of the turn, then the end."""
    vm.press('meta_l', key)
    time.sleep(0.7)
    vm.shot(f'{SHOTS}/{name}-mid.png')
    nap(5)
    shot(f'{name}-end')


try:
    sh(f"mkdir -p /home/tester/.config/zohara; printf '[appearance]\\nanimation_speed = 0.25\\n' > {CONF}"); nap(3)
    vm.move(640, 600); shot('2020-one')
    turn('2', '2021-slide')
    check("without the cube the sides of the screen are never the room round it", not near(pixel('2021-slide-mid', 6, 300), ROOM), pixel('2021-slide-mid', 6, 300))
    turn('1', '2022-slide-back')
    sh(f"printf '[appearance]\\nanimation_speed = 0.25\\n[desktops]\\nswitch_style = \"cube\"\\n' > {CONF}"); nap(3)
    turn('2', '2023-cube')
    corner = pixel('2023-cube-mid', 6, 6)
    check("half way there is room round the cube", near(corner, ROOM), corner)
    check("the bar stays flat in front", near(pixel('2023-cube-mid', 640, 790), pixel('2023-cube-end', 640, 790)),
          (pixel('2023-cube-mid', 640, 790), pixel('2023-cube-end', 640, 790)))
    check("after the turn the desktop fills the screen again", not near(pixel('2023-cube-end', 6, 6), ROOM), pixel('2023-cube-end', 6, 6))
    turn('1', '2024-cube-back')
    check("and back the same way", near(pixel('2024-cube-back-mid', 6, 6), ROOM), pixel('2024-cube-back-mid', 6, 6))
    # the windows of the first desktop are where they were
    check("the windows are back in their places", pixel('2024-cube-back-end', 391, 177) == pixel('2020-one', 391, 177),
          (pixel('2024-cube-back-end', 391, 177), pixel('2020-one', 391, 177)))
    # held part of the way by three fingers, then let go, then a quick swipe
    sh('rm -f /tmp/pad.fifo; sudo sh -c "setsid python3 /tmp/wmtest/pads.py /tmp/pad.fifo >/tmp/wmtest/pad.log 2>&1 </dev/null &"')
    wait_for(lambda: 'ok' in sh('test -p /tmp/pad.fifo && echo ok')); nap(2); vm.move(640, 600)
    pad = lambda line, wait: (sh(f"echo '{line}' > /tmp/pad.fifo"), nap(wait))
    said = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -aE 'gesture|overview:' || true")
    pad('start 3', 0.3); pad('by -14 0 300', 1.5); vm.shot(f'{SHOTS}/2025-held.png')
    check("the cube turns under the fingers", near(pixel('2025-held', 6, 6), ROOM), pixel('2025-held', 6, 6))
    pad('lift', 1); nap(5); shot('2026-back')
    check("and turns back when they let go", 'spring back' in said() and not near(pixel('2026-back', 6, 6), ROOM) and pixel('2026-back', 391, 177) == pixel('2020-one', 391, 177),
          (pixel('2026-back', 391, 177), pixel('2020-one', 391, 177)))
    pad('swipe 3 -45 0 150', 6); shot('2027-gone')
    check("a quick swipe goes to the next desktop", 'gesture: desktop 1' in said() and pixel('2027-gone', 391, 177) != pixel('2020-one', 391, 177), said()[-600:])
    check("no panic", 'panicked' not in sh('sudo journalctl -u zt --no-pager'))
    check("the shader built", 'cube cannot be drawn' not in sh('sudo journalctl -u zt --no-pager'), sh('sudo journalctl -u zt --no-pager | grep cube'))
finally:
    sh(f'rm -f {CONF}; echo quit > /tmp/pad.fifo 2>/dev/null; true')
