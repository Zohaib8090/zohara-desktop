# session: start3.sh
# env: ZOHARA_LOGIND_BUS=unix:path=/tmp/zl/bus
# env: ZOHARA_LOCK=python3 /tmp/wmtest/wlock.py /tmp/zl/wlock.log
# Suspend and the lock before sleep, against a stand-in logind on a private bus: the VM never really sleeps.
logind = lambda: sh('cat /tmp/zl/logind.log 2>/dev/null').split('\n')
wlock = lambda: sh('cat /tmp/zl/wlock.log 2>/dev/null').split('\n')
def tell(command):
    sh(f"echo '{command}' > /tmp/zl/logind.fifo"); nap(0.5)
count = lambda what: sum(l.startswith(what) for l in logind())
stamp = lambda ls, what: float([l for l in ls if l.startswith(what)][-1].split()[-1])
cfg = '~/.config/zohara/compositor.toml'
screen = not globals().get('NO_SCREEN')
sh('rm -rf /tmp/zl; mkdir -p /tmp/zl ~/.config/zohara')
sh('dbus-daemon --session --address=unix:path=/tmp/zl/bus --fork >/dev/null')
sh('setsid python3 -u /tmp/wmtest/fake_logind.py unix:path=/tmp/zl/bus /tmp/zl/logind.log /tmp/zl/logind.fifo > /tmp/zl/logind.err 2>&1 < /dev/null &')
nap(2)
# the compositor looks for logind when it starts: once more, now that there is one
session('sh /tmp/wmtest/start3.sh', ['ZOHARA_LOGIND_BUS=unix:path=/tmp/zl/bus', 'ZOHARA_LOCK=python3 /tmp/wmtest/wlock.py /tmp/zl/wlock.log'])
try:
    check("sleep is held back from the start", wait_for(lambda: 'inhibit' in logind(), 15), (logind(), sh('cat /tmp/zl/logind.err')))
    tell('sleep'); nap(3)
    check("before a sleep the screen is locked", any(l.startswith('locked') for l in wlock()), wlock())
    # the compositor lets go as it sends "locked", which the lock program reads a moment later
    check("and only then may the system sleep", count('released') == 1 and stamp(logind(), 'released') >= stamp(wlock(), 'locked') - 0.3, (logind(), wlock()))
    tell('wake'); nap(1)
    check("after waking, sleep is held back again", count('inhibit') == 2, logind())
    if screen:
        shot('390-woke'); check("and the machine is still locked", pixel('390-woke', 3, 3) == 'D02090', pixel('390-woke', 3, 3))
    sh('touch /tmp/zl/unlock'); nap(2)
    check("unlocked", 'unlocked' in wlock(), wlock())
    # a lock program that does not manage
    sh('echo never > /tmp/zl/mode; rm /tmp/zl/wlock.log'); asked = float(sh('date +%s.%N'))
    tell('sleep'); wait_for(lambda: count('released') == 2, 8, 0.1)
    waited = stamp(logind(), 'released') - asked if count('released') == 2 else 0
    check("without a lock program the system waits a moment, not for ever", 2.5 < waited < 5.5, (waited, logind(), wlock()))
    if screen:
        shot('391-black'); check("and the screen is black, not open", all(pixel('391-black', *p) == '000000' for p in ((3, 3), (392, 400), (1000, 600))), pixel('391-black', 392, 400))
    sh('rm /tmp/zl/mode'); tell('wake')
    check("the lock program is started again and takes over", wait_for(lambda: any(l.startswith('locked') for l in wlock()), 15), wlock())
    sh('touch /tmp/zl/unlock'); nap(2)
    check("and unlocks", 'unlocked' in wlock(), wlock())
    # idle
    suspends = lambda: count('suspend')
    check("on mains nothing suspends unless set (30 s are not enough to show the battery time)", suspends() == 0, logind())
    sh(f'printf "[power]\\nsuspend_after = 10\\nsuspend_after_on_battery = 10\\n" > {cfg}'); tell('wake'); nap(14)
    check("after the set time without anybody it asks to suspend", suspends() == 1, logind())
    nap(5); check("and asks once, not every second", suspends() == 1, logind())
    sh(f'printf "[power]\\nsuspend_after = 3\\n" > {cfg}'); nap(2); tell('wake'); nap(14)
    check("a wrong value keeps the old time", suspends() == 2, logind())
    tell('block idle'); tell('wake'); nap(14)
    check("something logind knows of as keeping it awake is respected", suspends() == 2, logind())
    tell('block')
    sh(ENV + " setsid python3 -u idle.py film > idle.log 2>&1 < /dev/null &"); nap(2); tell('wake'); nap(14)
    check("a visible film keeps the machine awake", suspends() == 2 and 'idle up' in sh('cat /tmp/wmtest/idle.log'), (logind(), sh('cat /tmp/wmtest/idle.log')))
    sh("pkill -f '[i]dle.py film'"); nap(14)
    check("and it suspends once the film is gone", suspends() == 3, logind())
    if screen:
        # the lid: logind's own handling of this switch is held off for the test
        sh(f'rm -f {cfg}; sudo sh -c "setsid systemd-inhibit --what=handle-lid-switch:sleep sleep 120 >/dev/null 2>&1 </dev/null &"')
        sh('sudo sh -c "setsid python3 /tmp/wmtest/lid.py /tmp/zl/lid >/tmp/zl/lid.err 2>&1 </dev/null &"'); nap(4)
        sh('echo close > /tmp/zl/lid'); nap(3)
        check("closing the lid asks to suspend", suspends() == 4, (logind(), sh('cat /tmp/zl/lid.err')))
        sh('echo open > /tmp/zl/lid'); nap(1)
        sh(f'printf "[power]\\nsuspend_on_lid_close = false\\n" > {cfg}'); nap(2.5); sh('echo close > /tmp/zl/lid'); nap(3); sh('echo open > /tmp/zl/lid')
        check("not when that is switched off", suspends() == 4, logind())
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager 2>/dev/null | grep -i 'panic' | tail -3"); check("no panic", errs.strip() == '', errs)
finally:
    sh(f'rm -f {cfg}; pkill -f "[f]ake_logind.py"; pkill -f "[d]bus-daemon --session --address=unix:path=/tmp/zl/bus"; pkill -f "[w]lock.py"; pkill -f "[i]dle.py film"')
    sh("sudo pkill -f '^python3 /tmp/wmtest/lid.py'; sudo pkill -f '[s]ystemd-inhibit --what=handle-lid-switch'")
