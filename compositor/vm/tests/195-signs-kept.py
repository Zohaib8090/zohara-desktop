# session: start-compositor-shell.sh
# shell: compositor
# sharing: on
# The signs of a share cannot be hidden or forged by another program: not through the files in the runtime folder, not by
# putting a surface over the taskbar or the small sign, and not by taking the place of the compositor's control socket
# (Stop still works). Another program's surface cannot lie over the picker either.
from sharing import *

AMBER = "B04D00"
SPOTS = [(x, 45) for x in range(520, 761, 6)]
RUN = "export XDG_RUNTIME_DIR=/run/user/1000; "

def signs():
    return [e for e in events() if e.startswith("sharing")]

def cover(where):
    sh("rm -f /tmp/wmtest/cover.out")
    sh(BUS + f"LD_PRELOAD=/usr/lib/libgtk4-layer-shell.so setsid python3 -u cover.py {where} > cover.out 2>&1 < /dev/null &")
    wait_for(lambda: "up" in sh("cat /tmp/wmtest/cover.out 2>/dev/null"), 20)
    nap(2)

def uncover():
    sh('pkill -f "[c]over.py"; true')
    nap(2)

def red(name, x, y):
    return near(colour(name, x, y), "E01010", 24)

def amber(name):
    shot(name)
    return any(near(colour(name, *p), AMBER) for p in SPOTS)

try:
    # nothing left of another test's recording settings
    sh("rm -f ~/.config/zohara/compositor.toml")
    check("the shell has a bar", wait_for(lambda: any(e.startswith("bar:mapped") for e in events()), 20), events()[-5:])

    # words in the files are not what the shell goes by
    sh(RUN + 'd=$(echo $XDG_RUNTIME_DIR/zohara-control-wayland-* | sed "s/.*zohara-control-//"); echo screen > $XDG_RUNTIME_DIR/zohara-sharing-$d; '
       'echo "record on 5 mic" > $XDG_RUNTIME_DIR/zohara-recording-$d')
    nap(3)
    check("a forged file makes no sign", not any(e.startswith(("sharing:S", "recording:Rec")) for e in events()), events()[-8:])

    # nothing of another program over the question
    check("a program's ask brings the picker", share(), (said(), journal()[-600:]))
    shot("1950-picker")
    cover("middle"); shot("1951-picker-covered")
    check("the other program's surface does not lie over the picker", not any(red("1951-picker-covered", x, 400) for x in (420, 500, 860)),
          [colour("1951-picker-covered", x, 400) for x in (420, 500, 860)])
    done, what = choose_screen()
    check("and the picker is worked as before", done and answered(0) and arriving(), (what, said()[-6:], journal()[-600:]))
    nap(2); shot("1952-covered-after")
    # beside the pointer, which lies in the middle
    check("with the picker gone the surface shows", red("1952-covered-after", 500, 400), colour("1952-covered-after", 500, 400))
    uncover()

    check("the taskbar names the share", wait_for(lambda: any(e.startswith("sharing:Sharing screen") for e in events()), 8), signs())
    sh(RUN + 'for f in $XDG_RUNTIME_DIR/zohara-sharing-wayland-*; do : > $f; done')
    nap(3)
    check("emptying the file leaves the sign", signs() and [e for e in signs() if not e.startswith(("sharing:at", "sharing-sign"))][-1].startswith("sharing:Sharing screen"), signs()[-6:])

    cover("foot")
    check("with a surface over the taskbar the small sign shows", wait_for(lambda: "sharing-sign:shown" in events(), 8), signs()[-6:])
    nap(1)
    check("and is seen", amber("1953-bar-covered") and red("1953-bar-covered", 640, 776), [colour("1953-bar-covered", 640, 776)])
    # the words take room: with them squeezed away the sign was hardly wider than its button
    wide = [x for x in range(300, 981, 4) if near(colour("1953-bar-covered", x, 36), AMBER)]
    check("with its words, not cut to nothing", wide and max(wide) - min(wide) > 220, (min(wide, default=0), max(wide, default=0)))
    mark = len(events())
    uncover()
    check("it goes when the taskbar is free again", seen("sharing-sign:hidden", mark, 8), signs()[-6:])

    cover("foot")
    nap(1)
    sh("rm -f /tmp/wmtest/cover.out")
    sh(BUS + "LD_PRELOAD=/usr/lib/libgtk4-layer-shell.so setsid python3 -u cover.py head > cover.out 2>&1 < /dev/null &")
    wait_for(lambda: "up" in sh("cat /tmp/wmtest/cover.out 2>/dev/null"), 20)
    nap(2)
    # the surface is there (under the sign and beside it), and the sign is over it
    check("a surface put where the small sign is lies under it", amber("1954-head-covered") and red("1954-head-covered", 640, 80),
          (colour("1954-head-covered", 640, 80), [colour("1954-head-covered", *p) for p in SPOTS[::6]]))
    uncover()

    # a shell that stopped is started again and is told of the share that runs
    mark = len(events())
    sh("pkill -9 -x zohara-shell")
    check("a shell started again shows the running share", seen("sharing:Sharing screen", mark, 25), events()[mark:][-8:])
    nap(3)

    # another program takes the place of the control socket: the shell's Stop does not go there
    sh(RUN + "cat > /tmp/wmtest/squat.py", b"""import glob, os, socket, time
path = glob.glob(os.environ['XDG_RUNTIME_DIR'] + '/zohara-control-wayland-*')[0]
os.unlink(path)
s = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
s.bind(path)
print('up', flush=True)
while True:
    print('got', s.recv(256).decode(), flush=True)
""")
    sh(RUN + "cd /tmp/wmtest; rm -f squat.out; setsid python3 -u squat.py > squat.out 2>&1 < /dev/null &")
    check("the other program holds the control socket's place", wait_for(lambda: "up" in sh("cat /tmp/wmtest/squat.out"), 10), sh("cat /tmp/wmtest/squat.out"))
    mark = len(events())
    click(*stop_place())
    check("Stop ends the share all the same", seen("sharing:stop", mark, 3) and wait_for(lambda: shared_file() == [], 5), (shared_file(), events()[mark:], sh("cat /tmp/wmtest/squat.out")))
    check("and the other program hears nothing of it", "share-stop" not in sh("cat /tmp/wmtest/squat.out"), sh("cat /tmp/wmtest/squat.out"))
finally:
    uncover()
    sh('pkill -f "[s]quat.py"; true')
    stop()
check("no panic", "panic" not in journal(), journal()[-600:])
