# session: start3.sh
# env: ZOHARA_ALLOW_SCREEN_CONFIG=1
# env: ZOHARA_TEST_PANEL=Virtual-1
# env: XDG_STATE_HOME=/tmp/zs-state
# The layout kept on the displays panel is remembered for the set of screens plugged, and comes back in the next session;
# the lid shut with another screen lit turns the laptop's own panel (here Virtual-1, named by ZOHARA_TEST_PANEL) dark,
# and opening it lights the panel again. Needs two screens: `ZVM_GPUS=2 vm.sh start`; with one screen this is skipped.
# Not covered: a set of screens plugged in after the start (the VM has no hot plug), and the lid shut with the other
# screen unplugged (the screens cannot be unplugged in the VM).
import re
STATE = '/tmp/zs-state'
PANEL, OTHER = 'Virtual-1', 'Virtual-2'
ENVS = ['ZOHARA_ALLOW_SCREEN_CONFIG=1', f'ZOHARA_TEST_PANEL={PANEL}', f'XDG_STATE_HOME={STATE}']
cfg = '~/.config/zohara/compositor.toml'
memory = lambda: sh(f'sudo cat {STATE}/zohara/screens.toml 2>/dev/null')
randr = lambda *a: sh(ENV + " timeout 20 python3 randr.py " + ' '.join(f"'{x}'" for x in a) + " 2>&1").strip()
def screens():
    # connector -> lit, as randr reports them
    return {n: int(e) == 1 for n, e in re.findall(r'head (\S+) enabled=(\d)', randr('list'))}
lit = lambda s, n: s.get(n, False)
journal = lambda: sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager')
if not SECOND_CARD:
    print('   (skipped: the VM has one graphics card; ZVM_GPUS=2 vm.sh start)')
else:
    try:
        sh(f'rm -f {cfg}; sudo rm -rf {STATE}; sudo mkdir -p {STATE}; sudo chown tester {STATE}')
        session('sh /tmp/wmtest/start3.sh', ENVS); nap(2)
        s = screens()
        check("two screens are lit, and the test panel is one of them", len(s) == 2 and all(s.values()) and PANEL in s, s)
        key('meta_l', 'p'); nap(0.8)
        key('down'); key('down'); key('down'); key('ret'); nap(1.0)
        s = screens()
        check("Second screen only turns the panel dark and asks to keep it", not lit(s, PANEL) and lit(s, OTHER), (s, randr('list')))
        key('left'); key('ret'); nap(1.0)
        check("Left and Enter keep the layout: the panel stays dark", not lit(screens(), PANEL), screens())
        check("and it is written to the state file, with the panel off", re.search(r'name = "(Virtual-1|RHT QEMU Monitor 0)"\nenabled = false', memory()) is not None and 'enabled = true' in memory(), memory())
        session('sh /tmp/wmtest/start3.sh', ENVS); nap(2)
        s = screens()
        check("in the next session the kept layout comes back: the panel is still dark", not lit(s, PANEL) and lit(s, OTHER), (s, randr('list')))
        # Extend lights both again, with no question, and that is kept too
        key('meta_l', 'p'); nap(0.8); key('down'); key('down'); key('ret'); nap(1.0)
        check("Extend lights both screens", all(lit(screens(), n) for n in (PANEL, OTHER)), screens())
        # the lid: a test switch made with uinput, as in test 39
        sh('sudo pkill -f "^python3 /tmp/wmtest/lid.py"; sudo pkill -f "[s]ystemd-inhibit --what=handle-lid-switch"; rm -rf /tmp/zl; mkdir -p /tmp/zl')
        sh('sudo sh -c "setsid systemd-inhibit --what=handle-lid-switch:sleep sleep 300 >/dev/null 2>&1 </dev/null &"')
        sh('sudo sh -c "setsid python3 /tmp/wmtest/lid.py /tmp/zl/lid >/tmp/zl/lid.err 2>&1 </dev/null &"'); nap(4)
        sh('echo close > /tmp/zl/lid'); nap(2)
        s = screens()
        check("the lid shut with the other screen lit turns the panel off", not lit(s, PANEL) and lit(s, OTHER), (s, sh('cat /tmp/zl/lid.err')))
        names = [n for n in ('one', 'two') if state(n) == {}]
        shot_card('89-other', 'gpu2')
        check("the windows are on the screen that is lit", names == [] and pixel('89-other', 392, 400) in ('F6F5F4', 'FAFAFB', 'FAFAFA'), pixel('89-other', 392, 400))
        sh('echo open > /tmp/zl/lid'); nap(2)
        s = screens()
        check("opening the lid lights the panel again", all(lit(s, n) for n in (PANEL, OTHER)), (s, sh('cat /tmp/zl/lid.err')))
        errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
        check("no panic", errs.strip() == '', errs)
    finally:
        sh("sudo pkill -f '^python3 /tmp/wmtest/lid.py'; sudo pkill -f '[s]ystemd-inhibit --what=handle-lid-switch'")
        sh(f'rm -f {cfg}')
        key('esc')
