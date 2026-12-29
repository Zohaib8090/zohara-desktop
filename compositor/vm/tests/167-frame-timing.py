# session: start3.sh
# Frame timing (wp-presentation-time). guest/presented.py asks when each of its pictures was shown: every picture is
# answered, with rising times on the monotonic clock that lie between the commit and now; a commit that changes nothing is
# answered too (there is no screen event for it); of pictures replaced at once the ones never shown are discarded, and none
# is left without an answer. The virtual card's own times are not exact, so evenness is not checked.
# NOT TESTED here: a window across two screens, a real screen's times, a real player (mpv).
try:
    sh(ENV + ' timeout 60 python3 -u presented.py /tmp/wmtest/presented.log > /tmp/wmtest/presented.err 2>&1')
    said = sh('cat /tmp/wmtest/presented.log /tmp/wmtest/presented.err 2>/dev/null')
    check("the times are on the monotonic clock", 'clock 1\n' in said, said)
    check("every picture is said to be shown", 'presented 30 of 30' in said, said)
    check("each later than the one before", 'times rise True' in said, said)
    check("and between the commit and now", 'times are now True' in said, said)
    rates = [int(n) for n in re.findall(r'^refresh (\d+)$', said, re.M)]
    check("the time between two pictures is that of a real rate", len(rates) == 1 and 2_000_000 < rates[0] < 50_000_000, rates)
    flags = [int(n) for n in re.findall(r'^flags (\d+)$', said, re.M)]
    check("they are said to be in step with the screen", flags != [] and all(f & 1 for f in flags), flags)
    check("a commit that changes nothing is answered", 'unchanged picture answered' in said, said)
    replaced = re.search(r'replaced: (\d+) discarded, (\d+) presented, (\d+) without', said)
    check("pictures replaced before they were shown are discarded", replaced and int(replaced[1]) > 0 and int(replaced[2]) > 0, said)
    check("none is left without an answer", replaced and int(replaced[3]) == 0 and 'last one presented' in said, said)
finally:
    sh('pkill -f presented.py; rm -f /tmp/wmtest/presented.log /tmp/wmtest/presented.err')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic\\|a program.s request caused a fault' | tail -3")
check("no panic", errs.strip() == '', errs)
