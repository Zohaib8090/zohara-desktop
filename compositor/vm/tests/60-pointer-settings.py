# session: start3.sh
# The pointer settings in the [touchpad] and [mouse] sections are read without a mistake; a wrong value is refused
# with its name in the log, and the session keeps running. The VM has no touchpad, so tap, touchpad switching and
# scrolling are not felt here, only read.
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
    new = written_since(before, '[touchpad]\ndisable_while_typing = false\noff_with_mouse = true\nsecondary_click = "corner"\n'
                                'acceleration = "flat"\nleft_handed = false\nscroll_speed = 2.5\n\n'
                                '[mouse]\nnatural_scroll = false\nacceleration = "adaptive"\nleft_handed = false\nscroll_speed = 0.5\n')
    check("the pointer settings are read without a mistake", 'settings not used' not in new, new[-300:])
    for text, word in [
        ('[mouse]\nscroll_speed = 11\n', 'scroll_speed'),
        ('[touchpad]\nscroll_speed = 0.05\n', 'scroll_speed'),
        ('[touchpad]\nsecondary_click = "diagonal"\n', 'secondary_click'),
        ('[mouse]\nacceleration = "fast"\n', 'acceleration'),
        ('[touchpad]\noff_with_mouse = 1\n', 'off_with_mouse'),
        ('[mouse]\nleft_handed = "yes"\n', 'left_handed'),
    ]:
        before = journal()
        new = written_since(before, text)
        check(f"a wrong {word} is refused with its name", 'settings not used' in new and word in new, new[-300:])
    check("the session is still running", sh('pgrep -nx zohara-session').strip() != '', 'no zohara-session')
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3"); check("no panic", errs.strip() == '', errs)
finally:
    sh(f'rm -f {cfg}')
