# session: start3.sh
# A slideshow of a folder as the wallpaper (`[appearance] slideshow`): the picture changes by itself and goes round, a
# picture chosen by hand holds it, and without the setting the usual wallpaper comes back. The pictures are three plain
# colours made here. See 207-*.png first when a check fails.
import io
from PIL import Image
cfg = '~/.config/zohara/compositor.toml'
kept = '~/.local/state/zohara/wallpaper.toml'
RED, GREEN, VIOLET = (200, 30, 30), (30, 160, 40), (128, 64, 144)
def png(rgb):
    out = io.BytesIO(); Image.new('RGB', (64, 40), rgb).save(out, 'PNG'); return out.getvalue()
def colour(name):
    shot(name)
    p = pixel(name, 1000, 600)
    got = tuple(int(p[i:i + 2], 16) for i in (0, 2, 4)) if len(p) == 6 else (0, 0, 0)
    for label, rgb in (('red', RED), ('green', GREEN), ('violet', VIOLET)):
        if all(abs(a - b) <= 8 for a, b in zip(got, rgb)):
            return label
    return p
def settings(text):
    sh(f'mkdir -p ~/.config/zohara && cat > {cfg}', text.encode()); nap(2)
def watch(prefix, seconds):
    """The colours seen one after another, each once per turn."""
    seen, end = [], time.time() + seconds
    while time.time() < end:
        c = colour(f'{prefix}-{len(seen)}')
        if not seen or seen[-1] != c:
            seen.append(c)
        nap(1)
    return seen
import time
sh('pkill -f "[w]in.py"'); nap(1.5)
try:
    sh('mkdir -p /tmp/wmtest/slides && cat > /tmp/wmtest/slides/a.png', png(RED))
    sh('cat > /tmp/wmtest/slides/b.png', png(GREEN))
    sh('echo not-a-picture > /tmp/wmtest/slides/notes.txt')
    base = '[appearance]\nwallpaper = "/tmp/wmtest/wall/violet.jpg"\n'
    settings(base)
    check("without a slideshow the wallpaper is the chosen picture", colour('207-before') == 'violet', colour('207-before'))
    settings(base + 'slideshow = "/tmp/wmtest/slides"\nslideshow_every = 6\n')
    seen = watch('207-turn', 24)
    check("the folder's pictures take turns and go round", seen[:3] == ['red', 'green', 'red'], seen)
    send = 'import os, socket, sys; s = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM); s.sendto(sys.argv[1].encode(), os.environ["XDG_RUNTIME_DIR"] + "/zohara-control-" + os.environ["WAYLAND_DISPLAY"])'
    sh(ENV + f" python3 -c '{send}' 'wallpaper * fill /tmp/wmtest/wall/violet.jpg'"); nap(2)
    held = watch('207-hand', 14)
    check("a picture chosen by hand stays", held == ['violet'], held)
    settings(base)
    check("without the setting the usual wallpaper is back", colour('207-after') == 'violet', colour('207-after'))
    settings(base + 'slideshow = "/tmp/wmtest/nowhere"\n')
    check("a folder that is not there leaves the wallpaper", colour('207-nowhere') == 'violet', colour('207-nowhere'))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3"); check("no panic", errs.strip() == '', errs)
finally:
    sh(f'rm -rf {cfg} {kept} /tmp/wmtest/slides')
