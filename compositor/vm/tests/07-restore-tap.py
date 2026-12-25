# session: start.sh
key('meta_l', 'm'); key('meta_l', 'm'); shot('54-allmin'); check("all minimised", pixel('54-allmin', 392, 300) == '1A1C24')
# the last minimised was ONE: its close button was at (618,127)
finger('tap 618 127'); nap(1.5); shot('55-restored')
check("tap on empty ground restores the window", pixel('55-restored', 360, 127) != '1A1C24', pixel('55-restored', 360, 127))
check("...without pressing the button under the finger", last('one', 'closed') == '' and last('two', 'closed') == '', (log('one')[-3:], log('two')[-3:]))
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3"); check("no panic", errs.strip() == '', errs)
