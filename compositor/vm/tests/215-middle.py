# session: start-compositor-shell.sh
# shell: compositor
# The start button and programs in the middle of the bar, with the Start menu in the middle, and over the whole screen
# with the buttons' pictures off. Looked at in the screenshots `215-*`.
CONF = '/tmp/wmtest/conf/desktop.toml'
def use(launcher, taskbar):
    from drive import HERE
    import os
    base = open(os.path.join(HERE, 'guest', 'session.toml')).read()
    text = base.replace('style = "grid"', launcher)
    text = text.replace('[taskbar]', '[taskbar]\n' + taskbar) if '[taskbar]' in text else text + '\n[taskbar]\n' + taskbar + '\n'
    sh(f'mkdir -p /tmp/wmtest/conf; cat > {CONF}', text.encode()); nap(7)
try:
    vm.move(400, 300); nap(1)
    sh('WAYLAND_DISPLAY=$(ls /run/user/$(id -u) | grep -m1 -E "^wayland-[0-9]+$") XDG_RUNTIME_DIR=/run/user/$(id -u) setsid foot >/dev/null 2>&1 & true'); nap(3)
    shot('215-usual')
    use('style = "centred"', 'centred = true'); shot('215-middle')
    key('meta_l'); nap(2.5); shot('215-middle-menu'); key('esc'); nap(1)
    use('style = "full"', 'centred = true\nicons = false'); shot('215-words')
    key('meta_l'); nap(2.5); shot('215-full-menu'); key('esc'); nap(1)
    errs = sh("grep -i -E 'panic|CRITICAL|preset not used' /tmp/wmtest/shell.log || true")
    check("no panic or error in the shell", errs.strip() == '', errs)
finally:
    key('esc'); sh(f'rm -f {CONF}; pkill -x foot; true')
