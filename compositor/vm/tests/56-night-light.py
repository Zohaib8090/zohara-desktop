# session: start-zshell.sh
# Night light on a graphics card with no colour table (the virtual machine's): it is asked, says so once, and nothing
# else changes. What it looks like can only be seen on a real screen.
said = lambda: int(sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -c 'night light: this screen cannot' || true").strip() or 0)
nap(5); vm.move(1000, 200); shot('560-day')
check("off to begin with", said() == 0, said())
key('meta_l', 'n'); nap(2); shot('561-on')
check("Super+N asks the screen for warmer colours, and it says it cannot", said() == 1, said())
check("the picture is not touched", pixel('560-day', 660, 440) == pixel('561-on', 660, 440), (pixel('560-day', 660, 440), pixel('561-on', 660, 440)))
key('meta_l', 'n'); nap(2)
conf = '/home/tester/.config/zohara/compositor.toml'
sh(f'mkdir -p /home/tester/.config/zohara; printf "[night_light]\\non = true\\ntemperature = 3500\\n" > {conf}'); nap(4)
check("the settings file switches it on too", said() == 3, said())
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -iE 'panic|settings not used' | tail -3")
check("no panics, the settings were accepted", not errs.strip(), errs)
sh(f'rm -f {conf}')
