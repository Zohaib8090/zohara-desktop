# session: start-zshell.sh
# Night light by the clock: `[night_light] schedule = "custom"` with from and to, and `"sunset"` without a place (19:00 to
# 07:00). The state is read from the file the compositor writes (`on` or `off`), as test 69 does; the VM's card has no
# colour table, so the colours and the fade (a minute for a schedule, a second by hand) are not seen here. The times are
# taken from the VM's own clock, so the test is the same at any hour. A hand choice (`night-light off` or `on`) holds until the
# next scheduled change; a file with a mistake is refused and the settings in use stay.
FILE = '$XDG_RUNTIME_DIR/zohara-night-light-$WAYLAND_DISPLAY'
cfg = '~/.config/zohara/compositor.toml'
state = lambda: sh(ENV + f' cat {FILE} 2>/dev/null').strip()
journal = lambda: sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager')
def ask(words):
    code = ("import os,socket,sys; s=socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM); "
            "s.sendto(sys.argv[1].encode(), os.environ['XDG_RUNTIME_DIR']+'/zohara-control-'+os.environ['WAYLAND_DISPLAY'])")
    sh(ENV + f' python3 -c "{code}" "{words}"'); nap(1)
def settings(text):
    sh(f'mkdir -p ~/.config/zohara && cat > {cfg}', text.encode()); nap(12)
def clock_minutes():
    hh, mm = map(int, sh('date +%H:%M').strip().split(':'))
    return hh * 60 + mm
def hhmm(minutes):
    return '%02d:%02d' % divmod(minutes % 1440, 60)
sh(f'rm -f {cfg}'); nap(2)
try:
    now = clock_minutes()
    settings(f'[night_light]\nschedule = "custom"\nfrom = "{hhmm(now - 2)}"\nto = "{hhmm(now + 120)}"\n')
    check("inside a custom window the night light is on within a few seconds", state() == 'on', state())
    ask('night-light off')
    check("a hand choice turns it off", state() == 'off', state())
    nap(12)
    check("and the hand choice holds until the next scheduled change", state() == 'off', state())
    settings(f'[night_light]\nschedule = "custom"\nfrom = "{hhmm(now + 60)}"\nto = "{hhmm(now + 120)}"\n')
    check("outside a custom window it is off", state() == 'off', state())
    settings(f'[night_light]\nschedule = "custom"\nfrom = "{hhmm(now - 120)}"\nto = "{hhmm(now - 60)}"\n')
    check("a window that ended is off too", state() == 'off', state())
    settings(f'[night_light]\nschedule = "custom"\nfrom = "{hhmm(now - 60)}"\nto = "{hhmm(now + 60)}"\n')
    check("a window across the clock now is on", state() == 'on', state())
    settings('[night_light]\nschedule = "sunset"\n')
    hour = clock_minutes() // 60
    expected = 'on' if hour >= 19 or hour < 7 else 'off'
    check("sunset without a place is 19:00 to 07:00", state() == expected, (state(), expected, hour))
    # a window that ends within two minutes: the hand choice "on" must give way to the schedule's "off" then
    end = clock_minutes() + 2
    settings(f'[night_light]\nschedule = "custom"\nfrom = "{hhmm(end - 60)}"\nto = "{hhmm(end)}"\n')
    ask('night-light on')
    check("a hand choice is on before the window ends", state() == 'on', state())
    for i in range(14):
        nap(10)
    check("and the next scheduled change takes over from it", state() == 'off', state())
    settings('[night_light]\nschedule = "always"\n')
    check("a schedule that is not one of the three is refused", 'settings not used' in journal() and 'schedule' in journal(), journal()[-300:])
    settings('[night_light]\nschedule = "off"\non = false\n')
    ask('night-light on')
    check("with no schedule, Super+N and the socket still switch it", state() == 'on', state())
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3"); check("no panic", errs.strip() == '', errs)
finally:
    sh(f'rm -f {cfg}'); nap(2)
    ask('night-light off')
