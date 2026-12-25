# session: start-compositor-shell.sh
# shell: compositor
# The privacy signs: while a program records sound (`pw-record`), while a program holds a video device open (a stand-in
# device node /dev/video99, made with mknod, which any open of it shows the same way as a camera), and while a screen
# picture is taken (Print), the compositor's readers file names the program that reads the screen, and the recording
# stream and the camera holder are seen by the same listings the shell uses (pactl and /proc). The screen's name is
# held for about two seconds after the picture, and the shell's own thumbnail pictures are not named.
# The checks look at what the shell itself shows: it logs `privacy:<lines>` when the names on the status button change.
# The look of the signs (the three small pictures in the taskbar's status button and the line in quick settings) is only
# saved as pictures (1230-*.png): look at them. NOT TESTED: a real camera, a camera PipeWire feeds (`pw-link` parsing is
# unit tested), the portal, the small sign shown over a full-screen window, a program that reads the screen with its own
# protocol client, the sign's place on the screen, and a second user's programs.
# Needs `sudo mknod` in the VM (the test rig's VM only).
import re, time
from drive import HERE, ENV, SHOTS
readers = lambda: sh('cat /run/user/1000/zohara-screen-readers-wayland-* 2>/dev/null').strip()
RT = 'export XDG_RUNTIME_DIR=/run/user/1000; '
recording = lambda: sh(RT + 'pactl list source-outputs 2>/dev/null | grep -c "application.name"').strip()
camera_holders = lambda: sh(
    "for p in /proc/[0-9]*; do ls -l $p/fd 2>/dev/null | grep -q '/dev/video' && cat $p/comm; done 2>/dev/null").split()

# splitlines: with split('\n') the empty last piece was counted, and the first new line after a mark was never seen
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
shown = lambda mark, word: any(e.startswith('privacy:') and word in e for e in events()[mark:])

def until(fn, seconds):
    for _ in range(int(seconds * 4)):
        if fn():
            return True
        nap(0.25)
    return False

conf = '/tmp/wmtest/conf/desktop.toml'
base = sh(f'cat {conf}')
# the test's preset has no status button: the signs and (added by the shell beside it) the drive button need one
with_status = base.replace('[[bar.part]]\ntype = "clock"', '[[bar.part]]\ntype = "quick-settings"\n\n[[bar.part]]\ntype = "clock"')

try:
    sh(f'cat > {conf}', with_status.encode()); nap(5)
    sh('sudo rm -f /dev/video99; sudo mknod /dev/video99 c 1 3 && sudo chmod 666 /dev/video99; pkill -f "pw-recor[d]"; pkill -f "video9[9]"; true')
    nap(2)
    check("nothing is named before anything runs", readers() == '' and camera_holders() == [], (readers(), camera_holders()))
    vm.move(640, 300); nap(1); shot('1230-rest')

    # the VM has no sound card: a null SOURCE stands in for the microphone (a null sink's monitor is left out by design)
    sh(RT + 'pactl load-module module-null-sink media.class=Audio/Source/Virtual sink_name=testmic >/dev/null; '
       'pactl set-default-source testmic; sleep 1')
    mark = len(events())
    sh(f'{ENV} setsid timeout 40 pw-record /tmp/wmtest/rec.wav >/dev/null 2>&1 < /dev/null &')
    nap(3)
    check("a recording stream exists (the microphone sign's source)", recording() != '0', recording())
    check("the taskbar shows the microphone sign", until(lambda: shown(mark, 'Microphone: pw-record'), 3), events()[mark:][-6:])
    shot('1231-mic')

    mark = len(events())
    sh('setsid env -u PYTHONHOME -u PYTHONPATH python3 -c "import time; f=open(\'/dev/video99\'); time.sleep(40)" >/dev/null 2>&1 < /dev/null &')
    nap(3)
    check("the stand-in camera is held open", 'python3' in camera_holders(), camera_holders())
    check("the taskbar shows the camera sign with the program's name", until(lambda: shown(mark, 'Camera: python3'), 3),
          events()[mark:][-6:])
    shot('1232-camera')
    # the line in quick settings, only to look at: a click on the status button, a picture, Escape
    click(1125, 776); nap(1)
    shot('1234-quick')
    key('esc'); nap(1)

    vm.move(640, 300); nap(1)
    mark = len(events())
    # not key(): it sleeps for over a second, and a name held for less than that would still pass the hold check
    vm.press('print')
    pressed = time.time()
    last = None    # when the name was last seen, in seconds after the key
    while time.time() - pressed < 8:
        asked = time.time() - pressed
        if readers():
            last = asked
        elif last is not None:
            break
        nap(0.1)
    check("a screen picture names the program that reads the screen", last is not None,
          sh('cat /run/user/1000/zohara-screen-readers-wayland-* 2>/dev/null'))
    check("the name is held a moment after the picture, then gone", last is not None and last >= 1.5 and readers() == '',
          (last, readers()))
    check("the taskbar shows the screen sign for that short picture", until(lambda: shown(mark, 'Screen: Screenshot'), 3),
          events()[mark:][-6:])
    # a second picture of the screen, only to look at the sign: after the loop above it is as good as gone
    nap(4)
    mark = len(events())
    vm.press('print')
    until(lambda: shown(mark, 'Screen: Screenshot'), 4)
    shot('1233-screen')

    nap(4)
    mark = len(events())
    vm.move(132, 776)
    named, pictured, end = [], False, time.time() + 6
    while time.time() < end:
        now = readers()
        if now:
            named.append(now)
        pictured = pictured or any(e.startswith('thumbs:picture') for e in events()[mark:])
        nap(0.1)
    check("the shell took a thumbnail picture", pictured, events()[mark:][-6:])
    check("the shell's own thumbnails are not named", not named, named[:3])
    vm.move(640, 300); nap(1)

    sh('pkill -f "pw-recor[d]"; pkill -f "video9[9]"; true')
    last_sign = lambda: ([e for e in events() if e.startswith('privacy:')] or [''])[-1]
    check("the signs go once the programs stop", until(lambda: last_sign() == 'privacy:', 8), last_sign())
    shot('1235-gone')

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    vm.move(640, 300)
    sh('pkill -f "pw-recor[d]"; pkill -f "video9[9]"; sudo rm -f /dev/video99; rm -f /tmp/wmtest/rec.wav; true')
    sh(RT + 'pactl unload-module module-null-sink 2>/dev/null; true')
    sh(f'cat > {conf}', base.encode())
