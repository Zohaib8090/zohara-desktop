# session: start-compositor-shell.sh
# shell: compositor
# sharing: on
# Fourteen shares one after another, of the screen and of a still window: each must bring its picture, and the sharing
# program must not end. It did in about one share in five, on a protocol error of its own making, until
# src/session/sharer_capture.rs forgave the second request.
from sharing import *
check("bar", wait_for(lambda: any(e.startswith("bar:mapped") for e in events()), 20))
bad = []
for n in range(14):
    window = n % 2 == 1
    share(2 if window else 3)
    (choose_window if window else choose_screen)()
    good = answered(0) and wait_for(lambda: middle() not in ("?", "000000"), 12)
    print("share", n, "window" if window else "screen", good, (frames() or [0])[-1], middle(), flush=True)
    if not good:
        bad.append(n)
    stop(); nap(1.5)
check("every share brought its picture", not bad, bad)
errors = sh("sudo journalctl -b _UID=1000 --since '-9 min' --no-pager | grep -c 'wl_display_dispatch failed: Protocol error'").strip()
check("the sharing program met no protocol error", errors == "0", errors)
# it also crashes of its own now and then as a program closes its share (upstream); the desktop starts it again
print("      times it stopped:", journal().count("screen sharing program stopped"), flush=True)
