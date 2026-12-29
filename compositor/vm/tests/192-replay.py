# session: start-compositor-shell.sh
# shell: compositor
# Instant replay: off unless chosen; with `[recording] replay` it keeps the last seconds in memory with a sign on the
# taskbar, Super+Alt+G (or the sign's Save) makes a file of them, two saves at once make two files; the pieces stay few; a
# recording runs beside it; the lock throws them away and it starts again after; the sign's Off stops it for the session.
# NOT TESTED: a replay of two minutes, a screen being unplugged.
import os, time
from drive import HERE
from recording import *

token = open(os.path.join(HERE, 'guest', 'lock-test-token')).read().strip()
running = lambda: sh('pgrep -x zohara-lock').strip()
ON = '[recording]\nreplay = true\nreplay_seconds = 10\n'
pieces = lambda: int(sh('ls /run/user/1000/zohara-replay-*/piece*.ts 2>/dev/null | wc -l').strip() or 0)
folders = lambda: sh('ls -d /run/user/1000/zohara-replay-* 2>/dev/null; true').split()
replaying = lambda seconds=15: wait_for(lambda: any(l.startswith('replay on ') for l in status()) and recorders() >= 1, seconds, 0.25)

def saved(before, n=1, seconds=30):
    wait_for(lambda: len(files()) >= len(before) + n, seconds)
    nap(2)
    return [f for f in files() if f not in before]

def bar_click(word):
    """A click on a button of the taskbar's sign: the bar is 48 points at the foot of 800."""
    at = [e for e in events() if e.startswith(f"recording:{word} ")]
    x, y, w, h = map(int, at[-1].split()[1].split(","))
    vm.move(x + w // 2, 800 - 48 + y + h // 2); nap(0.3)
    vm.click(x + w // 2, 800 - 48 + y + h // 2); nap(1)

try:
    clear(); settings('')
    sh('sudo sh /tmp/wmtest/lock-test-pam.sh on')
    check("off unless chosen: nothing runs and there is no sign", status() == [] and recorders() == 0 and folders() == [], (status(), recorders(), folders()))
    mark = len(events())
    key('meta_l', 'alt', 'g'); nap(2)
    check("saving while it is off says so, and makes no file", any('replay is off' in e for e in said('recorded:note', mark)) and files() == [], (said('recorded', mark), files()))
    nap(9)

    colours_window('maximized')
    vm.move(900, 300)
    tone(440, 'tone440', seconds=120); nap(1)
    mark = len(events())
    settings(ON)
    check("chosen, it runs", replaying(), (status(), journal()))
    check("with its sign on the taskbar", seen('recording:Replay 10 s', mark, 5), said('recording', mark))
    nap(2); shot('1920-replaying')
    check("and no file until asked", files() == [], files())
    nap(2)

    before = files(); mark = len(events())
    key('meta_l', 'alt', 'g')
    new = saved(before)
    check("Super+Alt+G saves a file", len(new) == 1 and re.search(r'/Replay \d{4}-\d\d-\d\d \d\d-\d\d-\d\d\.mp4$', new[0]), new)
    p = probe(new[0])
    # whole pieces of a second: what is kept, and up to a second more
    check("of what there was so far", 3.0 <= p["seconds"] <= 11.5 and (p["video"].get("codec_name"), p["video"].get("width"), p["video"].get("height")) == ("h264", 1280, 800), (p["seconds"], p["video"]))
    check("and the card comes", wait_card(mark), said('recorded', mark))
    nap(1); shot('1921-card')

    nap(14)
    check("the pieces kept stay few", 8 <= pieces() <= 14, pieces())
    before = files()
    key('meta_l', 'alt', 'g'); key('meta_l', 'alt', 'g')
    new = saved(before, 2)
    check("two saves at once make two files", len(new) == 2 and new[0] != new[1], new)
    for i, path in enumerate(new[:2]):
        p = probe(path)
        check(f"save {i + 1}: about the last ten seconds", 9.0 <= p["seconds"] <= 12.0, p["seconds"])
        check(f"save {i + 1}: whole, with sound, its index at the front", decodes(path) and p["audio"].get("codec_name") == "aac" and loudness(path, 440) > -40 and moov_first(path),
              (p["audio"].get("codec_name"), loudness(path, 440)))
    found = timeline(new[0], 640, 300)
    check("the colours change as they did, one after another", in_turn(found), found)
    check("nothing else is left in the folder", left_over() == [], left_over())
    nap(9)

    # a recording beside the replay
    before = files()
    key('meta_l', 'alt', 'r')
    check("a recording runs beside the replay", recording(12) and any(l.startswith('replay on') for l in status()) and recorders() == 2, (status(), recorders()))
    nap(4); shot('1923-both')
    key('meta_l', 'alt', 'r')
    new = saved(before)
    check("its stop leaves the replay running", len(new) == 1 and 'Screen recording' in new[0] and wait_for(lambda: recorders() == 1, 15) and replaying(2), (new, status(), recorders()))
    nap(9)

    mark = len(events())
    bar_click('save-at')
    new = saved(before, 2)
    check("the sign's Save saves too", len(new) == 2 and '/Replay ' in new[-1] and said('recording:save', mark), (new, said('recording', mark)))
    nap(9)

    # the lock: nothing is kept over it
    key('meta_l', 'l'); nap(5)
    check("the lock stops the replay and throws the pieces away", running() != '' and wait_for(lambda: recorders() == 0 and folders() == [], 15), (recorders(), folders(), status()))
    before = files(); key('meta_l', 'alt', 'g'); nap(2)
    check("and nothing can be saved there", files() == before, files())
    unlocked_at = time.time()
    typ(token); key('ret'); nap(3)
    check("unlocked, it starts again, empty", running() == '' and replaying(20), (status(), journal()))
    nap(2); before = files(); key('meta_l', 'alt', 'g')
    pressed = time.time()
    new = saved(before)
    # nothing longer than the time since the unlock (and the moment the save waits) can be in it
    most = pressed - unlocked_at + 2.5
    check("with nothing from before the lock", len(new) == 1 and probe(new[0])["seconds"] <= most, (new and probe(new[0])["seconds"], most))
    nap(9)

    bar_click('off-at')
    check("the sign's Off stops it", wait_for(lambda: status() == [] and recorders() == 0 and folders() == [], 15), (status(), recorders(), folders()))
    settings(ON + 'fps = 30\n')
    nap(3)
    check("and it stays off for the session though the settings say on", recorders() == 0, status())
    # an edit of the file's own switch wins
    settings('[recording]\nreplay = false\n')
    settings(ON)
    check("switched off and on again in the file, it runs", replaying(20), (status(), journal()))
    mark = len(events())
    settings('[recording]\nreplay = true\nreplay_seconds = 20\n')
    check("a changed length restarts it with that length", seen('recording:Replay 20 s', mark, 20), said('recording', mark))

    # a replay that breaks says so once and stays off; it does not try for ever
    nap(2); mark = len(events())
    sh('pkill -9 -x zohara-record')
    check("a broken replay says so", seen('recorded:note Instant replay stopped', mark, 15), said('recorded', mark))
    nap(40)
    check("once, and stays off", recorders() == 0 and len(said('recorded:failed', mark)) == 1 and status() == [], (recorders(), said('recorded', mark), status()))
    settings(ON)
    check("until the file is changed", replaying(20), (status(), journal()))
finally:
    close_programs()
    sh('sudo sh /tmp/wmtest/lock-test-pam.sh off; pkill -9 -x zohara-lock; true')
    settings('')
check("no panic", "panicked" not in journal(), journal())
