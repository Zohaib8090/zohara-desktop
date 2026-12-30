# session: start-compositor-shell.sh
# shell: compositor
# Emoji in the Start menu's search: typing a name lists them, Enter copies the first when nothing else matches, and
# `[launcher] emoji = false` leaves them out. Looked at in the screenshots `206-on` and `206-off`; what was copied is
# read with `wl-paste`.
CONF = '/tmp/wmtest/conf/desktop.toml'
events = lambda: sh('cat /tmp/wmtest/events.log').split()
def paste():
    return sh(ENV + " timeout 5 wl-paste -n 2>/dev/null; true")
def search(name):
    key('meta_l'); nap(2); typ('rocket'); nap(1.5); shot(name)
try:
    import os
    from drive import HERE
    ENV = 'XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=' + sh("ls /run/user/1000 | grep -E '^wayland-[0-9]+$' | tail -1").strip()
    vm.move(400, 300); nap(1)
    base = open(os.path.join(HERE, 'guest', 'session.toml')).read()
    sh(ENV + " timeout 5 wl-copy before >/dev/null 2>&1 &"); nap(1)
    search('206-on')
    key('ret'); nap(1.5)
    check("Enter copies the emoji found", paste() == '🚀', repr(paste()))
    sh(f'mkdir -p /tmp/wmtest/conf; cat > {CONF}', base.replace('[launcher]', '[launcher]\nemoji = false').encode()); nap(7)
    sh(ENV + " timeout 5 wl-copy before >/dev/null 2>&1 &"); nap(1)
    search('206-off')
    key('ret'); nap(1.5)
    check("switched off, nothing is copied", paste() == 'before', repr(paste()))
    errs = sh("grep -i -E 'panic|CRITICAL' /tmp/wmtest/shell.log")
    check("no panic or error in the shell", errs.strip() == '', errs)
finally:
    key('esc'); sh(f'rm -f {CONF}')
