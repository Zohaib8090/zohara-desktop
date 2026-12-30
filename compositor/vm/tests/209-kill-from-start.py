# session: start-compositor-shell.sh
# shell: compositor
# `kill name` in the Start menu lists the person's program and Enter ends it; `end_programs = false` leaves it alone.
# Looked at in the screenshots `209-kill` and `209-off`.
CONF = '/tmp/wmtest/conf/desktop.toml'
running = lambda: sh('pgrep -x zzsleeper || true').strip() != ''
def start():
    sh('cp /usr/bin/sleep /tmp/wmtest/zzsleeper; setsid /tmp/wmtest/zzsleeper 600 >/dev/null 2>&1 &'); nap(1)
def search(text, name):
    key('meta_l'); nap(2); typ(text); nap(1.5); shot(name); key('ret'); nap(2)
try:
    import os
    from drive import HERE
    vm.move(400, 300); nap(1)
    start()
    check("the program to end is running", running())
    search('kill zzsleep', '209-kill')
    check("Enter ended it", not running())
    base = open(os.path.join(HERE, 'guest', 'session.toml')).read()
    sh(f'mkdir -p /tmp/wmtest/conf; cat > {CONF}', base.replace('[launcher]', '[launcher]\nend_programs = false\nweb_search = "off"').encode()); nap(7)
    start()
    search('kill zzsleep', '209-off')
    check("switched off, it is left running", running())
    errs = sh("grep -i -E 'panic|CRITICAL' /tmp/wmtest/shell.log")
    check("no panic or error in the shell", errs.strip() == '', errs)
finally:
    key('esc'); sh(f'rm -f {CONF}; pkill -x zzsleeper; true')
