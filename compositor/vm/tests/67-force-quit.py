# session: start-zshell.sh
# Force quit: a window whose program stops answering is "not responding" (the compositor logs it), and its window menu
# then offers "Force quit". Choosing it sends SIGTERM and, 3 seconds later, SIGKILL if the program is still there.
# A window that answers is not offered it. The program is win.py, stopped with SIGSTOP, so it cannot answer a ping.
# The title text "(not responding)" is only seen on a real screen; here the compositor's log and the process are read.
log_lines = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'force quit\\|not responding' || true")
alive = lambda pid: sh(f"test -d /proc/{pid} && echo alive || echo gone").strip()

nap(5)
sh(ENV + " setsid python3 -u win.py STUCK > stuck.log 2>&1 < /dev/null &"); nap(3)
pid = sh("pgrep -f '[w]in.py STUCK' | head -1").strip()
check("the test window's program is running", pid.isdigit(), pid)
try:
    # a program that answers: the menu has no Force quit. Its rows are, from the top: eleven; Up three times is "On all
    # desktops" (under it are "Small, in the corner" and Close)
    key('alt', 'spc'); key('up'); key('up'); key('up'); key('ret'); nap(1)
    check("a window that answers is not offered Force quit", 'force quit' not in log_lines().lower(), log_lines()[-300:])
    key('alt', 'spc'); key('up'); key('up'); key('up'); key('ret'); nap(1)   # the same again, so the window is as it was

    # stop the program: it cannot answer. Alt+F4 asks it to close, which pings it; after 5 seconds it is not responding
    sh(f"kill -STOP {pid}"); nap(1)
    key('alt', 'f4'); nap(8); shot('671-not-responding')
    check("a program that does not answer is logged as not responding", 'not responding' in log_lines().lower(), log_lines()[-300:])
    check("and it is still there", alive(pid) == 'alive', alive(pid))

    # its menu now has Force quit, one row above Close: Up twice from the top goes to Force quit
    key('alt', 'spc'); nap(0.5); shot('672-menu'); key('up'); key('up'); key('ret'); nap(1)
    check("Force quit sends the program a SIGTERM", 'force quit: term' in log_lines().lower(), log_lines()[-300:])
    nap(5)
    check("3 seconds later it is sent a SIGKILL", 'force quit: kill' in log_lines().lower(), log_lines()[-300:])
    check("the program is gone", alive(pid) == 'gone', alive(pid))

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    if pid.isdigit():
        sh(f"kill -KILL {pid} 2>/dev/null; true")
