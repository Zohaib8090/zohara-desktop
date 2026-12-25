# session: start3.sh
# env: ZOHARA_LOGIND_BUS=unix:path=/tmp/zl130/bus
# env: ZOHARA_LOCK=python3 /tmp/wmtest/wlock.py /tmp/zl130/wlock.log
# The power button and the lid (power_button, lid_close), against a stand-in logind on a private bus: the VM never really
# sleeps, locks the real machine or powers it off. The VM's own logind still sees the key and the lid switch, and the
# compositor's blocks are at the stand-in: so the test holds logind's blocks on the real one itself, and sends nothing
# without them (the VM would power off or sleep). The compositor holds logind's block on the power key always, and on
# the lid when the lid does more than "sleep"; the fake logs each one as "what WHAT MODE". A press of the power key is
# sent only after that block is in the log and the real logind's block is there (else the test stops).
# A shut lid with "lock" starts the lock and switches the screen off; opening it shows the lock screen; with "nothing"
# neither happens; "sleep" (the default) suspends as before. Another console in front lets both blocks go.
# Needs one screen: with two screens the lid rules of test 95 apply and this test's lid checks are skipped.
# NOT TESTED: a real power button or lid; systemd-inhibit --list on the real logind; a second screen.
import os
logind = lambda: sh('cat /tmp/zl130/logind.log 2>/dev/null').split('\n')
wlock = lambda: sh('cat /tmp/zl130/wlock.log 2>/dev/null').split('\n')
count = lambda what: sum(l.startswith(what) for l in logind())
held = lambda what: f'what {what} block' in logind()
# the lock program adds to its log: each new lock is one more line
locks = lambda: sum(l.startswith('locked') for l in wlock())
cfg = '~/.config/zohara/compositor.toml'
PIXEL = (392, 400)
def config(text):
    sh(f'mkdir -p ~/.config/zohara && printf "{text}" > {cfg}'); nap(2)
def lid(word):
    sh(f'echo {word} > /tmp/zl130/lid'); nap(2)
def guarded():
    """The VM's own logind is held off the power key and the lid (by the test, not by the compositor)."""
    blocked = sh('busctl get-property org.freedesktop.login1 /org/freedesktop/login1 org.freedesktop.login1.Manager BlockInhibited')
    return 'handle-power-key' in blocked and 'handle-lid-switch' in blocked
def press():
    # never sent unless the compositor holds the power-key block, and never without the real logind held off
    if not held('handle-power-key') or not guarded():
        raise RuntimeError('a power-key block is not held: the press is not sent')
    key('power')

# /tmp/zl: where the stand-in lock program looks for its "unlock" file
sh('rm -rf /tmp/zl130 /tmp/zl; mkdir -p /tmp/zl130 /tmp/zl ~/.config/zohara; rm -f ' + cfg)
sh('dbus-daemon --session --address=unix:path=/tmp/zl130/bus --fork >/dev/null')
sh('setsid python3 -u /tmp/wmtest/fake_logind.py unix:path=/tmp/zl130/bus /tmp/zl130/logind.log /tmp/zl130/logind.fifo > /tmp/zl130/logind.err 2>&1 < /dev/null &')
nap(2)
session('sh /tmp/wmtest/start3.sh', ['ZOHARA_LOGIND_BUS=unix:path=/tmp/zl130/bus', 'ZOHARA_LOCK=python3 /tmp/wmtest/wlock.py /tmp/zl130/wlock.log'])
try:
    sh('sudo sh -c "setsid systemd-inhibit --what=handle-power-key:handle-lid-switch:sleep sleep 600 >/dev/null 2>&1 </dev/null &"')
    if not wait_for(guarded, 10):
        raise RuntimeError('the real logind could not be held off: nothing is pressed or shut')
    check("the power key is blocked from the start, the lid is left to logind's own sleep", wait_for(lambda: held('handle-power-key'), 15) and not held('handle-lid-switch'), logind())

    # the power button's settings, unlocked
    config('[power]\\npower_button = \\"lock\\"\\n')
    press()
    check("the power button set to lock locks the screen", wait_for(lambda: any(l.startswith('locked') for l in wlock()), 10), (wlock(), logind()))
    sh('touch /tmp/zl/unlock'); nap(2)
    config('[power]\\npower_button = \\"nothing\\"\\n')
    press(); nap(2)
    check("nothing: the button does not suspend, power off or lock", count('suspend') == 0 and count('poweroff') == 0 and 'unlocked' in wlock(), (logind(), wlock()))
    config('[power]\\npower_button = \\"shutdown\\"\\n')
    press()
    check("shutdown asks logind to power off", wait_for(lambda: count('poweroff') == 1, 10), logind())
    config('[power]\\npower_button = \\"sleep\\"\\n')
    press()
    check("sleep suspends", wait_for(lambda: count('suspend') == 1, 10), logind())

    # the lid
    sh('sudo pkill -f "^python3 /tmp/wmtest/lid[.]py" || true; rm -f /tmp/zl130/lid')
    sh('sudo sh -c "setsid python3 /tmp/wmtest/lid.py /tmp/zl130/lid >/tmp/zl130/lid.err 2>&1 </dev/null &"'); nap(3)
    config('[power]\\nlid_close = \\"lock\\"\\n')
    check("the lid set to lock holds logind's lid block", wait_for(lambda: held('handle-lid-switch'), 10), logind())
    before, locked = count('suspend'), locks()
    lid('close')
    check("a shut lid with lock: the lock is on and the suspend is not asked", wait_for(lambda: locks() > locked, 10) and count('suspend') == before, (wlock(), logind()))
    shot('130-lid-lock')
    check("and the screen is switched off", pixel('130-lid-lock', *PIXEL) == '000000', pixel('130-lid-lock', *PIXEL))
    lid('open'); nap(2)
    shot('130-lid-open')
    check("opening the lid shows the lock screen, lit", pixel('130-lid-open', *PIXEL) != '000000' and locks() > locked, pixel('130-lid-open', *PIXEL))
    sh('touch /tmp/zl/unlock'); nap(2)

    config('[power]\\nlid_close = \\"nothing\\"\\n')
    before, locked = count('suspend'), locks()
    lid('close')
    check("a shut lid with nothing: no suspend and no lock", count('suspend') == before and locks() == locked, (logind(), wlock()))
    lid('open')

    config('[power]\\nsuspend_on_lid_close = false\\n')
    check("the old switch set to false means nothing: logind's lid block is held", wait_for(lambda: held('handle-lid-switch'), 10), logind())
    released = count('released')
    config('[power]\\nlid_close = \\"sleep\\"\\n')
    check("lid_close sleep lets the lid block go", wait_for(lambda: count('released') > released, 10), logind())

    # another console in front: both blocks go, and come back on return
    released = count('released')
    sh('sudo chvt 1'); nap(3)
    check("another console in front lets the blocks go", count('released') > released, logind())
    sh('sudo chvt 3'); nap(4)
    check("back on this console the power-key block is held again", count('what handle-power-key block') >= 2, logind())
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    sh('sudo chvt 3')
    sh("sudo pkill -f '^python3 /tmp/wmtest/lid[.]py' || true")
    sh("sudo pkill -f '[s]ystemd-inhibit --what=handle-power-key'")
    sh(f'rm -f {cfg}; rm -rf /tmp/zl130 /tmp/zl; pkill -f "[f]ake_logind.py"; pkill -f "[d]bus-daemon --session --address=unix:path=/tmp/zl130/bus"; pkill -f "[w]lock.py"')
    key('esc')
