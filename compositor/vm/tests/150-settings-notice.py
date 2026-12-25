# session: start-zshell.sh
# A settings file that cannot be used is said on the screen, and the notice goes once the file is right.
# NOT RUN YET (written without a virtual machine at hand). Look at 150-*.png too: the words of the notification.
cfg = '/home/tester/.config/zohara/compositor.toml'
events = lambda: [e for e in sh('cat /tmp/wmtest/events.log').splitlines() if e.startswith('settings:')]
notice = lambda: sh(ENV + ' cat $XDG_RUNTIME_DIR/zohara-settings-notice-$WAYLAND_DISPLAY')
def write(text):
    sh(f'mkdir -p /home/tester/.config/zohara && cat > {cfg}', text.encode()); nap(4.5)
try:
    write('[display]\nscale = 1\n'); check("a good file says nothing", notice() == '' and events()[-1:] in ([], ['settings:fine']), (notice(), events()))
    write('[display\nscale = 1\n'); shot('150-refused')
    check("a broken file is said, with the file's name", events()[-1:] == ['settings:refused'] and notice().startswith(f'refused\n{cfg}\n'), (notice(), events()))
    write('[window_rules]\nfoot = "sideways"\n'); shot('150-partly')
    check("an entry that is left out is said", events()[-1:] == ['settings:partly'] and 'foot' in notice(), (notice(), events()))
    write('[display]\nscale = 1\n'); shot('150-fine'); check("the notice goes once the file is right", events()[-1:] == ['settings:fine'] and notice() == '', (notice(), events()))
    write('scale = [\n'); sh(f'rm -f {cfg}'); nap(4.5); check("or once it is taken away", events()[-1:] == ['settings:fine'], events()[-3:])
finally:
    sh(f'rm -f {cfg}')
