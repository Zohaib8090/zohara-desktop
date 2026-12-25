# session: start3.sh
# A broken or hostile program may be disconnected; it must not take the session down.
alive = lambda: sh('timeout 5 systemctl is-active zt').strip() == 'active'
out = sh(ENV + " timeout 20 python3 crash.py 2>&1"); nap(2)
check("shrinking shared memory to nothing does not end the session", alive(), (out, sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | tail -6')))
# elsewhere first: a move to where the last test left the mouse is dropped, and the pointer would stay in the middle
vm.move(900, 600); nap(); click(392, 220); typ('a'); check("other programs carry on", 'a' in last('two', 'text'), last('two', 'text'))
shot('120-after'); check("and the screen is still drawn", pixel('120-after', 640, 400) == 'F6F5F4', pixel('120-after', 640, 400))
for i in range(3):
    sh(ENV + " timeout 20 python3 crash.py >/dev/null 2>&1")
nap(1); typ('b'); check("also when it happens again and again", alive() and 'b' in last('two', 'text'), last('two', 'text'))
sh(ENV + " timeout 20 python3 selfpopup.py >/dev/null 2>&1"); typ('c'); check("a menu that is its own parent", alive() and 'c' in last('two', 'text'), last('two', 'text'))
