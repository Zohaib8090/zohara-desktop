# session: start3.sh
# env: ZOHARA_LOCK=sh /tmp/wmtest/autolock.sh
# The screen locks by itself after `[lock] after` seconds without input: not before, not while a visible film keeps the
# screen on, and not at 0. When the screen goes off at the same moment it comes back locked.
# WRITTEN WITHOUT A VM AND NOT RUN YET.
cfg = '~/.config/zohara/compositor.toml'
def settings(after, off):
    sh(f'mkdir -p ~/.config/zohara; printf "[lock]\\nafter = {after}\\n[power]\\nscreen_off_after = {off}\\n" > {cfg}'); vm.move(905, 605); nap(2.5)
def unlock():
    vm.move(700, 500); nap(1); typ('open'); key('ret'); nap(2)
pink = lambda n: all(pixel(n, x, y) == 'D02090' for x, y in ((5, 5), (392, 400), (1275, 795)))
lit = lambda n: pixel(n, 392, 400) == 'F6F5F4'
locks = lambda: sum('lock locked' in l for l in log('auto'))
try:
    settings(9, 0); vm.move(900, 600); nap(4); shot('1300-early')
    check("nothing is locked before the time", lit('1300-early') and locks() == 0, (pixel('1300-early', 392, 400), locks()))
    vm.move(910, 610); nap(6); shot('1301-moved')
    check("a movement starts the time again", lit('1301-moved') and locks() == 0, (pixel('1301-moved', 392, 400), locks()))
    nap(9); shot('1302-locked')
    check("after the time the screen is locked", pink('1302-locked') and locks() == 1, (pixel('1302-locked', 392, 400), log('auto')))
    typ('x'); check("typing goes to the lock and not to the window", 'x' in last('auto', 'text') and 'x' not in last('two', 'text'), (last('auto', 'text'), last('two', 'text')))
    key('backspace'); unlock(); shot('1303-open')
    check("it unlocks as usual", lit('1303-open'), pixel('1303-open', 392, 400))
    nap(3); check("and does not lock again at once", locks() == 1, locks())
    # a visible film keeps the screen open
    sh(ENV + " setsid python3 -u idle.py film > idle.log 2>&1 < /dev/null &"); nap(16); shot('1304-film')
    check("a visible film keeps it from locking", locks() == 1 and not pink('1304-film'), (locks(), log('auto')[-3:]))
    sh("pkill -f 'idle.py film'"); nap(15); shot('1305-after-film')
    check("when the film has ended it locks", pink('1305-after-film') and locks() == 2, (locks(), pixel('1305-after-film', 392, 400)))
    unlock()
    # screen off and lock at the same moment
    settings(9, 9); nap(14); shot('1306-off')
    check("the screen is off", not lit('1306-off') and not pink('1306-off'), pixel('1306-off', 392, 400))
    vm.move(700, 500); nap(1.5); shot('1307-woken')
    check("and comes back locked", pink('1307-woken') and locks() == 3, (locks(), pixel('1307-woken', 392, 400)))
    unlock(); settings(0, 0); nap(14); shot('1308-never')
    check("at 0 it never locks", lit('1308-never') and locks() == 3, (locks(), pixel('1308-never', 392, 400)))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3"); check("no panic", errs.strip() == '', errs)
finally:
    sh(f"rm -f {cfg}; pkill -f 'idle.py film'")
