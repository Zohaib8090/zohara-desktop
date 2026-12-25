# session: start3.sh
# A program is told it may draw again also while nothing on the screen changes; otherwise a program that waits for that
# before its next step (as GTK can after being resized) stands still until something else moves.
sh(ENV + " setsid python3 -u stillframes.py > still.log 2>&1 < /dev/null &")
wait_for(lambda: 'STILL' in sh('cat /tmp/wmtest/still.log'), 30)
said = sh('cat /tmp/wmtest/still.log')
check("its first picture is answered", 'first True' in said, said)
check("and so is every later request without a new picture", 'STILL answered 5 of 5' in said, said)
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3"); check("no panic", errs.strip() == '', errs)
sh("pkill -f stillframes.py")
