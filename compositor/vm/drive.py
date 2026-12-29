"""Driving the test VM: sessions, mouse, keyboard, touch, screenshots and the test programs' logs."""
import contextlib, io, os, re, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
D = os.environ.get('ZVM_DIR', os.path.expanduser('~/zohara-vm/touch-test'))
os.environ['ZOHARA_VM_DIR'] = D
sys.path.insert(0, HERE)
import qmp as vm  # noqa: E402

G = [os.path.join(HERE, 'vm.sh'), 'ssh']
SHOTS = os.path.join(D, 'wm')
os.makedirs(SHOTS, exist_ok=True)
BINARY = os.path.join(HERE, 'out', 'zohara-session')
results = []
# the VM has a virtual graphics card that draws with the host's (`ZVM_GL=1 vm.sh start`)
GPU = bool(os.environ.get('ZVM_GL'))
# the VM has a second virtual graphics card with a screen of its own (`ZVM_GPUS=2 vm.sh start`)
SECOND_CARD = os.environ.get('ZVM_GPUS') == '2'
# the environment of a program started by a test inside the running session
ENV = ("cd /tmp/wmtest; export XDG_RUNTIME_DIR=/run/user/1000 GSK_RENDERER=cairo GDK_BACKEND=wayland NO_AT_BRIDGE=1 "
       "WAYLAND_DISPLAY=$(sudo journalctl _COMM=zohara-session --no-pager | grep -o 'ready on wayland-[0-9]*' | tail -1 "
       "| grep -o 'wayland-[0-9]*');")

def sh(command, data=None):
    r = subprocess.run(G + [command], input=data, capture_output=True, timeout=90)
    return r.stdout.decode(errors='replace')

def nap(t=1.2):
    time.sleep(t)

def wait_for(what, timeout=30, step=0.5):
    end = time.time() + timeout
    while time.time() < end:
        if what():
            return True
        time.sleep(step)
    return False

def prepare():
    """Copies the compositor and the test programs into the VM and starts the virtual touchscreen."""
    sh('cat > /tmp/zohara-session && sudo install -m755 /tmp/zohara-session /usr/local/bin/zohara-session', open(BINARY, 'rb').read())
    tar = subprocess.run(['tar', '-C', os.path.join(HERE, 'guest'), '-c', '.'], capture_output=True, check=True).stdout
    sh('rm -rf /tmp/wmtest; mkdir -p /tmp/wmtest && tar -C /tmp/wmtest -x', tar)
    # the screenshot program of this machine, when it has one, so the VM needs no download; where the package has it, as the
    # compositor takes it from nowhere else
    if os.path.exists('/usr/bin/grim'):
        sh('cat > /tmp/grim && sudo rm -f /usr/local/bin/grim; [ -e /usr/bin/grim ] || sudo install -m755 /tmp/grim /usr/bin/grim', open('/usr/bin/grim', 'rb').read())
    lock = os.path.join(HERE, 'out', 'zohara-lock')
    if os.path.exists(lock):
        sh('cat > /tmp/zohara-lock && sudo install -m755 /tmp/zohara-lock /usr/local/bin/zohara-lock', open(lock, 'rb').read())
        # package-test.sh takes the package's own away again, and without it the screen does not lock
        sh('sudo tee /etc/pam.d/zohara-lock >/dev/null', open(os.path.join(HERE, '../../packaging/zohara-lock.pam'), 'rb').read())
    record = os.path.join(HERE, 'out', 'zohara-record')
    if os.path.exists(record):
        sh('cat > /tmp/zohara-record && sudo install -m755 /tmp/zohara-record /usr/local/bin/zohara-record', open(record, 'rb').read())
    shell = os.path.join(HERE, 'out', 'zohara-shell')
    if os.path.exists(shell):
        sh('cat > /tmp/wmtest/zohara-shell && chmod 755 /tmp/wmtest/zohara-shell', open(shell, 'rb').read())
        # the compositor's keys start it by name
        sh('sudo install -m755 /tmp/wmtest/zohara-shell /usr/local/bin/zohara-shell')
    runner = os.path.join(HERE, 'out', 'zohara-surface-runner')
    if os.path.exists(runner):
        sh('cat > /tmp/wmtest/zohara-surface-runner && chmod 755 /tmp/wmtest/zohara-surface-runner', open(runner, 'rb').read())
    sh('sudo pkill -f "^python3 /tmp/wmtest/finger.py"; sudo pkill -f "^python3 /tmp/finger.py"; sudo rm -f /tmp/finger.fifo; '
       'sudo sh -c "setsid python3 /tmp/wmtest/finger.py /tmp/finger.fifo >/tmp/finger.log 2>&1 </dev/null &"')
    if not wait_for(lambda: 'ok' in sh('test -p /tmp/finger.fifo && echo ok')):
        raise RuntimeError('the virtual touchscreen did not start')

# set when an earlier run.py has already copied the programs into this VM
_prepared = os.environ.get('ZVM_PREPARED') == '1'

# the arguments the compositor gives its own shell (`--shell`, see shell_proc.rs) in the tests that take it
SHELL_ARGS = '--config-dir /tmp/wmtest/conf --event-log /tmp/wmtest/events.log --apps-dir /tmp/wmtest/apps --ctl-fifo /tmp/wmtest/ctl'

def session(run, env=(), shell=False, keep_choices=False, autostart=False, sharing=False):
    """A fresh compositor on console 3, running `run`; returns once its programs are on the screen. With `shell`, the
    compositor starts zohara-shell itself (test 99 and 102), with the test's config and control pipe made here first.
    With `autostart` it starts the programs of the usual autostart folders too (test 163)."""
    global _prepared
    sh('sudo systemctl stop zt 2>/dev/null')
    # a text size that an earlier test chose would move everything this one clicks
    # pins and counts of the start menu from an earlier test would move what stands under them
    # the accessibility choices of an earlier test (sticky keys, a magnifier) would stay on; test 118 keeps them itself
    choices = '' if keep_choices else ' ~/.local/state/zohara/access.toml ~/.local/state/zohara/wallpaper.toml'
    bus = 'XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus'
    sh(f'rm -f ~/.local/state/zohara/text-size.toml ~/.local/state/zohara/motion.shell ~/.local/state/zohara/start-pins.txt ~/.local/state/zohara/app-use.tsv{choices}; '
       f'{bus} gsettings reset org.gnome.desktop.interface text-scaling-factor 2>/dev/null; '
       f'{bus} gsettings reset org.gnome.desktop.interface enable-animations 2>/dev/null; true')
    if not _prepared:
        prepare()
        _prepared = True
    flags = ' --autostart' if autostart else ''
    # GSK_RENDERER: a GTK program the compositor starts itself (Super+R) inherits the software driver override above,
    # and GTK's GL renderer crashes with it
    if shell:
        # made before the compositor starts, so the shell finds them whatever order the programs start in
        sh('cd /tmp/wmtest && rm -f ctl && mkfifo ctl && rm -rf conf && mkdir -p conf && cp session.toml conf/desktop.toml')
        flags += ' --shell' + ''.join(f' --shell-arg {a}' for a in SHELL_ARGS.split())
        env = list(env) + ['GSK_RENDERER=cairo', 'GDK_BACKEND=wayland', 'NO_AT_BRIDGE=1']
    if sharing:
        # what the package installs, and what zohara-session-start tells the services
        for name, place in (('share-portal.conf', '/usr/share/zohara/'), ('zohara-portals.conf', '/usr/share/xdg-desktop-portal/'),
                            ('zohara-session.target', '/usr/lib/systemd/user/')):
            sh(f'sudo mkdir -p {place} && sudo tee {place}{name} >/dev/null', open(os.path.join(HERE, '../../packaging', name), 'rb').read())
        flags += ' --sharing'
        env = list(env) + ['XDG_CURRENT_DESKTOP=Zohara']
        tell = ('export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; systemctl --user daemon-reload; '
                'systemctl --user stop zohara-session.target xdg-desktop-portal; dbus-update-activation-environment --systemd '
                'WAYLAND_DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_TYPE; systemctl --user start zohara-session.target')
        sh('cat > /tmp/wmtest/tell.sh', tell.encode())
        flags += ' --run "sh /tmp/wmtest/tell.sh"'
    sh("sudo chvt 1; sleep 1; sudo systemctl reset-failed zt 2>/dev/null; rm -f /tmp/wmtest/*.log; "
       "sudo systemd-run --unit=zt --collect -p User=tester -p PAMName=zohara-test -p TTYPath=/dev/tty3 -p TTYReset=yes "
       "-p TTYVHangup=yes -p TTYVTDisallocate=yes -p StandardInput=tty-fail -p StandardOutput=journal -p StandardError=journal "
       "-E XDG_SESSION_TYPE=wayland -E LIBSEAT_BACKEND=logind -E RUST_BACKTRACE=1 "
       f"{'' if GPU else '-E MESA_LOADER_DRIVER_OVERRIDE=kms_swrast -E GSK_RENDERER=cairo '}"
       + ''.join(f"-E '{e}' " for e in env) +
       f"/usr/local/bin/zohara-session --drm{flags} --run '{run}' >/dev/null 2>&1; sleep 3; sudo chvt 3")
    if not wait_for(lambda: state('two') != {}, 40):
        raise RuntimeError('the test programs did not appear:\n' + sh('sudo journalctl -u zt --no-pager | tail -20'))
    if 'start2' in run and not wait_for(lambda: 'dock up' in last('dock', 'up'), 30):
        raise RuntimeError('the second bar did not appear')
    # a slow machine may show the window well before it can be typed into
    if not wait_for(lambda: state('two').get('active'), 30):
        raise RuntimeError('the front window never became active')
    nap(3)
    # clicks are scaled by the size of the last picture, which may be left from a test that changed the screen
    if not GPU:  # QEMU cannot take a picture of that card
        shot('start')

def log(n):
    return sh(f"grep -a '^[A-Za-z]* ' /tmp/wmtest/{n}.log").splitlines()

def state(n):
    s = [l for l in log(n) if ' state ' in l]
    if not s:
        return {}
    return {k: (int(v) if v.isdigit() else v == 'True') for k, v in re.findall(r'(\w+)=(\w+)', s[-1])}

def last(n, what):
    s = [l for l in log(n) if what in l]
    return s[-1] if s else ''

def shot(n):
    nap(0.5)
    with contextlib.redirect_stdout(io.StringIO()):
        vm.shot(f'{SHOTS}/{n}.png')

def shot_card(n, device):
    """A picture of the screen on another graphics card (its QEMU id)."""
    nap(0.5)
    with contextlib.redirect_stdout(io.StringIO()):
        vm.shot(f'{SHOTS}/{n}.png', device)

def check(name, ok, info=''):
    results.append(bool(ok))
    print(('PASS ' if ok else 'FAIL ') + name + ('' if ok else '   -> ' + str(info)), flush=True)

def click(x, y):
    vm.click(x, y)
    nap()

def key(*codes):
    vm.press(*codes)
    nap()

def typ(text):
    vm.type_text(text)
    nap()

def button(down):
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': 'left', 'down': down}}]})

def drag(x1, y1, x2, y2, n=12):
    vm.move(x1, y1)
    nap(0.2)
    button(True)
    nap(0.2)
    for i in range(1, n + 1):
        vm.move(x1 + (x2 - x1) * i // n, y1 + (y2 - y1) * i // n)
        time.sleep(0.05)
    nap(0.3)
    button(False)
    nap()

def finger(*lines):
    for line in lines:
        sh(f"echo '{line}' > /tmp/finger.fifo")
        nap(0.1)
    nap(1.4)

def fetch(command, name):
    """The bytes a command prints in the VM, saved among the screenshots."""
    r = subprocess.run(G + [command], capture_output=True, timeout=90)
    path = f'{SHOTS}/{name}'
    open(path, 'wb').write(r.stdout)
    return path

def pixel(name, x, y):
    r = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-format', f'%[hex:p{{{x},{y}}}]', 'info:'], capture_output=True, text=True)
    return r.stdout[:6].upper()
