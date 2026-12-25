# session: start3.sh
# The [keyboard] num_lock setting is read without a mistake, and a wrong value is refused with its name in the log.
# What Num Lock is when the session starts is not seen here: this test does not restart the session, so it needs a
# start with the file in place. Super+Space (next layout) does nothing with the one layout of the virtual machine,
# and the session keeps running.
cfg = '~/.config/zohara/compositor.toml'
journal = lambda: sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager')
def settings(text):
    sh(f'mkdir -p ~/.config/zohara && cat > {cfg}', text.encode()); nap(2.5)
def written_since(before, text):
    # the log only grows, so what is new is what came after the settings were written
    settings(text)
    return journal()[len(before):]
sh(f'rm -f {cfg}')
try:
    before = journal()
    new = written_since(before, '[keyboard]\nlayout = "us"\nnum_lock = true\n')
    check("num_lock = true is read without a mistake", 'settings not used' not in new, new[-300:])
    before = journal()
    new = written_since(before, '[keyboard]\nnum_lock = "on"\n')
    check("a wrong num_lock is refused with its name", 'settings not used' in new and 'num_lock' in new, new[-300:])
    key('meta_l', 'spc'); nap()
    check("Super+Space with one layout changes nothing, the session runs", sh('pgrep -nx zohara-session').strip() != '', 'no zohara-session')
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3"); check("no panic", errs.strip() == '', errs)
finally:
    sh(f'rm -f {cfg}')
