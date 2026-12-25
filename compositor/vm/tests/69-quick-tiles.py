# session: start-zshell.sh
# The night light tile of quick settings: the shell asks the compositor over its control socket (`night-light on`, `off`
# or `toggle`), and the compositor writes the state back to a file the tile reads. Here the socket is spoken from the VM
# directly, and Super+N is checked to agree with the file. Clicking the tiles is not done here (the positions depend on
# the panel); the airplane mode tile is not clicked here either: it turns the VM's pretend Wi-Fi radios off (test 43),
# which is looked at on a real screen. Only the compositor's side is tested.
# the files are named after the compositor's Wayland socket, which ENV finds
FILE = '$XDG_RUNTIME_DIR/zohara-night-light-$WAYLAND_DISPLAY'
state = lambda: sh(ENV + f' cat {FILE} 2>/dev/null').strip()
def ask(words):
    code = ("import os,socket,sys; s=socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM); "
            "s.sendto(sys.argv[1].encode(), os.environ['XDG_RUNTIME_DIR']+'/zohara-control-'+os.environ['WAYLAND_DISPLAY'])")
    sh(ENV + f' python3 -c "{code}" \'{words}\''); nap(2)

nap(5)
check("the night light file says off to begin with", state() == 'off', state())
ask('night-light on')
check("a request turns the night light on, and the file says so", state() == 'on', state())
ask('night-light toggle')
check("toggle turns it off again", state() == 'off', state())
ask('night-light off')
check("off stays off", state() == 'off', state())
ask('night-light fly')
check("a request that is not one changes nothing", state() == 'off', state())
logged = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -c 'a request was not understood' || true")
check("and the compositor says it did not understand it", int(logged.strip() or 0) >= 1, logged)

key('meta_l', 'n'); nap(2)
check("Super+N turns it on, and the file follows the key", state() == 'on', state())
ask('night-light on')
check("asking for on again while it is on keeps it on", state() == 'on', state())
key('meta_l', 'n'); nap(2)
check("Super+N turns it off, and the file follows", state() == 'off', state())

errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("no panic", errs.strip() == '', errs)
