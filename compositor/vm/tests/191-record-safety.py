# session: none
# What a recording must not do, and how it ends: only the person starts one; a window kept out of captures is dark in it
# and cannot be chosen; the administrator password dialog is not in it; the lock, a sleep (a stand-in logind), another
# console, a change of the screen's size and the recorder's own death each end it with a file that plays; a disk with
# little room refuses it, one that fills stops it with a message; Ctrl+Alt+Backspace (the desktop's own way out)
# finishes the file properly, and a session that is killed leaves one that plays.
# NOT TESTED: a real sleep and wake, a screen being unplugged (two screens), the sign-in screen's "Sign out".
import os, time
import drive
from drive import HERE
from recording import *

token = open(os.path.join(HERE, 'guest', 'lock-test-token')).read().strip()
running = lambda: sh('pgrep -x zohara-lock').strip()
SMALL = '/home/tester/smalldisk'
status_or_journal = lambda: (status(), journal())

def start(mark_name, extra=None):
    """Starts a recording of the screen with the key, and waits until it runs."""
    key('meta_l', 'alt', 'r')
    check(f"{mark_name}: it records", recording(12), status_or_journal())
    nap(3)

def ended(before, mark_name, seconds=40):
    """The recording ended by itself: the newest file, which plays."""
    done = wait_for(lambda: len(files()) > len(before) and recorders() == 0 and not any(l.startswith('record ') for l in status()), seconds)
    new = [f for f in files() if f not in before]
    path = new[-1] if new else ''
    check(f"{mark_name}: the recording ends by itself", done and path, (files(), status(), journal()))
    p = probe(path)
    check(f"{mark_name}: and the file plays", p["video"].get("codec_name") == "h264" and p["frames"] > 45 and decodes(path), (p["video"], p["seconds"], p["frames"]))
    return path

def admin_bright(path, at, name):
    frame(path, at, name)
    r = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-crop', '380x700+0+0', '+repage', '-format', '%[fx:mean*255]', 'info:'], capture_output=True, text=True)
    return float(r.stdout or -1)

try:
    sh('rm -rf /tmp/zl; mkdir -p /tmp/zl ~/.config/zohara; dbus-daemon --session --address=unix:path=/tmp/zl/bus --fork >/dev/null')
    sh('setsid python3 -u /tmp/wmtest/fake_logind.py unix:path=/tmp/zl/bus /tmp/zl/logind.log /tmp/zl/logind.fifo > /tmp/zl/logind.err 2>&1 < /dev/null &')
    nap(1)
    session('sh /tmp/wmtest/start-compositor-shell.sh', ['ZOHARA_LOGIND_BUS=unix:path=/tmp/zl/bus'], shell=True)
    clear(); settings('[recording]\ncountdown = 0\ncomputer_sound = false\n')
    sh('sudo sh /tmp/wmtest/lock-test-pam.sh on; sudo sh /tmp/wmtest/lock-test-pam.sh on polkit-1')
    colours_window('maximized')
    vm.move(900, 300); nap(1)

    # only the person: another program asking the compositor starts nothing
    for word in ('record-pick', 'replay on', 'replay-save', 'record-stop'):
        code = (f"import os,socket; socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM).sendto(b'{word}', "
                "os.environ['XDG_RUNTIME_DIR']+'/zohara-control-'+os.environ['WAYLAND_DISPLAY'])")
        sh(ENV + f' python3 -c "{code}"')
    nap(2); shot('1910-asked')
    check("a program's ask starts nothing and opens nothing", status() == [] and recorders() == 0 and 'another program' in journal() and which(colour('1910-asked', 640, 27)) is not None,
          (status(), recorders(), colour('1910-asked', 640, 27), journal()))
    mark = len(events())
    code = ("import os,socket; f='/tmp/wmtest/Screen recording forged.mp4'; open(f,'w').write('x'); m=os.stat(f); "
            "line=['record','saved',f,'/tmp/wmtest/zohara-recording-thumb-x.png','1','%d %d %d %d'%(m.st_dev,m.st_ino,m.st_size,int(m.st_mtime)),'','1','recording']; "
            "socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM).sendto('\\x00'.join(line).encode(), os.environ['XDG_RUNTIME_DIR']+'/zohara-shell-'+os.environ['WAYLAND_DISPLAY']+'.sock')")
    sh(ENV + f' python3 -c "{code}"'); nap(2)
    check("another program's report of a recording is refused", seen('recorded:refused', mark, 2) and not said('recorded:card', mark), said('recorded', mark))

    # a window kept out of captures
    settings('[recording]\ncountdown = 0\ncomputer_sound = false\n[window_rules]\n"*" = { title = "COLOURS", hide_from_capture = true }\n')
    before = files(); start('hidden'); key('meta_l', 'alt', 'r')
    path = ended(before, 'hidden')
    frame(path, 1.0, '1911-hidden')
    check("a hidden window is dark in the recording, the rest is there", near(colour('1911-hidden', 640, 300), (20, 20, 23), 12), colour('1911-hidden', 640, 300))
    nap(9)
    mark = len(events()); before = files()
    key('meta_l', 'shift', 'r'); nap(1); tool('window'); vm.move(640, 300); vm.click(640, 300); nap(2); shot('1912-refused')
    check("and it cannot be chosen to record", recorders() == 0 and files() == before and seen('recorded:failed', mark, 3) and any('kept out' in e for e in said('recorded:note', mark)),
          (said('recorded', mark), files()))
    nap(9)

    # the administrator password dialog; a window once hidden stays so, so the test window is started again
    settings('[recording]\ncountdown = 0\ncomputer_sound = false\n')
    close_programs(); nap(1); colours_window('maximized')
    vm.move(900, 300); nap(1)
    before = files(); start('password')
    shot('1913-rest')
    key('meta_l', 'r'); nap(3); typ('pkexec true'); key('ret'); nap(4); shot('1913-asked')
    on_screen = lambda n: float(subprocess.run(['magick', f'{SHOTS}/{n}.png', '-crop', '380x700+0+0', '+repage', '-format', '%[fx:mean*255]', 'info:'], capture_output=True, text=True).stdout or -1)
    check("the password dialog is up and dims the screen", on_screen('1913-asked') < on_screen('1913-rest') * 0.75, (on_screen('1913-rest'), on_screen('1913-asked')))
    nap(2); key('esc'); nap(2)
    key('meta_l', 'alt', 'r')
    path = ended(before, 'password')
    seconds = probe(path)["seconds"]
    levels = [admin_bright(path, at, f'1914-admin-{i}') for i, at in enumerate(seconds * k / 12 for k in range(1, 12))]
    # the window's three colours differ in brightness; dimmed, each would be under half
    check("neither the dialog nor its dim is in the recording", min(levels) > on_screen('1913-rest') * 0.6, (levels, on_screen('1913-rest'), on_screen('1913-asked')))
    nap(9)

    # the lock
    before = files(); mark = len(events()); start('lock')
    key('meta_l', 'l'); nap(4)
    path = ended(before, 'lock')
    check("lock: the screen is locked", running() != '', journal())
    check("lock: no card over the lock", not said('recorded:card', mark), said('recorded', mark))
    found = colours_over_time(path, 640, 300, [probe(path)["seconds"] - 0.2], '1915-last')
    frame(path, probe(path)["seconds"] - 0.2, '1915-end')
    check("lock: nothing of the lock screen is in the file: its end is the window or black",
          found[0] is not None or near(colour('1915-end', 640, 300), (0, 0, 0), 12), colour('1915-end', 640, 300))
    before = files(); key('meta_l', 'alt', 'r'); nap(2)
    check("lock: none can be started while locked", recorders() == 0 and files() == before, (files(), status()))
    typ(token); key('ret'); nap(4)
    check("lock: unlocked", running() == '', running())

    # a sleep
    before = files(); start('sleep')
    sh("echo sleep > /tmp/zl/logind.fifo"); nap(4)
    path = ended(before, 'sleep')
    sh("echo wake > /tmp/zl/logind.fifo"); nap(2)
    typ(token); key('ret'); nap(4)
    check("sleep: unlocked after it", running() == '', running())

    # another console in front
    before = files(); start('console')
    sh('sudo chvt 1'); nap(4); sh('sudo chvt 3'); nap(3)
    ended(before, 'console')

    # the screen's size changes (its scale)
    before = files(); start('size')
    settings('[display]\nscale = 1.25\n[recording]\ncountdown = 0\ncomputer_sound = false\n')
    path = ended(before, 'size')
    check("size: the file keeps the size it began with", (probe(path)["video"].get("width"), probe(path)["video"].get("height")) == (1280, 800), probe(path)["video"])
    settings('[recording]\ncountdown = 0\ncomputer_sound = false\n')

    # the recorder dies: the compositor still hands over what was written
    before = files(); mark = len(events()); start('crash'); nap(2)
    sh('pkill -9 -x zohara-record'); nap(5)
    path = ended(before, 'crash')
    check("crash: and it is said on the card", any('stopped unexpectedly' in e for e in said('recorded:note', mark)), said('recorded', mark))
    settings('[recording]\ncountdown = 0\n')
    before = files(); start('both'); nap(4)
    sh('pkill -9 -x zohara-record; pkill -9 -x ffmpeg'); nap(5)
    new = [f for f in files() if f not in before]
    p = probe(new[-1]) if new else {"frames": 0, "video": {}, "seconds": 0}
    check("both killed outright: what was written plays, with sound, all but the last moments",
          new and p["frames"] > 120 and p["video"].get("codec_name") == "h264" and p["audio"].get("codec_name") == "aac", (new, p["frames"], p["seconds"], p.get("audio")))
    nap(9)

    # little room: a small disk of its own
    sh(f'mkdir -p {SMALL}; sudo mount -t tmpfs -o size=200M,uid=1000,gid=1000 tmpfs {SMALL}; fallocate -l 140M {SMALL}/filler')
    settings(f'[recording]\ncountdown = 0\ncomputer_sound = false\nfolder = "{SMALL}"\nmin_free_mb = 100\n')
    mark = len(events())
    key('meta_l', 'alt', 'r'); nap(3); shot('1916-full')
    check("little room: it does not start, and says so", recorders() == 0 and seen('recorded:failed', mark, 3) and any('free space' in e for e in said('recorded:note', mark)),
          (said('recorded', mark), status()))
    check("little room: and leaves no file", sh(f'ls {SMALL}').split() == ['filler'], sh(f'ls -la {SMALL}'))
    nap(9)
    sh(f'rm {SMALL}/filler'); mark = len(events())
    key('meta_l', 'alt', 'r')
    check("filling disk: it records", recording(12), status_or_journal())
    nap(4)
    sh(f'fallocate -l 130M {SMALL}/filler')
    check("filling disk: it is stopped", wait_for(lambda: recorders() == 0, 30), status_or_journal())
    check("filling disk: and that is said", wait_card(mark) and any('nearly full' in e for e in said('recorded:note', mark)), said('recorded', mark))
    shot('1917-filled')
    path = sh(f'ls {SMALL}/*.mp4').strip().split('\n')[-1]
    p = probe(path)
    check("filling disk: the file plays", p["frames"] > 60 and decodes(path), (path, p["frames"], p["seconds"]))
    sh(f'sudo umount {SMALL}')
    nap(9)

    # sign-out by the desktop's own key: the file is finished properly
    settings('[recording]\ncountdown = 0\ncomputer_sound = false\n')
    before = files(); start('sign-out')
    key('ctrl', 'alt', 'backspace')
    check("sign-out: the session ends and the recorder with it", wait_for(lambda: sh('pgrep -f "[z]ohara-session --drm"').strip() == '' and recorders() == 0, 30), sh('pgrep -af zohara'))
    new = [f for f in files() if f not in before]
    check("sign-out: the file is whole, its index at the front", new and probe(new[-1])["frames"] > 60 and decodes(new[-1]) and moov_first(new[-1]),
          (new, new and probe(new[-1])["frames"]))

    # the session is killed outright (as logind ends one): what was written plays
    drive._prepared = True
    session('sh /tmp/wmtest/start-compositor-shell.sh', shell=True)
    colours_window('maximized'); settings('[recording]\ncountdown = 0\ncomputer_sound = false\n'); vm.move(900, 300)
    before = files(); start('killed')
    sh('sudo systemctl stop zt'); nap(5)
    new = [f for f in files() if f not in before]
    p = probe(new[-1]) if new else {"frames": 0, "seconds": 0}
    check("killed session: what was written plays", new and p["frames"] > 45 and recorders() == 0, (new, p["frames"], p["seconds"], recorders()))
finally:
    close_programs()
    sh(f'sudo umount {SMALL} 2>/dev/null; rm -rf {SMALL} 2>/dev/null; sudo sh /tmp/wmtest/lock-test-pam.sh off; sudo sh /tmp/wmtest/lock-test-pam.sh off polkit-1; '
       'pkill -9 -x zohara-lock; pkill -f "[f]ake_logind.py"; pkill -f "[d]bus-daemon --session --address=unix:path=/tmp/zl/bus"; true')
    settings('')
check("no panic", "panicked" not in sh("sudo journalctl -b --since -20min --no-pager | grep -a zohara | grep -a -i panicked; true"), "see the journal")
