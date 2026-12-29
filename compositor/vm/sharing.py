"""What the screen sharing tests (180 to 184) share: a program that asks to share as a call does (guest/sharer.py), the
keys that work the picker, and what the shell and the compositor say. Needs in the VM: xdg-desktop-portal,
xdg-desktop-portal-wlr, pipewire, wireplumber, gst-plugin-pipewire, gst-python."""
import re
import subprocess

from drive import ENV, SHOTS, check, fetch, key, nap, sh, vm, wait_for

BUS = ENV + " export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; "

def events():
    return sh("cat /tmp/wmtest/events.log").splitlines()

def said():
    return sh("cat /tmp/wmtest/sharer.out").splitlines()

def journal():
    # the compositor, not the chooser, which is the same program
    return sh("sudo journalctl -b _PID=$(pgrep -nf '[z]ohara-session --drm') --no-pager | tail -60")

def shared_file():
    """What the compositor says is shared now."""
    return sh("cat /run/user/1000/zohara-sharing-wayland-* 2>/dev/null").split()

def seen(word, mark, seconds=10):
    return wait_for(lambda: any(e.startswith(word) for e in events()[mark:]), seconds, 0.25)

def share(types=3, token=''):
    """Starts a program that asks to share; true once the picker is up and Share may be pressed."""
    mark = len(events())
    sh(BUS + f"rm -f last.ppm; SHARER_SAVE=/tmp/wmtest setsid python3 -u sharer.py {types} {token} > sharer.out 2>&1 < /dev/null &")
    up = seen("share:asked", mark, 20)
    nap(1)
    return up

def press(*keys):
    """Keys to the picker, one after another; true once the shell has said what was answered."""
    mark = len(events())
    for k in keys:
        key(*k)
    return seen("share:", mark), events()[mark:]

# Cancel has the focus. Tab: the first tile (the screen), again: the next (a part of the screen). Space takes a tile;
# Shift+Tab from the first tile goes back round to Share.
def choose_screen():
    return press(["tab"], ["spc"], ["shift", "tab"], ["ret"])

def choose_part():
    return press(["tab"], ["tab"], ["spc"], ["shift", "tab"], ["shift", "tab"], ["ret"])

def choose_window():
    """The last tile, which is a window: from Cancel, Shift+Tab. Share is then two Tabs on."""
    return press(["shift", "tab"], ["spc"], ["tab"], ["tab"], ["ret"])

def answered(value, seconds=15):
    """The program was told `value`: 0 yes, 1 no."""
    return wait_for(lambda: any(l == f"answer {value}" for l in said()), seconds)

def frames():
    return [int(l.split()[1]) for l in said() if l.startswith("frames")]

def sizes():
    return [l.split()[2] for l in said() if l.startswith("frames")]

def middle():
    return ([l.split()[1] for l in said() if l.startswith("middle")] or ["?"])[-1]

def arriving(seconds=20):
    return wait_for(lambda: (frames() or [0])[-1] > 0, seconds)

def moving(seconds=4):
    """Pictures that came while the pointer moved (it is in the picture)."""
    before = (frames() or [0])[-1]
    for i in range(seconds * 4):
        vm.move(300 + 10 * i, 200)
        nap(0.25)
    nap(1.2)
    return (frames() or [0])[-1] - before

def picture(name):
    """The last picture the program received, kept beside the screenshots as NAME.png."""
    path = fetch("cat /tmp/wmtest/last.ppm", f"{name}.ppm")
    subprocess.run(["magick", path, f"{SHOTS}/{name}.png"], check=False)

def colour(name, x, y):
    r = subprocess.run(["magick", f"{SHOTS}/{name}.png", "-format", f"%[hex:p{{{x},{y}}}]", "info:"], capture_output=True, text=True)
    return r.stdout[:6].upper()

def near(a, b, by=12):
    """Two colours as good as the same: the pictures pass through a video format."""
    if len(a) != 6 or len(b) != 6 or not re.fullmatch(r"[0-9A-F]{12}", a + b):
        return False
    return all(abs(int(a[i:i + 2], 16) - int(b[i:i + 2], 16)) <= by for i in (0, 2, 4))

def screen_mode():
    return sh("cat /sys/class/drm/card*-*/modes | head -1").strip()

def stop_place():
    """Where the taskbar's Stop is on the screen: the bar is 48 points at the foot of 800."""
    at = [e for e in events() if e.startswith("sharing:at ")]
    x, y, w, h = map(int, at[-1].split()[1].split(","))
    return x + w // 2, 800 - 48 + y + h // 2

def stop():
    sh('pkill -f "[s]harer.py"; true')
