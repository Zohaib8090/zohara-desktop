# session: start3.sh
# Screens off when nobody is there, kept on by a visible film, back at a touch; programs are told.
cfg = '~/.config/zohara/compositor.toml'
ilog = lambda: sh('cat /tmp/wmtest/idle.log').split('\n')
def dark(name):
    out = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-format', '%[fx:mean]', 'info:'], capture_output=True, text=True).stdout
    return float(out or 1)
lit = lambda name: pixel(name, 392, 400) == 'F6F5F4'
sh(f'mkdir -p ~/.config/zohara && printf "[power]\\nscreen_off_after = 7\\nlock_when_idle = false\\n" > {cfg}'); nap(2.5)
try:
    vm.move(900, 600); nap()
    sh(ENV + " setsid python3 -u idle.py watch > idle.log 2>&1 < /dev/null &"); nap(5)
    check("a program is told after 3 seconds without input", 'idle idled' in ilog(), ilog())
    vm.move(910, 610); nap(); check("and told when someone is back", 'idle resumed' in ilog(), ilog())
    shot('130-on'); check("the screen is on", lit('130-on'))
    nap(10); shot('131-off'); check("after the set time the screen goes off", not lit('131-off') and dark('131-off') < 0.1, (dark('131-off'), pixel('131-off', 392, 400)))
    vm.move(900, 600); nap(2); shot('132-woke'); check("moving the pointer brings it back", lit('132-woke'), pixel('132-woke', 392, 400))
    nap(10); shot('133-off2'); check("it goes off again", not lit('133-off2'), pixel('133-off2', 392, 400))
    finger('tap 900 600'); nap(1); shot('134-touch'); check("a touch wakes it", lit('134-touch'), pixel('134-touch', 392, 400))
    nap(10); key('shift'); nap(1); shot('135-key'); check("a key wakes it", lit('135-key'), pixel('135-key', 392, 400))
    click(392, 220); typ('a'); check("and typing works afterwards", 'a' in last('two', 'text'), last('two', 'text'))
    sh("pkill -f 'idle.py watch'"); sh(ENV + " setsid python3 -u idle.py film > idle.log 2>&1 < /dev/null &"); nap(4)
    check("the film window is up", 'idle up' in ilog(), ilog())
    nap(12); shot('136-film'); check("a visible film keeps the screen on", lit('136-film') or dark('136-film') > 0.1, dark('136-film'))
    key('meta_l', 'm'); nap(12); shot('137-hidden'); check("a minimised film does not", dark('137-hidden') < 0.1, dark('137-hidden'))
    vm.move(920, 600); nap(2)
    sh("pkill -f 'idle.py film'"); nap(12); shot('138-gone'); check("when the film program ends the screen can go off", dark('138-gone') < 0.1, dark('138-gone'))
    key('shift'); nap(1)
    # switching consoles while the screen is off
    nap(9); sh('sudo chvt 1'); nap(2); sh('sudo chvt 3'); nap(2); vm.move(900, 600); nap(2); shot('139-vt'); check("after switching consoles while off it comes back", lit('139-vt') or dark('139-vt') > 0.1, dark('139-vt'))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic\\|could not switch\\|screen error\\|could not show' | tail -5"); check("no errors", errs.strip() == '', errs)
finally:
    sh(f'rm -f {cfg}')
