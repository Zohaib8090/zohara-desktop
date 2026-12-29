# session: start3.sh
# Explicit sync (linux-drm-syncobj). It is offered when the card can signal a file and programs may hand it pictures, and
# not when the person switched it off. The test machine's virtio card can do that also without ZVM_GL, where the drawing
# itself is done in software. guest/explicit.py signals the points by hand: an unfinished picture is held, a finished one
# shown, a picture in use is not given back, the one before it is, and a destroyed subsurface with an unfinished picture
# does not freeze its window.
# NOT TESTED here: NVIDIA, two cards, a real program that uses it.
journal = sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager')
offered_now = lambda: 'wp_linux_drm_syncobj_manager_v1' in sh(ENV + ' wayland-info 2>/dev/null')
offered = offered_now()
if 'explicit sync: this card cannot do it' in journal:
    check("a card that cannot do it does not offer it", not offered)
    print('   (the rest is skipped: the virtual card cannot signal a file)')
else:
    check("it is offered, and the log says so", offered and 'explicit sync: offered' in journal, [l for l in journal.splitlines() if 'explicit' in l])
    try:
        sh(ENV + ' timeout 40 python3 -u explicit.py /tmp/wmtest/explicit.log > /tmp/wmtest/explicit.err 2>&1')
        said = sh('cat /tmp/wmtest/explicit.log /tmp/wmtest/explicit.err 2>/dev/null')
        for line in ['unfinished picture held', 'finished picture shown', 'picture in use kept', 'old picture given back',
                     'window answered after an unfinished subsurface was destroyed']:
            check(line, line in said.splitlines(), said)
    finally:
        sh('pkill -f explicit.py; rm -f /tmp/wmtest/explicit.log /tmp/wmtest/explicit.err')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic\\|a program.s request caused a fault' | tail -3")
check("no panic", errs.strip() == '', errs)
session('sh /tmp/wmtest/start3.sh', ['ZOHARA_NO_EXPLICIT_SYNC=1'])
said = sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager')
check("switched off it is not offered, and the log says so", not offered_now() and ('explicit sync: switched off' in said), [l for l in said.splitlines() if 'explicit' in l])
