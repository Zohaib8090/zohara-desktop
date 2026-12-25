# session: start3.sh
# A request that changes nothing (leaving a full screen the window is not in) must not be answered with a size that the
# request sent right after it has already made wrong; GTK can keep that one, and a window dragged out of being maximised
# then stays as wide as the screen.
sh(ENV + " setsid python3 -u stalesize.py > stale.log 2>&1 < /dev/null &")
wait_for(lambda: 'STALE' in sh('cat /tmp/wmtest/stale.log'), 30)
said = sh('cat /tmp/wmtest/stale.log')
check("the window is maximised first", 'maximised True' in said, said)
check("both requests are answered", 'answers 2' in said, said)
check("and neither answer calls it maximised still", 'STALE 0' in said, said)
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3"); check("no panic", errs.strip() == '', errs)
sh("pkill -f stalesize.py")
