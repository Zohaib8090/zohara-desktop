# session: start3.sh
# A wallpaper for each screen, from the settings file and from the control socket (what the wallpaper window sends), kept
# until the settings file changes. The second screen needs `ZVM_GPUS=2 vm.sh start`; without it those checks are left out.
# See 162-*.png first when a check fails. The pointer rests in the middle of the first screen and is in the picture:
# colours are read beside it.
cfg = '~/.config/zohara/compositor.toml'
kept = '~/.local/state/zohara/wallpaper.toml'
VIOLET, TEAL = (128, 64, 144), (0, 160, 160)
def near(name, x, y, rgb, slack=6):
    p = pixel(name, x, y)
    return len(p) == 6 and all(abs(int(p[i:i + 2], 16) - c) <= slack for i, c in zip((0, 2, 4), rgb))
def settings(text):
    sh(f'mkdir -p ~/.config/zohara && cat > {cfg}', text.encode()); nap(3.5)
SEND = 'import os, socket, sys; s = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM); s.sendto(sys.argv[1].encode(), os.environ["XDG_RUNTIME_DIR"] + "/zohara-control-" + os.environ["WAYLAND_DISPLAY"])'
def ask(line):
    sh(ENV + f" python3 -c '{SEND}' '{line}'"); nap(3)
now = lambda: [l.split('\t') for l in sh(ENV + ' cat $XDG_RUNTIME_DIR/zohara-wallpaper-$WAYLAND_DISPLAY').splitlines()]
names = [m for m in re.findall(r'zohara-session: screen (\S+) \d+x\d+', sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager'))]
first = names[0]
sh('pkill -f "[w]in.py"'); nap(1.5)
try:
    settings(f'[appearance]\nwallpaper = "/tmp/wmtest/wall/violet.jpg"\n[wallpapers."{first}"]\npicture = "/tmp/wmtest/wall/plasma"\n')
    shot('162-first'); check("the named screen has its own picture", near('162-first', 1000, 600, TEAL), (names, pixel('162-first', 1000, 600)))
    if SECOND_CARD:
        shot_card('162-second', 'gpu2'); check("the other has the picture for every screen", near('162-second', 800, 600, VIOLET), pixel('162-second', 800, 600))
    check("the shell is told what each screen shows", any(l[0] == first and l[1] == 'fill' and l[2].endswith('/plasma') for l in now()), now())
    ask(f'wallpaper {first} fit /tmp/wmtest/wall/violet.jpg'); shot('162-asked')
    check("a choice by hand is seen at once", near('162-asked', 1000, 600, VIOLET), pixel('162-asked', 1000, 600))
    check("and is kept in a file of its own", 'violet.jpg' in sh(f'cat {kept}'), sh(f'cat {kept}'))
    check("the settings file is left alone", 'violet.jpg' in sh(f'head -2 {cfg}') and 'fit' not in sh(f'cat {cfg}'), sh(f'cat {cfg}'))
    ask(f'wallpaper {first} - /tmp/wmtest/wall/broken.png'); shot('162-broken')
    check("a file that is no picture leaves the screen as it is", near('162-broken', 1000, 600, VIOLET), pixel('162-broken', 1000, 600))
    check("and does not stay chosen", 'broken.png' not in sh(f'cat {kept}') and 'violet.jpg' in sh(f'cat {kept}') and any(l[0] == first and l[2].endswith('/violet.jpg') for l in now()), (sh(f'cat {kept}'), now()))
    ask('wallpaper reset'); shot('162-reset'); check("reset goes back to the settings file", near('162-reset', 1000, 600, TEAL), pixel('162-reset', 1000, 600))
    ask(f'wallpaper * fill /tmp/wmtest/wall/violet.jpg'); shot('162-every'); check("a choice for every screen counts on the named one too", near('162-every', 1000, 600, VIOLET), pixel('162-every', 1000, 600))
    settings('[appearance]\nwallpaper = "/tmp/wmtest/wall/plasma"\n'); shot('162-file'); check("a changed settings file wins over the choice by hand", near('162-file', 1000, 600, TEAL), pixel('162-file', 1000, 600))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3"); check("no panic", errs.strip() == '', errs)
    # a picture chosen by hand whose file is gone at the next start must not leave the screen without a wallpaper
    sh('cp /tmp/wmtest/wall/violet.jpg /tmp/zd-gone.jpg'); ask('wallpaper * fill /tmp/zd-gone.jpg'); sh('rm /tmp/zd-gone.jpg')
    session('sh /tmp/wmtest/start3.sh', keep_choices=True); sh('pkill -f "[w]in.py"'); nap(3); shot('162-gone')
    check("a chosen picture that is gone at the next start gives way to the settings file", near('162-gone', 1000, 600, TEAL), (pixel('162-gone', 1000, 600), now()))
finally:
    sh(f'rm -f {cfg} {kept} /tmp/zd-gone.jpg')
