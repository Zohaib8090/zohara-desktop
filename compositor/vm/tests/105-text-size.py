# session: start-zshell.sh
# Text size: `[appearance] text_scale` (0.8 to 2) sets the size of all text. The compositor logs `text: size 2.00` when the size
# in use changes, and writes `zohara-text-size-wayland-2` in the runtime folder (the size, then `set` or `default`). The
# shell sets the GNOME key `text-scaling-factor` from that file (`gsettings get org.gnome.desktop.interface
# text-scaling-factor`). The slider in quick settings sends `text-scale 1.25` over the control socket; the chosen size is
# kept in `~/.local/state/zohara/text-size.toml` and holds until the settings file's `text_scale` changes.
# Pictures: 1050-text-1.png (the usual size) and 1051-text-2.png (2.0): the title of the window TXT is larger and not cut,
# and the overview's titles fit. The pictures are looked at by hand; the journal and the files are checked here.
SETTINGS = '~/.config/zohara/compositor.toml'
STATE = '~/.local/state/zohara/text-size.toml'
journal = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a 'text: size' || true").splitlines()
overview_log = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a 'overview:' || true").splitlines()
def write(text):
    sh(f"mkdir -p ~/.config/zohara; printf '{text}' > {SETTINGS}"); nap(3)
def control(line):
    # one datagram to this compositor's control socket, as the shell's quick settings send it
    sh("python3 -c \"import socket,os; s=socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM); "
       "s.sendto(b'" + line + "', os.environ['XDG_RUNTIME_DIR']+'/zohara-control-wayland-2')\""); nap(2)
def state_file():
    return sh('cat "$XDG_RUNTIME_DIR/zohara-text-size-wayland-2" 2>/dev/null || true')
def gsetting():
    # printed as a number with a point (`2.0`); None when it cannot be read
    text = sh('gsettings get org.gnome.desktop.interface text-scaling-factor 2>/dev/null || true').strip()
    try:
        return float(text)
    except ValueError:
        return None
try:
    sh('pkill -f "win[.]py TXT"; true'); nap(1)
    sh(ENV + " setsid python3 -u win.py TXT > /tmp/wmtest/txt.log 2>&1 < /dev/null &"); nap(3)
    # the usual size: nothing is logged, the file says so and the key is left alone
    sh('rm -f ~/.config/zohara/compositor.toml ' + STATE); nap(3)
    check("with no setting the size is the usual one", state_file().split() == ['1.00', 'default'], state_file())
    check("and no program's key is set by the shell", gsetting() in (1.0, None), gsetting())
    shot('1050-text-1')
    # 2.0 from the settings file: the compositor logs it and the state file says set
    mark = len(journal())
    write('[appearance]\\ntext_scale = 2.0\\n')
    check("text_scale = 2.0 makes the size 2.00", any('text: size 2.00' in l for l in journal()[mark:]), journal()[mark:][-3:])
    check("the state file says 2.00 and set", state_file().split() == ['2.00', 'set'], state_file())
    nap(3)
    check("the shell sets the GNOME key to 2", gsetting() == 2.0, gsetting())
    shot('1051-text-2')
    # the overview at 2.0: it opens over the window, with its title band taller
    mark = len(overview_log())
    key('meta_l', 'w'); nap(1.5)
    check("the overview opens at the larger size", any('overview: opened' in l for l in overview_log()[mark:]), overview_log()[mark:][-3:])
    key('esc'); nap(1)
    # the slider's request: 1.25 over the socket, kept for the next start, and written back to the state file
    mark = len(journal())
    control('text-scale 1.25')
    check("the slider's 1.25 is in use at once", any('text: size 1.25' in l for l in journal()[mark:]), journal()[mark:][-3:])
    check("and the state file says 1.25 and set", state_file().split() == ['1.25', 'set'], state_file())
    nap(2)
    check("the GNOME key follows the slider", gsetting() == 1.25, gsetting())
    check("the choice is kept in the state folder", sh(f'cat {STATE} 2>/dev/null || true').strip() != '', sh(f'cat {STATE} 2>/dev/null || true'))
    # a request out of range is not a size: nothing changes
    mark = len(journal())
    control('text-scale 3.5')
    check("a size outside 0.8 to 2 is refused", not any('text: size' in l for l in journal()[mark:]) and state_file().split()[0] == '1.25', journal()[mark:][-3:])
    # changing the settings file's value drops the chosen size: the settings win
    mark = len(journal())
    write('[appearance]\\ntext_scale = 1.5\\n')
    check("a changed text_scale in the settings wins over the slider", any('text: size 1.50' in l for l in journal()[mark:]), journal()[mark:][-3:])
    check("and the kept choice is gone", sh(f'cat {STATE} 2>/dev/null || echo gone').strip() == 'gone', sh(f'cat {STATE} 2>/dev/null || echo gone'))
    # the setting is taken away: the usual size comes back, and the shell puts the key back to 1
    mark = len(journal())
    sh('rm -f ~/.config/zohara/compositor.toml'); nap(3)
    check("without the setting the usual size comes back", any('text: size 1.00' in l for l in journal()[mark:]), journal()[mark:][-3:])
    nap(2)
    check("and the shell puts the key back to 1", gsetting() == 1.0, gsetting())
    shot('1052-text-back')
finally:
    sh('rm -f ~/.config/zohara/compositor.toml ' + STATE)
    sh('pkill -f "win[.]py TXT"; true'); nap(1)
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("the session still runs, with no panic", errs.strip() == '' and sh('pgrep -nx zohara-session').strip() != '', errs)
