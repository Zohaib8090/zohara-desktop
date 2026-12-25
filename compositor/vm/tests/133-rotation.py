# session: start3.sh
# env: ZOHARA_SENSOR_BUS=unix:path=/tmp/zs/bus
# env: ZOHARA_TEST_PANEL=Virtual-1
# env: ZOHARA_ALLOW_SCREEN_CONFIG=1
# env: XDG_STATE_HOME=/tmp/zs/state
# Turning the built-in screen with the laptop, against a stand-in sensor service (guest/fake_sensor.py on a private bus):
# the VM has no accelerometer. The compositor logs "built-in screen turn _90" when the panel is turned (and "turn Normal"
# when it is turned back), and "rotation locked" or "rotation unlocked" on Super+O. The lock file is /tmp/zs/state/zohara/rotation.
# Checked here: a settled left-up turns the panel by 90; the turn is not written to the screens' memory; a flicker is not
# followed; an unrelated settings change does not turn it back, nor does a screen program changing the scale; Super+O keeps the turn while the sensor says normal, also after tablet mode went off and on again, and
# unlocking follows the sensor again; tablet mode off gives the settings' turn back; auto_rotate = "never" ignores it.
# Not checked here: the portrait layout in a screendump, a finger tap on a taskbar button after the turn (the uinput rig
# in ~/zohara-vm/touch-test would do it), the card (no shell runs here), that the lock survives a compositor restart (the
# file is read, not restarted), a missing sensor (no tile, nothing claimed: needs a start without the service), and real
# accelerometers and the meaning of left-up on real hardware.
import re
cfg = '~/.config/zohara/compositor.toml'
sensor_log = lambda: sh('cat /tmp/zs/sensor.log 2>/dev/null')
journal = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager 2>/dev/null")
turns = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager 2>/dev/null | grep -a 'built-in screen turn' || true").splitlines()
lock_file = lambda: sh('cat /tmp/zs/state/zohara/rotation 2>/dev/null').strip()
def tell(word):
    sh(f"echo '{word}' > /tmp/zs/sensor.fifo"); nap(0.8)
def write(text):
    sh(f"mkdir -p ~/.config/zohara && printf '{text}' > {cfg}"); nap(2.5)
def toggles(): return len(turns())
def last_turn(word):
    said = turns()
    return bool(said) and said[-1].endswith('built-in screen turn ' + word)

sh('rm -rf /tmp/zs; mkdir -p /tmp/zs/state ~/.config/zohara')
sh('dbus-daemon --session --address=unix:path=/tmp/zs/bus --fork >/dev/null')
sh('setsid python3 -u /tmp/wmtest/fake_sensor.py unix:path=/tmp/zs/bus /tmp/zs/sensor.log /tmp/zs/sensor.fifo > /tmp/zs/sensor.err 2>&1 < /dev/null &')
nap(2)
# tablet mode on from the settings, so that auto_rotate = "tablet" follows the sensor
write('[tablet]\\nmode = \\"on\\"\\n')
session('sh /tmp/wmtest/start3.sh', ['ZOHARA_SENSOR_BUS=unix:path=/tmp/zs/bus', 'ZOHARA_TEST_PANEL=Virtual-1', 'XDG_STATE_HOME=/tmp/zs/state', 'ZOHARA_ALLOW_SCREEN_CONFIG=1'])
try:
    check("the sensor is claimed while turning is wanted (tablet mode on)", wait_for(lambda: 'claim' in sensor_log(), 20), sensor_log())
    tell('orient left-up')
    check("a settled left-up turns the built-in screen by 90", wait_for(lambda: last_turn('_90'), 10), turns()[-3:])
    check("the turn is not written to the screens' memory", sh('test -e /tmp/zs/state/zohara/screens.toml && echo yes || echo no').strip() == 'no', sh('cat /tmp/zs/state/zohara/screens.toml'))

    # a flicker shorter than the hold is ignored (both said at once): the turn stays, and no turn is logged for it
    before = toggles()
    sh("echo 'orient bottom-up' > /tmp/zs/sensor.fifo; sleep 0.1; echo 'orient left-up' > /tmp/zs/sensor.fifo")
    nap(1.5)
    check("a flicker is not followed", toggles() == before, turns()[before:])

    # a settings change that has nothing to do with screens leaves the turned panel alone (it once turned it back to the
    # settings' turn, and the sensor's turn was then made again: two mode sets, and a second log line)
    before = toggles()
    write('[tablet]\\nmode = \\"on\\"\\n[windows]\\ndesktop_menu = false\\n')
    check("a settings change does not turn the panel back", toggles() == before, turns()[before:])

    # the same for a screen program (the displays panel, wlr-randr) that changes the scale only
    randr = lambda *a: sh(ENV + ' timeout 20 python3 randr.py ' + ' '.join(f"'{x}'" for x in a) + ' 2>&1').strip()
    before = toggles()
    answer = randr('apply', 'Virtual-1:scale=1.25'); nap(2)
    check("a screen program's change of scale is done", answer.endswith('succeeded') and 'scale=1.25' in randr('list'), (answer, randr('list')))
    check("and does not turn the panel back", toggles() == before, turns()[before:])
    randr('apply', 'Virtual-1:scale=1'); nap(2)

    # the lock keeps the turn while the sensor says normal
    key('meta_l', 'o'); nap(2)
    check("Super+O locks the rotation", 'rotation locked' in journal() and lock_file() == 'locked left-up', (lock_file(), journal()[-300:]))
    before = toggles()
    tell('orient normal'); nap(2)
    check("while locked the turn stays put when the laptop turns", toggles() == before, turns()[before:])

    # folded back to a laptop the settings' turn comes back, and folded again the locked turn does
    write('[tablet]\\nmode = \\"off\\"\\n')
    check("tablet mode off gives the settings' turn back while locked", wait_for(lambda: last_turn('Normal'), 10), turns()[-3:])
    write('[tablet]\\nmode = \\"on\\"\\n')
    check("tablet mode on again takes the locked turn", wait_for(lambda: last_turn('_90'), 10), turns()[-3:])

    # unlocking follows the sensor again: normal was the last said
    key('meta_l', 'o'); nap(2)
    check("Super+O again unlocks it", 'rotation unlocked' in journal() and lock_file() == 'unlocked', (lock_file(), journal()[-300:]))
    check("unlocked, the panel follows the sensor again", wait_for(lambda: last_turn('Normal'), 8), turns()[-3:])
    tell('orient bottom-up')
    check("and keeps following it", wait_for(lambda: last_turn('_180'), 10), turns()[-3:])

    # with a second screen (`ZVM_GPUS=2 vm.sh start`): a mirror of the turned panel is not turned with it
    if SECOND_CARD:
        other = next(n for n in re.findall(r'head (\S+) enabled', randr('list')) if n != 'Virtual-1')
        write(f'[tablet]\\nmode = \\"on\\"\\n[screens."Virtual-1"]\\nmode = \\"1024x768\\"\\n[screens."{other}"]\\nmirror = \\"Virtual-1\\"\\n')
        said = [l for l in journal().splitlines() if f'screen {other} turn' in l]
        check("a mirror of the turned panel is not turned", bool(said) and said[-1].endswith(f'turn Normal mirrors Virtual-1'), said[-3:])
        write('[tablet]\\nmode = \\"on\\"\\n')
        check("without the mirror the panel turns again", wait_for(lambda: last_turn('_180'), 10), turns()[-3:])

    # tablet mode off: the settings' own turn comes back (none is set in the settings, so Normal)
    write('[tablet]\\nmode = \\"off\\"\\n')
    check("tablet mode off gives the settings' turn back", wait_for(lambda: last_turn('Normal'), 10), turns()[-3:])

    # never: the sensor is ignored even in tablet mode
    write('[tablet]\\nmode = \\"on\\"\\n[display]\\nauto_rotate = \\"never\\"\\n')
    before = toggles()
    tell('orient left-up'); nap(1.5)
    check("auto_rotate = never ignores the sensor", toggles() == before, turns()[before:])

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager 2>/dev/null | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    sh(f'rm -f {cfg}; pkill -f "[f]ake_sensor.py"; pkill -f "[d]bus-daemon --session --address=unix:path=/tmp/zs/bus"')
