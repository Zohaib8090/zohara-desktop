# session: start-x11.sh
# X11 programs through xwayland-satellite: a window appears, typing reaches it, copy and paste both ways with a Wayland
# program, the satellite is started again when killed (not for ever), its connection is offered nothing sensitive, no X
# window reaches the lock screen, and the session works without it.
read = lambda f: sh(f'cat /tmp/wmtest/{f} 2>/dev/null').strip()
pids = lambda: sh("pgrep -f '[x]wayland-satellite :'").split()
alive = lambda: sh('timeout 5 systemctl is-active zt').strip() == 'active'
XT = '#2040C0'
def box(name):
    """Where the xterm (the only thing of this colour) is on the screen: (x, y), or None."""
    shot(name)
    out = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-alpha', 'off', '-fill', 'black', '+opaque', XT, '-format', '%@', 'info:'], capture_output=True, text=True).stdout
    m = re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+)', out)
    return (int(m[3]), int(m[4])) if m and int(m[1]) > 200 and int(m[2]) > 100 else None
def xterm():
    sh("rm -f /tmp/wmtest/x.txt")
    sh(ENV + f" DISPLAY={display} setsid xterm -fa Monospace -fs 16 -geometry 40x8 -bg '{XT}' -fg white -xrm 'XTerm*selectToClipboard: true' "
       "-e sh -c 'echo xcopyword; exec cat > /tmp/wmtest/x.txt' > xterm.err 2>&1 < /dev/null &")
# the Xwayland of our display only: a Plasma login in the VM has one of its own
ours = lambda: sh(f"pgrep -af '^[^ ]*Xwayland {read('display.txt') or display}( |$)'").strip()
def double_click(x, y):
    # the VM drops a pointer position it already has, from an earlier run too: the click would land where the pointer is
    vm.move(x + 40, y + 40); nap(0.2)
    vm.click(x, y, double=True); nap(1.5)

check("programs of the session are given a DISPLAY", wait_for(lambda: read('display.txt').startswith(':'), 10), read('display.txt'))
display = read('display.txt')
check("the satellite runs", len(pids()) == 1, pids())
try:
    # something copied in a Wayland program first
    typ('fromwayland'); key('ctrl', 'a'); key('ctrl', 'c')
    xterm()
    check("an X window appears", wait_for(lambda: box('400-xterm') is not None, 20), read('xterm.err'))
    nap(2)
    key('shift', 'insert'); typ('\n')
    check("what a Wayland program copied is pasted into the X program", 'fromwayland' in read('x.txt'), (read('x.txt'), read('xterm.err')))
    typ('hello\n')
    check("typing reaches it", 'hello' in read('x.txt').split('\n'), read('x.txt'))
    at = box('401-typed')
    if at:
        double_click(at[0] + 40, at[1] + 14)
    got = sh(ENV + " timeout 5 wl-paste -n")
    check("what the X program copied is read on the Wayland side", got == 'xcopyword', repr(got))
    # xterm offers only X's own names for text, which the satellite passes on as they are: GTK does not take those.
    # A newer X program offers text/plain too, and pasting from one must work
    sh(ENV + f" DISPLAY={display} GDK_BACKEND=x11 setsid python3 -u win.py XGTK > xgtk.log 2>&1 < /dev/null &")
    check("an X program with a modern toolkit opens", wait_for(lambda: state('xgtk').get('active'), 30), log('xgtk')[-3:])
    nap(2); typ('fromx'); key('ctrl', 'a'); key('ctrl', 'c'); nap(1)
    # the terminal was used last, the Wayland window before it: Alt held, Tab twice
    hold_alt = lambda down: vm.qmp('input-send-event', {'events': [{'type': 'key', 'data': {'down': down, 'key': {'type': 'qcode', 'data': 'alt'}}}]})
    hold_alt(True); nap(0.4); key('tab'); key('tab'); hold_alt(False); nap(1.5)
    key('ctrl', 'a'); key('ctrl', 'v'); nap(1.5)
    texts = (last('one', 'text'), last('two', 'text'), sh(ENV + " timeout 5 wl-paste -l").split())
    check("and pastes into a Wayland program", any(t.endswith('fromx') for t in texts[:2]), texts)

    # what the satellite's own connection is offered
    name = sh("sudo journalctl _COMM=zohara-session --no-pager | grep -o 'ready on wayland-[0-9]*' | tail -1 | grep -o 'wayland-[0-9]*'").strip()
    sh(ENV + f" WAYLAND_DISPLAY={name}-x11 timeout 10 python3 globals.py x11-globals.log")
    offered = read('x11-globals.log').split('\n')
    need = ('xdg_wm_base', 'wp_viewporter', 'wl_data_device_manager')
    deny = ('ext_image_copy_capture_manager_v1', 'ext_output_image_capture_source_manager_v1', 'zwp_input_method_manager_v2',
            'zwp_virtual_keyboard_manager_v1', 'zwlr_output_manager_v1', 'ext_session_lock_manager_v1', 'zwlr_data_control_manager_v1',
            'ext_data_control_manager_v1', 'zwlr_layer_shell_v1', 'zwlr_foreign_toplevel_manager_v1', 'ext_foreign_toplevel_list_v1')
    check("its connection is offered what it needs", all(n in offered for n in need), offered)
    check("and nothing that reads or drives other programs", offered != [''] and not any(n in offered for n in deny), [n for n in deny if n in offered])
    other = sh(f"sudo -u nobody env DISPLAY={display} timeout 5 xprop -root >/dev/null 2>&1 && echo in")
    mine = sh(f"env DISPLAY={display} timeout 5 xprop -root >/dev/null 2>&1 && echo in")
    check("another user cannot connect to the X server", 'in' in mine and 'in' not in other, (mine, other))

    # the lock screen
    at = box('402-before-lock')
    if at is None:
        key('alt', 'tab'); at = box('402-before-lock')
    if at:
        click(at[0] + 150, at[1] + 100)
    sh('rm -rf /tmp/zl; mkdir -p /tmp/zl')
    sh(ENV + " setsid python3 -u wlock.py /tmp/wmtest/wlock.log > wlock.err 2>&1 < /dev/null &"); nap(4)
    check("locked", 'locked' in read('wlock.log'), read('wlock.log'))
    before = read('x.txt')
    typ('secret\n'); key('shift', 'insert'); typ('\n')
    check("nothing typed while locked reaches the X program", read('x.txt') == before, read('x.txt'))
    check("and no X window shows on the lock screen", box('403-locked') is None)
    sh('touch /tmp/zl/unlock'); nap(3)

    # killed
    old = pids()
    sh("pkill -9 -f '[x]wayland-satellite :'")
    check("the satellite is started again", wait_for(lambda: len(pids()) == 1 and pids() != old, 20), (old, pids()))
    check("the session and its windows are still there", alive() and state('two') != {}, sh('sudo journalctl -u zt --no-pager | tail -8'))
    nap(3); xterm()
    check("and a new X program shows on the same DISPLAY", wait_for(lambda: box('404-again') is not None, 20), (read('xterm.err'), sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | tail -8')))
    sh("pkill -x xterm")
    for i in range(5):
        old = pids()
        sh("pkill -9 -f '[x]wayland-satellite :'")
        wait_for(lambda: len(pids()) == 1 and pids() != old, 10)
    nap(8)
    check("but not for ever", pids() == [], pids())
    check("the session carries on without it", alive(), sh('sudo journalctl -u zt --no-pager | tail -8'))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager 2>/dev/null | grep -i 'panic' | tail -3"); check("no panic", errs.strip() == '', errs)

    # ends with the session
    session('sh /tmp/wmtest/start-x11.sh')
    check("a new session starts one", wait_for(lambda: len(pids()) == 1, 10), pids())
    sh('sudo systemctl stop zt')
    check("and it ends with the session, Xwayland too", wait_for(lambda: pids() == [] and ours() == '', 15), (pids(), ours()))

    # not installed
    session('sh /tmp/wmtest/start-x11.sh', ['ZOHARA_X11_SATELLITE=/nonexistent'])
    check("without the satellite the session works and sets no DISPLAY", read('display.txt') == '' and pids() == [] and state('two') != {}, (read('display.txt'), pids()))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager 2>/dev/null | grep -i 'panic' | tail -3"); check("no panic without it", errs.strip() == '', errs)
finally:
    sh("pkill -x xterm; pkill -f '[w]lock.py'")
