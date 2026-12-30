# session: start3.sh
# env: ZOHARA_WALLPAPER=file:///tmp/wmtest/wall/four%20colours.png
# The overview's small desktops show the wallpaper behind their windows, an empty desktop too.
import re
journal = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a 'overview: desktop' || true").splitlines()
def near(name, x, y, rgb, slack=10):
    p = pixel(name, x, y)
    return len(p) == 6 and all(abs(int(p[i:i + 2], 16) - c) <= slack for i, c in zip((0, 2, 4), rgb))
try:
    nap(2); key('meta_l', 'w'); nap(2.5); shot('210-overview')
    desks = {int(m.group(1)): tuple(int(m.group(i)) for i in range(2, 6)) for m in (re.search(r'desktop (\d+) at (-?\d+) (-?\d+) (\d+) (\d+)$', l) for l in journal()) if m}
    check("the overview names its desktops", len(desks) >= 2, repr(desks))
    # the last desktop has no window: the four colours of the picture stand in its quarters
    x, y, w, h = desks[max(desks)]
    cx, cy = x + w // 2, y + (h - 24) // 2
    spots = [(cx - w // 5, cy - h // 6, (192, 32, 32)), (cx + w // 5, cy - h // 6, (32, 160, 64)),
             (cx - w // 5, cy + h // 6, (32, 64, 192)), (cx + w // 5, cy + h // 6, (208, 192, 32))]
    check("an empty desktop's picture shows the wallpaper", all(near('210-overview', px, py, c) for px, py, c in spots),
          repr([pixel('210-overview', px, py) for px, py, _ in spots]))
    key('meta_l', 'w'); nap(1.5)
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -ci panicked || true").strip()
    check("no panic", errs == '0', errs)
finally:
    sh('true')
