# session: start-compositor-shell.sh
# shell: compositor
# Window pictures go to one connection only: the one the compositor makes for the shell it starts itself (`--shell`,
# compositor/src/session/shell_proc.rs). Checked here:
#  1. the compositor's shell makes ONE's picture for its card (`thumbs:picture` in the shell's event log);
#  2. a small Wayland client of ours, run from the same socket, is offered none of the capture globals (the registry is
#     read by hand over the socket, so no library is needed; it must see the window list, so that its reading works);
#  3. a second zohara-shell, started by hand with LD_PRELOAD and standard input from /dev/null, is still running and is
#     offered none of them: its own WAYLAND_DEBUG log names every global each of its connections was offered;
#  4. only the compositor's shell is non-dumpable (its /proc environ cannot be read), the one started by hand is not
#     (under Plasma, KWin must be able to tell the shell by its file);
#  5. killing the compositor's shell brings a new one back, which makes pictures again, and the compositor logs it.
# Not checked: root, or a program that the person runs as root, can still read the shell's memory. The shell is made
# non-dumpable (shell-parts/src/guard.rs), which stops the same person's programs from attaching to it, nothing more.
WL_CLIENT = r'''
import socket, struct, sys
CAPTURE = ('ext_foreign_toplevel_image_capture_source_manager_v1', 'ext_output_image_capture_source_manager_v1', 'ext_image_copy_capture_manager_v1')
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
s.connect(sys.argv[1])
def send(obj, op, body=b''):
    s.sendall(struct.pack('<II', obj, ((8 + len(body)) << 16) | op) + body)
send(1, 1, struct.pack('<I', 2))   # wl_display.get_registry, the registry is object 2
send(1, 0, struct.pack('<I', 3))   # wl_display.sync, its callback is object 3
names, buf, done = [], b'', False
while not done:
    chunk = s.recv(65536)
    if not chunk:
        break
    buf += chunk
    while len(buf) >= 8:
        obj, word = struct.unpack('<II', buf[:8])
        size, op = word >> 16, word & 0xffff
        if size < 8 or len(buf) < size:
            break
        body, buf = buf[8:size], buf[size:]
        if obj == 2 and op == 0:   # wl_registry.global: name, interface, version
            length = struct.unpack('<I', body[4:8])[0]
            names.append(body[8:8 + length - 1].decode('utf-8', 'replace'))
        elif obj == 3 and op == 0:
            done = True
print('GLOBALS:%d' % len(names))
print('LIST:%s' % ('yes' if 'ext_foreign_toplevel_list_v1' in names else 'no'))
print('CAPTURE:' + ','.join(c for c in CAPTURE if c in names))
'''
events = lambda: sh('cat /tmp/wmtest/events.log').split()
hover = lambda x, y: (vm.move(x, y), nap(0.5))
BUTTON = (132, 776)
def pictured_since(mark, seconds):
    for _ in range(int(seconds * 4)):
        if any(w.startswith('thumbs:picture') for w in events()[mark:]):
            return True
        nap(0.25)
    return False
def socket_path():
    name = sh("sudo journalctl _COMM=zohara-session --no-pager | grep -o 'ready on wayland-[0-9]*' | tail -1 | cut -d' ' -f3").strip()
    return f'/run/user/1000/{name}'
closed = lambda pid: sh(f'cat /proc/{pid}/environ >/dev/null 2>&1 && echo readable || echo closed').strip()
def registry_check():
    sh('cat > /tmp/wmtest/wlglobals.py', WL_CLIENT.encode())
    out = sh(f'python3 -I /tmp/wmtest/wlglobals.py {socket_path()} 2>&1')
    # the window list is offered to all: a client that does not see it has read nothing right
    count = int(out.split('GLOBALS:')[1].split()[0]) if 'GLOBALS:' in out else 0
    count = count if 'LIST:yes' in out else 0
    capture = out.split('CAPTURE:')[1].strip() if 'CAPTURE:' in out else 'no answer'
    return count, capture
hand = None
try:
    pids = sh('pgrep -x zohara-shell').split()
    check("the compositor's shell runs", len(pids) == 1, pids)
    mark = len(events())
    hover(*BUTTON)
    check("the compositor's shell gets ONE's picture", pictured_since(mark, 8), events()[mark:][-5:])
    count, capture = registry_check()
    check("a client of ours sees the registry and none of the capture globals", count > 0 and capture == '', (count, capture))
    old = pids[0]
    check("the compositor's shell cannot be read by other programs", closed(old) == 'closed', closed(old))
    refused = lambda: sh(f"sudo journalctl -b --no-pager | grep -i '(zohara-shell:{old}).*not allowed' | tail -3").strip()
    check("and the portal has not refused it (dark mode, icons and text size come from there)", refused() == '', refused())
    mark = len(events())
    sh(f'kill {old}')
    new = []
    for i in range(30):
        vm.move(400 + i, 300); nap(0.5)
        new = sh('pgrep -x zohara-shell').split()
        if new and new != [old]:
            break
    check("killing the shell brings a new one back", len(new) == 1 and new[0] != old, (old, new))
    check("the compositor logs the restart", 'the shell stopped' in sh("sudo journalctl -b _COMM=zohara-session --no-pager | tail -200"), 'no log line')
    # the process is there before its bar is: a pointer that rests where the button will be opens no card
    wait_for(lambda: any(w.startswith('bar:mapped') for w in events()[mark:]), 20)
    nap(2)
    mark = len(events())
    hover(*BUTTON)
    check("the new shell makes pictures again", pictured_since(mark, 8), events()[mark:][-5:])
    # ENV: the session's WAYLAND_DISPLAY, which a program started over ssh does not have
    hand = sh(ENV + ' WAYLAND_DEBUG=1 LD_PRELOAD=/usr/lib/libm.so.6 zohara-shell --config-dir /tmp/wmtest/conf --event-log /tmp/wmtest/hand.log --apps-dir /tmp/wmtest/apps </dev/null >/tmp/wmtest/hand.out 2>&1 & echo $!').strip()
    nap(4)
    alive = sh(f'kill -0 {hand} 2>/dev/null && echo alive').strip() == 'alive'
    check("a second shell started by hand with LD_PRELOAD runs", alive, sh('grep -v "^\\[" /tmp/wmtest/hand.out | tail -5'))
    offered = lambda what: int(sh(f'grep -c \'global([0-9]*, "{what}\' /tmp/wmtest/hand.out').strip() or 0)
    seen = (offered('ext_foreign_toplevel_list_v1'), offered('ext_foreign_toplevel_image_capture_source_manager_v1'),
            offered('ext_output_image_capture_source_manager_v1'), offered('ext_image_copy_capture_manager_v1'))
    check("and it was offered the window list but none of the capture globals", seen[0] > 0 and seen[1:] == (0, 0, 0), seen)
    check("a shell started by hand can be read, as KWin needs", closed(hand) == 'readable', closed(hand))
    check("the compositor's own shell is still the one it started", sh('pgrep -x zohara-shell').split().count(new[0]) == 1, new)
finally:
    vm.move(400, 300)
    if hand:
        sh(f'kill {hand} 2>/dev/null; true')
    sh('rm -f /tmp/wmtest/wlglobals.py /tmp/wmtest/hand.out')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3")
check("no panic", errs.strip() == '', errs)
