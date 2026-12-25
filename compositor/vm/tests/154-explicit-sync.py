# session: start3.sh
# Explicit sync (linux-drm-syncobj). It is offered only when the session draws with a graphics card that can do it, so the
# checks need the VM started with ZVM_GL=1; without a card it must not be offered. guest/explicit.py signals the points by
# hand: an unfinished picture is held, a finished one shown, a picture in use is not given back, the one before it is, and
# a destroyed subsurface with an unfinished picture does not freeze its window.
# NOT TESTED here: NVIDIA, two cards, a real program that uses it.
journal = sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager')
offered = 'wp_linux_drm_syncobj_manager_v1' in sh(ENV + ' wayland-info 2>/dev/null')
if not GPU:
    check("without a graphics card it is not offered", not offered)
elif 'explicit sync: this card cannot do it' in journal:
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
