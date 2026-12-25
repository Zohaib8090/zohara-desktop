# session: start3.sh
# A program holding the pointer: confined to its window, or locked in place. It ends when the keyboard leaves.
hlog = lambda: sh('cat /tmp/wmtest/hold.log').splitlines()
def hold(mode):
    sh("pkill -f 'hold.py'"); nap(1)
    sh(ENV + f" setsid python3 -u hold.py {mode} > hold.log 2>&1 < /dev/null &"); nap(4)
hold('confine'); shot('98-hold')
# the new window is third in the cascade
cx, cy = 144 + 150, 124 + 100
vm.move(900, 600); nap(); vm.move(cx, cy); nap(); vm.move(cx + 20, cy + 10); nap()
check("the window gets the pointer and confines it", 'hold confined' in hlog(), hlog()[-8:])
n = len(hlog()); vm.move(cx + 40, cy + 20); nap(0.5); vm.move(cx + 10, cy); nap()
check("moving inside a confining window works (and the session does not hang)", len([l for l in hlog()[n:] if 'motion' in l]) >= 1 and sh('timeout 5 systemctl is-active zt').strip() == 'active', hlog()[-8:])
n = len(hlog()); vm.move(900, 600); nap()
check("the pointer cannot leave it", not any('leave' in l for l in hlog()[n:]), hlog()[n:])
shot('99-confined'); vm.move(cx, cy); nap()
# the window switched to may cover the pointer, and then the pointer has left at the switch already
n = len(hlog()); key('alt', 'tab'); nap(); check("switching away ends the confinement", 'hold unconfined' in hlog(), hlog()[-8:])
vm.move(900, 600); nap(); check("and the pointer moves freely", any('leave' in l for l in hlog()[n:]), hlog()[n:])
hold('lock')
vm.move(900, 600); nap(); vm.move(cx + 32, cy + 32); nap(); vm.move(cx + 40, cy + 40); nap()
check("a program can lock the pointer", 'hold locked' in hlog(), hlog()[-8:])
n = len(hlog()); vm.move(900, 600); nap(); vm.move(100, 700); nap()
check("a locked pointer does not move", not any('leave' in l or 'motion' in l for l in hlog()[n:]), hlog()[n:])
n = len(hlog()); key('alt', 'tab'); nap(); vm.move(900, 600); nap()
check("switching away frees a locked pointer", 'hold unlocked' in hlog() and any('leave' in l for l in hlog()[n:]), hlog()[-8:])
click(360, 200 if False else 187); typ('k'); check("the session still answers", sh('timeout 5 systemctl is-active zt').strip() == 'active', hlog()[-5:])
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3"); check("no panic", errs.strip() == '', errs)
