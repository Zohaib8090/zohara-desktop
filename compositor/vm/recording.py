"""What the screen recording tests (188 and up) share: the recordings folder, what ffprobe and a decoded picture say of a
file, the sounds, and what the shell and the compositor say. Needs in the VM: ffmpeg, pipewire, pipewire-pulse,
wireplumber, libpulse (paplay, pactl)."""
import json
import re
import subprocess

from drive import ENV, SHOTS, check, fetch, key, nap, sh, vm, wait_for

BUS = ENV + " export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; "
DIR = "/home/tester/Videos/Screen recordings"
CONF = "~/.config/zohara/compositor.toml"
RED, GREEN, BLUE = (230, 30, 30), (30, 190, 60), (40, 70, 220)
# the chooser's lit buttons (render/pick.rs)
CHOSEN = (44, 96, 196)


def events():
    return sh("cat /tmp/wmtest/events.log").splitlines()


def journal():
    return sh("sudo journalctl -b _PID=$(pgrep -nf '[z]ohara-session --drm') --no-pager | grep -a -i 'record\\|replay\\|panic' | tail -30; true")


def seen(word, mark, seconds=10):
    return wait_for(lambda: any(e.startswith(word) for e in events()[mark:]), seconds, 0.25)


def said(word, mark=0):
    return [e for e in events()[mark:] if e.startswith(word)]


def status():
    """What the compositor says is recorded now."""
    return sh("cat /run/user/1000/zohara-recording-wayland-* 2>/dev/null").strip().splitlines()


def recording(seconds=10):
    return wait_for(lambda: any(l.startswith("record on ") for l in status()), seconds, 0.25)


def idle(seconds=40):
    """True once nothing is recorded or being saved and no recorder is left."""
    return wait_for(lambda: not any(l.startswith("record ") for l in status()) and recorders() == 0, seconds, 0.5)


def recorders():
    return int(sh("pgrep -c -x zohara-record || true").strip() or 0)


def settings(text=""):
    """The [recording] settings (and anything else given), read again by the compositor."""
    sh(f"mkdir -p ~/.config/zohara && cat > {CONF}", text.encode())
    nap(3)


def clear():
    sh(f'rm -rf "{DIR}"; true')


def files():
    out = sh(f'ls -tr "{DIR}"/*.mp4 2>/dev/null; true')
    return [l for l in out.splitlines() if l]


def left_over():
    """Anything in the folder that is not a finished recording."""
    return [l for l in sh(f'ls -A "{DIR}" 2>/dev/null; true').splitlines() if l and not l.endswith(".mp4")]


def probe(path):
    """What ffprobe says: the streams by kind, and the length in seconds."""
    out = sh(f'ffprobe -v error -count_frames -show_streams -show_format -of json "{path}"')
    try:
        data = json.loads(out)
    except ValueError:
        return {"video": {}, "audio": {}, "seconds": 0.0, "frames": 0}
    by = {s.get("codec_type"): s for s in data.get("streams", [])}
    video = by.get("video", {})
    return {"video": video, "audio": by.get("audio", {}), "seconds": float(data.get("format", {}).get("duration", 0) or 0),
            "frames": int(video.get("nb_read_frames", 0) or 0)}


def decodes(path):
    """Whether every picture and all the sound of the file can be decoded."""
    return sh(f'ffmpeg -nostdin -v error -xerror -i "{path}" -f null - 2>&1; echo "exit=$?"').strip().endswith("exit=0")


def frame(path, at, name):
    """The picture of the file at `at` seconds, kept among the screenshots as NAME.png."""
    local = fetch(f'ffmpeg -nostdin -v error -ss {at} -i "{path}" -frames:v 1 -f image2pipe -c:v png -', f"{name}.png")
    return local


def colour(name, x, y):
    r = subprocess.run(["magick", f"{SHOTS}/{name}.png", "-format", f"%[pixel:p{{{x},{y}}}]", "info:"], capture_output=True, text=True)
    numbers = [int(float(n)) for n in re.findall(r"[\d.]+", r.stdout.replace("srgb", ""))[:3]]
    if r.stdout.startswith("gray") and numbers:
        numbers = [numbers[0]] * 3
    return tuple(numbers) if len(numbers) == 3 else (-99, -99, -99)


def near(a, rgb, by=30):
    """Two colours as good as the same: the picture went through a video encoder."""
    return all(abs(x - y) <= by for x, y in zip(a, rgb))


def which(rgb):
    """Which of the test window's three colours this is, or None."""
    return next((n for n, c in (("red", RED), ("green", GREEN), ("blue", BLUE)) if near(rgb, c, 45)), None)


def colours_over_time(path, x, y, times, name):
    """The test window's colour at (x, y) at each time."""
    found = []
    for i, at in enumerate(times):
        frame(path, at, f"{name}-{i}")
        found.append(which(colour(f"{name}-{i}", x, y)))
    return found


def timeline(path, x, y):
    """The test window's colour at (x, y) four times a second, a letter each."""
    return sh(f'ffmpeg -nostdin -v error -i "{path}" -vf fps=4,format=rgb24,crop=1:1:{x}:{y} -f rawvideo -pix_fmt rgb24 - '
              '| python3 /tmp/wmtest/timeline.py').strip()


def in_turn(letters):
    """Whether the colours came one after another as the window showed them: red, green, blue, red, and all three."""
    changes = [c for i, c in enumerate(letters) if i == 0 or c != letters[i - 1]]
    return set(letters) == {"R", "G", "B"} and all(a + b in ("RG", "GB", "BR") for a, b in zip(changes, changes[1:]))


def loudness(path, hertz=None):
    """The mean level in dB of the file's sound, or of the part of it at `hertz` alone."""
    band = f"bandpass=f={hertz}:width_type=h:w=30,bandpass=f={hertz}:width_type=h:w=30," if hertz else ""
    out = sh(f'ffmpeg -nostdin -hide_banner -i "{path}" -map 0:a -af "{band}volumedetect" -f null - 2>&1; true')
    found = re.search(r"mean_volume: (-?[\d.]+) dB", out)
    return float(found.group(1)) if found else -999.0


def tone(hertz, name, sink="@DEFAULT_SINK@", seconds=60):
    """Plays a steady tone into `sink` until `quiet()`."""
    sh(f"test -f /tmp/wmtest/{name}.wav || ffmpeg -nostdin -v error -f lavfi -i sine=frequency={hertz}:duration={seconds} "
       f"-ac 2 -ar 48000 -af volume=4 /tmp/wmtest/{name}.wav")
    sh(BUS + f"setsid paplay --device={sink} {name}.wav > /dev/null 2>&1 < /dev/null &")


def quiet():
    sh("pkill -x paplay; true")


def wait_card(mark, seconds=30):
    return seen("recorded:card", mark, seconds) and seen("recorded:picture", mark, 10)


def moov_first(path):
    """Whether the file has its index before its pictures (rewritten as an ordinary MP4 at the end)."""
    out = sh(f'python3 -c "import sys; d = open(sys.argv[1], \'rb\').read(); print(d.find(b\'moov\'), d.find(b\'mdat\'), d.find(b\'moof\'))" "{path}"').split()
    moov, mdat, moof = (int(n) for n in out) if len(out) == 3 else (-1, -1, -1)
    return 0 < moov < mdat and moof == -1


def pictures_with(path, box, rgb, tolerance=45):
    """(pictures, pictures with some pixel near the colour, the most such pixels) within box (x, y, width, height)."""
    x, y, w, h = box
    out = sh(f'ffmpeg -nostdin -v error -i "{path}" -vf crop={w}:{h}:{x}:{y} -f rawvideo -pix_fmt rgb24 - '
             f'| python3 /tmp/wmtest/pixels.py {w} {h} {rgb[0]} {rgb[1]} {rgb[2]} {tolerance}').split()
    return tuple(int(n) for n in out) if len(out) == 3 else (0, 0, 0)


# the chooser's buttons on a 1280x800 screen (region.rs): a recording's first row, then the row under it
TOOL = {name: (232 + 102 * i, 27) for i, name in enumerate(("area", "window", "screen", "sound", "mic", "pointer", "clicks", "fps", "cancel"))}
TOOL.update(picture=(589, 63), video=(691, 63), record=(805, 63))


def tool(name):
    x, y = TOOL[name]
    vm.move(x, y)
    nap(0.3)
    vm.click(x, y)
    nap(0.6)


def close_programs():
    sh('pkill -f "[c]olours.py"; true')
    quiet()


def colours_window(*args):
    sh(ENV + f" setsid python3 -u colours.py {' '.join(str(a) for a in args)} > colours.out 2>&1 < /dev/null &")
    wait_for(lambda: "colours size" in sh("cat /tmp/wmtest/colours.out 2>/dev/null"), 20)
    nap(2)
