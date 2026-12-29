# session: start-compositor-shell.sh
# shell: compositor
# Recording the whole screen with Super+Alt+R: the count on the screen, the taskbar's sign with the time, the same key
# stops, the card with the first picture, and the file itself: its name and folder, H.264 yuv420p at the screen's size,
# 30 a second, the computer's sound and not the microphone, the colours changing as the window on the screen did, the
# index at the front, nothing else left in the folder. Escape during the count records nothing.
# NOT TESTED: a graphics card's encoder (the machine draws and encodes in software), a screen with an odd side.
import time
from recording import *

try:
    clear(); settings('')
    sh('wl-copy --clear 2>/dev/null; true')
    colours_window('maximized')
    vm.move(1000, 200); nap(1)
    mark = len(events())
    # three seconds are counted before it records
    began = time.time() + 3
    key('meta_l', 'alt', 'r')
    check("the count shows on the screen", wait_for(lambda: any(l.startswith("record count") for l in status()), 3), status())
    shot('1880-count')
    check("and no file yet has anything in it", all(sh(f'stat -c %s "{f}"').strip() == '0' for f in files()), files())
    check("then it records", recording(8), (status(), journal()))
    check("the taskbar says so, with the time", seen("recording:Recording 0:0", mark, 5), said("recording", mark))
    tone(440, 'tone440')
    nap(6)
    shot('1881-recording')
    # the file is written as it goes, sound or not: what a crash now would leave already has most of it
    so_far = probe(files()[-1])["frames"] if files() else 0
    check("most of it is on the disk while it runs", so_far >= 90, so_far)
    ran = time.time() - began
    key('meta_l', 'alt', 'r')
    check("the same key stops it", idle(), (status(), journal()))
    quiet()
    check("the card comes with the first picture", wait_card(mark), said("recorded", mark))
    nap(1); shot('1882-card')
    check("the sign goes", wait_for(lambda: said("recording:", mark)[-1:] == ["recording:off"], 5), said("recording", mark)[-4:])
    found = files()
    check("one file in Videos, Screen recordings, named by the day and time",
          len(found) == 1 and re.search(r"/Screen recording \d{4}-\d\d-\d\d \d\d-\d\d-\d\d\.mp4$", found[0]), found)
    check("nothing else is left there", left_over() == [], left_over())
    path = found[0]
    p = probe(path)
    v, a = p["video"], p["audio"]
    check("H.264, yuv420p, the screen's size", (v.get("codec_name"), v.get("pix_fmt"), v.get("width"), v.get("height")) == ("h264", "yuv420p", 1280, 800), v)
    check("30 pictures a second", v.get("r_frame_rate") == "30/1" and abs(p["frames"] - 30 * p["seconds"]) <= 8, (v.get("r_frame_rate"), p["frames"], p["seconds"]))
    check("about as long as it ran", abs(p["seconds"] - ran) <= 1.5, (p["seconds"], ran))
    check("with the computer's sound as AAC", a.get("codec_name") == "aac" and loudness(path, 440) > -40, (a.get("codec_name"), loudness(path, 440)))
    check("the whole of it decodes", decodes(path), path)
    check("its index is at the front", moov_first(path), path)
    changes = timeline(path, 640, 300)
    check("the colours change as the window's did, one after another", in_turn(changes), changes)
    frame(path, 0.5, '1883-frame-0')
    check("the taskbar is in the picture", not near(colour('1883-frame-0', 640, 776), RED, 60), colour('1883-frame-0', 640, 776))
    check("no count in the file", which(colour('1883-frame-0', 640, 376)) is not None, colour('1883-frame-0', 640, 376))

    # Escape during the count: nothing is kept
    mark = len(events())
    key('meta_l', 'alt', 'r'); nap(0.3)
    key('esc')
    check("Escape during the count gives it up", idle(10), (status(), journal()))
    nap(3)
    check("and no file is made", files() == found and left_over() == [], (files(), left_over()))
    check("and no card comes", not said("recorded:card", mark), said("recorded", mark))
finally:
    close_programs()
check("no panic", "panicked" not in journal(), journal())
