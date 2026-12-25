# session: start-zshell.sh
# Super+period: the emoji picker. A search field and a grid; a search narrows the grid, Enter chooses the first emoji
# shown, which goes to the clipboard, and the card closes. The emoji used lately come first, for this session only, and
# nothing is written to disk. Escape closes without a change. The notice that a copy was made is an on-screen OSD: only
# a real screen shows it, so here the shell's event log and the clipboard (wl-paste) are read.
# QEMU calls the full stop key "dot".
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
since = lambda mark: events()[mark:]
clip = lambda: sh(ENV + " wl-paste -n 2>/dev/null").strip()

try:
    nap(5)
    mark = len(events())
    key('meta_l', 'dot'); nap(2)
    shot('660-emoji')
    new = since(mark)
    check("Super+period opens the emoji picker", 'emoji:opened' in new, new[-6:])

    # the search field has the focus: a search for thumbs and Enter chooses the thumbs up
    typ('thumbs'); nap(1)
    key('ret'); nap(2)
    new = since(mark)
    check("Enter on a search copies the first emoji shown", clip() == '\U0001F44D', repr(clip()))
    check("and the card closes", 'emoji:closed' in new, new[-6:])

    # a search for pizza: the pizza is copied
    key('meta_l', 'dot'); nap(2)
    typ('pizza'); nap(1)
    key('ret'); nap(2)
    check("a search for pizza copies the pizza", clip() == '\U0001F355', repr(clip()))

    # no search: the pizza was used last, so it is the first emoji shown and Enter copies it again
    sh(ENV + " wl-copy --clear >/dev/null 2>&1"); nap(1)
    key('meta_l', 'dot'); nap(2)
    key('ret'); nap(2)
    check("the emoji used lately come first", clip() == '\U0001F355', repr(clip()))

    # a search that matches nothing shows no emoji, so Enter copies nothing and leaves the clipboard as it was
    key('meta_l', 'dot'); nap(2)
    typ('zzqx'); nap(1)
    key('ret'); nap(1)
    check("a search with no match copies nothing", clip() == '\U0001F355', repr(clip()))
    key('esc'); nap(2)

    # Escape closes the card and changes nothing
    mark = len(events())
    key('meta_l', 'dot'); nap(2)
    key('esc'); nap(2)
    new = since(mark)
    check("Escape closes the emoji picker", 'emoji:closed' in new, new[-6:])
    check("and leaves the clipboard as it was", clip() == '\U0001F355', repr(clip()))

    # the recent list is kept in memory only: no file of the picker is written
    check("nothing is written to disk", sh("find /home/tester /tmp/wmtest -iname '*emoji*' 2>/dev/null | head -3").strip() == '')

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    key('esc'); sh(ENV + " wl-copy --clear >/dev/null 2>&1")
