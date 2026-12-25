# session: start3.sh
# env: ZOHARA_ALLOW_SCREEN_CONFIG=1
# env: ZOHARA_TEST_PANEL=Virtual-1
# env: XDG_STATE_HOME=/tmp/zs95-state
# The lid's state over what happens while it is shut: a "Keep these screens?" asked under the shut lid does not bring the
# dark panel back after the lid is opened, and a lid opened while another console is in front lights the panel on the way
# back (logind's LidClosed is asked). Here Virtual-1 is the laptop's panel. Needs two screens: `ZVM_GPUS=2 vm.sh start`;
# with one screen this is skipped. Not covered: screens plugged or unplugged under the shut lid (the VM has no hot plug).
import re
STATE = '/tmp/zs95-state'
PANEL, OTHER = 'Virtual-1', 'Virtual-2'
ENVS = ['ZOHARA_ALLOW_SCREEN_CONFIG=1', f'ZOHARA_TEST_PANEL={PANEL}', f'XDG_STATE_HOME={STATE}']
cfg = '~/.config/zohara/compositor.toml'
randr = lambda *a: sh(ENV + " timeout 20 python3 randr.py " + ' '.join(f"'{x}'" for x in a) + " 2>&1").strip()
def screens():
    # connector -> lit, as randr reports them
    return {n: int(e) == 1 for n, e in re.findall(r'head (\S+) enabled=(\d)', randr('list'))}
both = lambda s: len(s) == 2 and all(s.values())
dark = lambda s: not s.get(PANEL, True) and s.get(OTHER, False)
def lid(word):
    sh(f'echo {word} > /tmp/zl95/lid'); nap(2)
if not SECOND_CARD:
    print('   (skipped: the VM has one graphics card; ZVM_GPUS=2 vm.sh start)')
else:
    try:
        sh(f'rm -f {cfg}; sudo rm -rf {STATE}; sudo mkdir -p {STATE}; sudo chown tester {STATE}')
        session('sh /tmp/wmtest/start3.sh', ENVS); nap(2)
        check("two screens are lit at the start", both(screens()), screens())
        sh('sudo pkill -f "^python3 /tmp/wmtest/lid[.]py"; rm -rf /tmp/zl95; mkdir -p /tmp/zl95')
        # logind's own handling of this switch is held off; its LidClosed still follows the switch
        sh('sudo sh -c "setsid systemd-inhibit --what=handle-lid-switch:sleep sleep 200 >/dev/null 2>&1 </dev/null &"')
        sh('sudo sh -c "setsid python3 /tmp/wmtest/lid.py /tmp/zl95/lid >/tmp/zl95/lid.err 2>&1 </dev/null &"'); nap(4)
        lid('close')
        check("the lid shut turns the panel off", dark(screens()), (screens(), sh('cat /tmp/zl95/lid.err')))
        # Mirror lights the panel again and asks; the lid is opened before the answer
        key('meta_l', 'p'); nap(0.8); key('down'); key('ret'); nap(1)
        lid('open'); nap(16)
        check("after the question's time both screens are still lit", both(screens()), randr('list'))
        lid('close')
        sh('sudo chvt 1'); nap(3); lid('open'); sh('sudo chvt 3'); nap(5)
        check("the lid opened on another console: the panel is lit on the way back", both(screens()), randr('list'))
        errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
        check("no panic", errs.strip() == '', errs)
    finally:
        sh('sudo chvt 3')
        sh("sudo pkill -f '^python3 /tmp/wmtest/lid[.]py'; sudo pkill -f '[s]ystemd-inhibit --what=handle-lid-switch'")
        sh(f'rm -f {cfg}; sudo rm -rf {STATE} /tmp/zl95')
        key('esc')
