# session: start-frames.sh
# env: ZOHARA_TEST_SCREEN_MM=200x125
# The size from a screen's DPI, and the windows nobody can see. 200x125 mm at the VM's 1280x800 is about 163 DPI, which
# would be 1.5 outside a laptop; 1.25 leaves less than 1280x720, so the scale steps down to 1. The compositor logs
# "screen Virtual-1 DPI N, scale S" when the screen is arranged. BACK (framecount.py) is hidden under TWO while TWO is
# maximised: its count of frames a second (logged as "BACK frames N") must fall to about 1, and must be full again
# when TWO is restored, and while the overview is open.
# Not proven: real panels' EDID sizes; a GTK program reporting its own scale (not checked here); that GTK declares its
# window opaque, which the hidden-window checks depend on (if they fail, look at that first). framecount.py must redraw
# at every tick, or GTK ticks by its own clock whatever the compositor says. A later check is needed
# with a 2560x1600 mode, which would give 2 at this size.
import re

dpi_line = lambda: sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -a 'screen Virtual-1 DPI' | tail -1").strip()
frames = lambda: [int(v) for v in re.findall(r'^BACK frames (\d+)$', sh('cat /tmp/wmtest/back.log 2>/dev/null'), re.M)]

line = dpi_line()
check("the screen's DPI is logged with its size: about 163, and scale 1 (the 720-line floor)", re.search(r'DPI 1[56]\d, scale 1$', line), line)

key('meta_l', 'up'); nap(4)
hidden = frames()[-3:]
check("under a maximised window BACK is told to draw about once a second", hidden and max(hidden) <= 2, hidden)

key('meta_l', 'w'); nap(3)
overview = frames()[-2:]
check("while the overview is open BACK draws every frame", overview and min(overview) >= 30, overview)
key('meta_l', 'w'); nap(3)
closed = frames()[-2:]
check("when the overview closes BACK is hidden again", closed and max(closed) <= 2, closed)

before = len(frames())
key('meta_l', 'down'); nap(3)
restored = frames()[before:]
check("when TWO is restored BACK is full again within about a second", restored and max(restored[-2:]) >= 30, restored)

errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("no panic", errs.strip() == '', errs)
