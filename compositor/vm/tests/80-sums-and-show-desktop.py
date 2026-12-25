# session: start-zshell.sh
# Show desktop: the bar's strip sends `show-desktop toggle` to the compositor's control socket. This test sends that line
# itself (the click on the strip is not tested here): the windows in the middle of the screen go, a second line brings
# them back. Screens are compared by pixels, as test 71 does. The strip's place and look are not tested.
# Start menu sums: a sum typed in the search gives its answer under the search box, and Enter copies the answer to the
# clipboard. A broken sum gives no answer and Enter copies nothing. The shell logs `search:TEXT` for each change of the
# search text, so the text that arrived is checked there; the copy is read back with wl-paste. The look of the answer
# line is only kept as a screenshot for a person to look at.
events = lambda: sh('cat /tmp/wmtest/events.log').split()
clip = lambda: sh(ENV + ' wl-paste -n 2>/dev/null').strip()
def open_menu():
    click(25, 776); nap(1.5)
def close_menu():
    click(900, 300); nap(1)
sh(ENV + ' wl-copy --clear'); nap(0.5)
try:
    open_menu()
    typ('2+3*(4-1)'); nap(1); shot('800-sum')
    check("the typed sum reaches the search", 'search:2+3*(4-1)' in events(), events()[-5:])
    key('ret'); nap(1)
    check("Enter copies the answer of a sum", clip() == '11', clip())
    sh(ENV + ' wl-copy --clear'); nap(0.5)
    key('ctrl', 'a'); key('backspace')
    typ('2+'); nap(0.5); key('ret'); nap(1)
    check("an unfinished sum copies nothing", clip() == '', clip())
    close_menu()
finally:
    sh(ENV + ' wl-copy --clear')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3"); check("no panic", errs.strip() == '', errs)

# one datagram to the compositor's control socket, as the shell sends it
def ctl(line):
    sh(ENV + f' CTL="{line}" ' + "python3 -c 'import os,socket; s = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM); "
       "s.sendto(os.environ[\"CTL\"].encode(), os.environ[\"XDG_RUNTIME_DIR\"] + \"/zohara-control-\" + os.environ[\"WAYLAND_DISPLAY\"])'")
    nap(10)
def middle(a, b):
    points = [(x, y) for x in range(300, 900, 40) for y in range(200, 600, 40)]
    return [p for p in points if pixel(a, *p) != pixel(b, *p)]
hidden = False
try:
    shot('800-open')
    ctl('show-desktop toggle'); hidden = True; shot('801-desktop')
    check("the request minimises the windows in the middle", len(middle('800-open', '801-desktop')) > 0, len(middle('800-open', '801-desktop')))
    ctl('show-desktop toggle'); hidden = False; shot('802-back')
    check("a second request brings them back", middle('800-open', '802-back') == [], middle('800-open', '802-back'))
finally:
    # only undo what this test hid: a second request here would hide the windows again
    if hidden:
        ctl('show-desktop toggle')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3"); check("no panic after show desktop", errs.strip() == '', errs)
