# session: none
# The clock's card. A click on the clock (1240, 776 on the test screen, as test 85 has it) opens the month (the shell
# logs `clock:opened`); Page Down and Page Up change the month (the picture of the card changes and comes back); Escape
# closes it (`clock:closed`). The focus timer: a one-minute run, typed into the length field, starts (`focus:started:1`),
# turns do not disturb on (its file under ~/.local/state/zohara/do-not-disturb) and keeps the run in ~/.local/state/
# zohara/focus-timer (length=60). At the end the shell logs `focus:ended`, and do not disturb is off again. A 15 minute
# run stopped with Stop is also off again.
# The card logs where it and its timer's controls are (`clock:at name=x,y,w,h`): the clicks go there, and the card must
# stand in the middle of the screen.
# NOT TESTED: the minutes left on the clock (1255-running.png is saved to look at), the week numbers and first-day buttons, the notice's text, a shell restart during a run (the file is read,
# the restart is not done), a clock change while a run goes, the names of the days in another locale, midnight.
import subprocess
from drive import HERE, ENV, SHOTS

CLOCK = (1240, 776)
DND = '$HOME/.local/state/zohara/do-not-disturb'
RUN = '$HOME/.local/state/zohara/focus-timer'
CARD = '530x450+750+298'  # the corner by the clock, where the card is drawn

# splitlines: with split('\n') the empty last piece was counted, and the first new line after a mark was never seen
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
text = lambda path: sh(f'cat {path} 2>/dev/null').strip()
dnd_on = lambda: sh(f'test -f {DND} && echo on || echo off').strip() == 'on'

def seen(word, mark, seconds=6):
    for _ in range(int(seconds * 4)):
        if any(e.startswith(word) for e in events()[mark:]):
            return True
        nap(0.25)
    return False

def places(mark):
    """The card's controls as the last `clock:at` line since `mark` has them: name -> (x, y, w, h)."""
    nap(0.8)
    lines = [e for e in events()[mark:] if e.startswith('clock:at ')]
    return {n: tuple(map(int, v.split(','))) for n, v in (p.split('=') for p in lines[-1].split()[1:])} if lines else {}

def press(name, mark):
    at = places(mark).get('clock-' + name)
    if at is None:
        check(f"the card says where its '{name}' control is", False, events()[mark:][-5:])
        return
    click(at[0] + at[2] // 2, at[1] + at[3] // 2)

def changed(a, b):
    """Pixels that differ inside the card's area of two pictures."""
    crops = []
    for name in (a, b):
        out = f'{SHOTS}/125-{name}.png'
        subprocess.run(['magick', f'{SHOTS}/{name}.png', '-crop', CARD, '+repage', out])
        crops.append(out)
    r = subprocess.run(['magick', 'compare', '-metric', 'AE', '-fuzz', '4%', crops[0], crops[1], 'null:'],
                       capture_output=True, text=True)
    return float((r.stderr.split() or ['1e9'])[0])

# a Plasma session on another console answers for notifications: it is stopped, and ours started to take the name
user = 'export XDG_RUNTIME_DIR=/run/user/1000; '
try:
    sh(user + 'systemctl --user stop plasma-plasmashell.service'); nap(2)
    session('sh /tmp/wmtest/start-compositor-shell.sh', shell=True)
    sh(f'rm -f {DND} {RUN} ~/.config/zohara/compositor.toml; true'); nap(2)
    vm.move(900, 300); nap(1)
    shot('1250-rest')

    mark = len(events())
    click(*CLOCK)
    check("a click on the clock opens the card", seen('clock:opened', mark, 4), events()[mark:][-5:])
    nap(1)
    shot('1251-card')
    x, y, w, h = places(mark).get('clock-card', (0, 0, 0, 0))
    # the screen is 1280x800 and the bar takes 48 of it: the card ends 8 from the right and from the bar
    check("the card is drawn in the corner by the clock",
          changed('1250-rest', '1251-card') > 3000 and abs(x + w - 1272) < 4 and abs(y + h - 744) < 4,
          (changed('1250-rest', '1251-card'), (x, y, w, h)))

    key('pgdn'); nap(1)
    shot('1252-next')
    check("Page Down shows the next month", changed('1251-card', '1252-next') > 300, changed('1251-card', '1252-next'))
    key('pgup'); nap(1)
    shot('1253-back')
    check("Page Up brings the first picture back", changed('1251-card', '1253-back') < 60,
          changed('1251-card', '1253-back'))

    mark = len(events())
    key('esc')
    check("Escape closes the card", seen('clock:closed', mark, 3), events()[mark:][-5:])

    # a one-minute run, typed
    mark = len(events())
    click(*CLOCK)
    seen('clock:opened', mark, 3); nap(1)
    shot('1254-card')
    press('own', mark)
    typ('1')
    press('start', mark)
    check("a typed one-minute run starts", seen('focus:started:1', mark, 4), events()[mark:][-5:])
    check("do not disturb is on while it runs", dnd_on(), sh(f'ls -la {DND} 2>&1'))
    check("the run is kept in its file as one minute", 'length=60' in text(RUN), text(RUN))
    shot('1255-running')

    check("the run ends with a notice in the log", seen('focus:ended', mark, 80), events()[mark:][-5:])
    check("the notice comes up once do not disturb is off", seen('notifications:popup:', mark, 6), events()[mark:][-6:])
    check("do not disturb is back as it was (off)", not dnd_on(), sh(f'ls -la {DND} 2>&1'))
    check("the run's file is gone", text(RUN) == '', text(RUN))
    shot('1256-ended')

    # a 15 minute run, stopped with Stop. The card of the first run is still open: a click on the clock would only close it
    key('esc'); nap(1)
    mark = len(events())
    click(*CLOCK)
    seen('clock:opened', mark, 3); nap(1)
    press('15', mark)
    check("the 15 minute run starts", seen('focus:started:15', mark, 4), events()[mark:][-5:])
    check("do not disturb is on for it", dnd_on(), sh(f'ls -la {DND} 2>&1'))
    shot('1257-fifteen')
    press('stop', mark)
    check("Stop ends the run", seen('focus:stopped', mark, 4), events()[mark:][-5:])
    check("do not disturb is off after Stop", not dnd_on(), sh(f'ls -la {DND} 2>&1'))
    key('esc')

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    sh(user + 'systemctl --user start plasma-plasmashell.service')
    sh(f'rm -f {DND} {RUN}; true')
