# session: start3.sh
# env: ZOHARA_LOGIND_BUS=unix:path=/tmp/zl131/bus
# env: ZOHARA_POWER_SUPPLY_DIR=/tmp/zl131/supply
# A battery that runs out (critical_battery, critical_battery_percent), against a fake supplies folder and the stand-in
# logind: the VM never really sleeps or powers off. The battery is written as files: BAT0 with status and capacity, AC
# with online. The card is shown by zohara-shell; here it is checked in the compositor's journal lines ("critical
# battery: card", "card taken away", "acting"). Expected: at 3 % and discharging a card, then after about 30 s one Suspend
# at the stand-in; a charger during the 30 s takes the card away and nothing is suspended; 'nothing' logs nothing; the
# level rising by 3 points arms it again. The first reading after the start is only a baseline.
# NOT TESTED: a real battery; the card's pixels; hibernate (the stand-in does not answer CanHibernate, so it suspends);
# shutdown.
import os
logind = lambda: sh('cat /tmp/zl131/logind.log 2>/dev/null').split('\n')
count = lambda what: sum(l.startswith(what) for l in logind())
journal = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep 'critical battery' || true").split('\n')
cards = lambda: sum('battery: card,' in l for l in journal())
supply = '/tmp/zl131/supply'
cfg = '~/.config/zohara/compositor.toml'
def battery(percent, status='Discharging'):
    sh(f'mkdir -p {supply}/BAT0 {supply}/AC && echo Battery > {supply}/BAT0/type && echo {status} > {supply}/BAT0/status && echo {percent} > {supply}/BAT0/capacity && echo Mains > {supply}/AC/type && echo 0 > {supply}/AC/online')
    nap(2)
def charger(on):
    sh(f'echo {1 if on else 0} > {supply}/AC/online'); nap(2)
def config(text):
    sh(f'mkdir -p ~/.config/zohara && printf "{text}" > {cfg}'); nap(2)

sh('rm -rf /tmp/zl131; mkdir -p /tmp/zl131 ~/.config/zohara; rm -f ' + cfg)
sh('dbus-daemon --session --address=unix:path=/tmp/zl131/bus --fork >/dev/null')
sh('setsid python3 -u /tmp/wmtest/fake_logind.py unix:path=/tmp/zl131/bus /tmp/zl131/logind.log /tmp/zl131/logind.fifo > /tmp/zl131/logind.err 2>&1 < /dev/null &')
nap(2)
battery(10)
session('sh /tmp/wmtest/start3.sh', ['ZOHARA_LOGIND_BUS=unix:path=/tmp/zl131/bus', f'ZOHARA_POWER_SUPPLY_DIR={supply}'])
try:
    nap(3)
    check("a battery at 10 % is above the level: no card, no suspend", cards() == 0 and count('suspend') == 0, (journal(), logind()))

    # 1. runs out: card, then the action after 30 s
    battery(3)
    check("at 3 % and draining the card goes up", wait_for(lambda: cards() >= 1, 10), journal())
    check("the card is not repeated while it is up", cards() == 1, journal())
    check("nothing is suspended during the 30 seconds", count('suspend') == 0, logind())
    check("after about 30 s the action is taken once: one Suspend at the stand-in", wait_for(lambda: count('suspend') == 1, 45), (journal(), logind()))
    nap(5)
    check("and it is not repeated", count('suspend') == 1 and sum('acting' in l for l in journal()) == 1, (journal(), logind()))

    # 2. a charger during the 30 seconds takes the card away and nothing is suspended
    battery(10)
    battery(3)
    check("the level came back to 3 % and the card is up again", wait_for(lambda: cards() == 2, 10), journal())
    before = count('suspend')
    nap(8)
    charger(True)
    check("a charger takes the card away", wait_for(lambda: any('card taken away' in l for l in journal()), 10), journal())
    nap(35)
    check("and no Suspend is asked during or after the 30 seconds", count('suspend') == before, (journal(), logind()))
    # unplugged at a level above the limit: no card again (battery() also writes the charger off)
    battery(10)

    # 3. 'nothing' logs nothing
    config('[power]\\ncritical_battery = \\"nothing\\"\\n')
    battery(10)
    before = (cards(), count('suspend'))
    battery(2)
    nap(35)
    check("nothing: no card and no action", (cards(), count('suspend')) == before, (journal(), logind()))
    # the level first: at 2 % the card would go up the moment the setting is "sleep" again
    battery(10)
    config('[power]\\ncritical_battery = \\"sleep\\"\\n')

    # 4. the level rising by 3 points arms it again
    battery(3)
    check("with sleep again a card goes up at 3 %", wait_for(lambda: cards() == 3, 15), journal())
    charger(True)
    check("the card is taken away with the charger", wait_for(lambda: sum('card taken away' in l for l in journal()) >= 2, 10), journal())
    charger(False)
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    sh(f'rm -f {cfg}; rm -rf /tmp/zl131; pkill -f "[f]ake_logind.py"; pkill -f "[d]bus-daemon --session --address=unix:path=/tmp/zl131/bus"')
    key('esc')
