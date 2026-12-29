# session: none
# Charger cards, the automatic battery saver, dimming on battery, the keyboard light and the even brightness curve
# (D126), against stand-in folders for the supplies, the backlight and the keyboard light. The power mode is the VM's
# own power-profiles-daemon (as test 115), put back at the end.
# 1. The battery discharges at 57%; the charger comes and goes: one card each. At 20% on battery the power mode goes to
#    power saver, the light to 70% of what it was (on the curve) and the taskbar shows a leaf; the charger puts both
#    back. A light changed by a key in between is left alone. dim_on_battery = 30 is checked the same way.
# 2. keyboard_light_off_after = 5 puts the keyboard light out and a key brings it back; with the setting at 0 it goes
#    out only with the screens.
# The curve, with max 1000: raw = 10 + 990 * (percent/100)^2.
# 3. A mode the saver left behind is put back as the shell starts, unless only the shell started again. Pictures 1520, 1521.
# NOT TESTED: real ACPI events, a real panel's curve, a real keyboard light through logind, that power saver takes effect.
import os

PS, BL, LEDS = '/tmp/zt152/supply', '/tmp/zt152/backlight', '/tmp/zt152/leds'
CFG = '~/.config/zohara/compositor.toml'
ENVS = [f'ZOHARA_POWER_SUPPLY_DIR={PS}', f'ZOHARA_BACKLIGHT_DIR={BL}', f'ZOHARA_LEDS_DIR={LEDS}']
lines = lambda name: sh(f'cat /tmp/wmtest/{name} 2>/dev/null').splitlines()
events = lambda: lines('events.log')
said = lambda line: sum(e == line for e in events())
light = lambda: int(sh(f'cat {BL}/panel/brightness').strip() or -1)
kbd = lambda: int(sh(f'cat {LEDS}/test::kbd_backlight/brightness').strip() or -1)
mode = lambda: sh('powerprofilesctl get').strip()
curve = lambda p: int(10 + 990 * (p / 100) ** 2 + 0.5)


def percent(raw):
    return int(max(raw - 10, 0) ** 0.5 / 990 ** 0.5 * 100 + 0.5)


def put(path, value):
    sh(f'echo {value} > {path}')


def supply(online=None, capacity=None):
    if capacity is not None:
        put(f'{PS}/BAT0/capacity', capacity)
    if online is not None:
        put(f'{PS}/BAT0/status', 'Charging' if online else 'Discharging')
        put(f'{PS}/AC/online', 1 if online else 0)


def config(text):
    sh(f'mkdir -p ~/.config/zohara && printf "{text}" > {CFG}'); nap(3)


def press(name):
    sh('sudo python3 /tmp/wmtest/hotkey.py ' + name); nap(2)


sh(f'rm -rf /tmp/zt152; mkdir -p {PS}/BAT0 {PS}/AC {BL}/panel {LEDS}/test::kbd_backlight ~/.config/zohara; rm -f {CFG}')
for path, value in [(f'{PS}/BAT0/type', 'Battery'), (f'{PS}/AC/type', 'Mains'), (f'{BL}/panel/max_brightness', 1000),
                    (f'{BL}/panel/brightness', 500), (f'{LEDS}/test::kbd_backlight/max_brightness', 3),
                    (f'{LEDS}/test::kbd_backlight/brightness', 2)]:
    put(path, value)
supply(online=False, capacity=57)
before_mode = mode()
sh('powerprofilesctl set balanced')
# no idle lock in the way
config('[power]\\nscreen_off_after = 0\\nsuspend_after_on_battery = 0\\n')
session('sh /tmp/wmtest/start-zshell.sh', env=ENVS)
try:
    # the test bar has no status button, and the leaf is in it (as test 43)
    base = open(os.path.join(HERE, 'guest', 'session.toml')).read()
    with_status = base.replace('[[bar.part]]\ntype = "clock"', '[[bar.part]]\ntype = "quick-settings"\n\n[[bar.part]]\ntype = "clock"')
    sh('cat > /tmp/wmtest/conf/desktop.toml', with_status.encode())
    nap(5)
    check("the preset with the status button is taken", any(e.startswith('preset:reloaded') for e in events()), events()[-5:])
    supply(online=True)
    check("the charger coming shows one card", wait_for(lambda: said('notice charger on 57 0') == 1, 10), events()[-6:])
    supply(online=False)
    check("and going, one", wait_for(lambda: said('notice charger off 57 0') == 1, 10), events()[-6:])
    nap(3)
    check("and only one", said('notice charger on 57 0') == 1 and said('notice charger off 57 0') == 1, events()[-8:])
    shot('1520-before-saver')

    was = light()
    # what is put back is a percent, so it lands on the curve: not on the odd raw value the test started with
    back = curve(percent(was))
    low = curve(int(percent(was) * 70 / 100))
    supply(capacity=20)
    check("at 20% the mode goes to power saver", wait_for(lambda: mode() == 'power-saver', 12), mode())
    check("and the light to 70% of what it was", wait_for(lambda: light() == low, 8), (was, low, light()))
    check("and the leaf shows", wait_for(lambda: 'status:leaf on' in events(), 10), events()[-6:])
    shot('1521-saver')
    supply(online=True)
    check("the charger puts both back", wait_for(lambda: mode() == 'balanced' and light() == back, 12), (mode(), light(), back))
    check("and the leaf goes", wait_for(lambda: 'status:leaf off' in events(), 10), events()[-6:])

    supply(online=False)
    wait_for(lambda: light() == low, 15)
    check("unplugged below the level saves again", light() == low, (light(), low))
    press('brightnessup')
    chosen = light()
    supply(online=True); nap(5)
    check("a light changed by hand is not put back", light() == chosen, (chosen, light()))

    supply(capacity=60)
    config('[power]\\nscreen_off_after = 0\\nsuspend_after_on_battery = 0\\ndim_on_battery = 30\\n')
    was = light()
    supply(online=False)
    check("dim_on_battery takes 30% off on unplugging", wait_for(lambda: light() == curve(int(percent(was) * 70 / 100)), 12), (was, light()))
    supply(online=True)
    check("and the charger puts it back", wait_for(lambda: light() == was, 12), (was, light()))

    config('[power]\\nscreen_off_after = 0\\nsuspend_after_on_battery = 0\\nkeyboard_light_off_after = 5\\n')
    key('shift'); nap(5)
    check("the keyboard light goes out after 5 s", wait_for(lambda: kbd() == 0, 6), kbd())
    key('shift')
    check("and a key brings it back", wait_for(lambda: kbd() == 2, 3), kbd())
    config('[power]\\nscreen_off_after = 8\\nsuspend_after_on_battery = 0\\nlock_when_idle = false\\ndim_before_off = 0\\n')
    key('shift'); nap(2)
    check("at 0 it stays while the screens are on", kbd() == 2, kbd())
    check("and goes out with them", wait_for(lambda: kbd() == 0, 12), kbd())
    key('shift')
    check("and comes back with them", kbd() == 2, kbd())

    # a mode the saver left behind, as the shell starts: nothing tells it that the charger was there before
    KEPT = '~/.local/state/zohara/saver-mode'
    def left_behind(online, since):
        supply(online=online)
        sh(f"mkdir -p ~/.local/state/zohara; echo balanced > {KEPT}; touch -d '{since}' {KEPT}; powerprofilesctl set power-saver")
        session('sh /tmp/wmtest/start-zshell.sh', env=ENVS); nap(6)
        return mode()
    supply(capacity=60)
    check("left on power saver, then charged: put back as the shell starts", left_behind(True, 'now') == 'balanced', mode())
    check("and forgotten", sh(f'test -e {KEPT} && echo yes || echo no').strip() == 'no')
    check("switched off since, charged meanwhile: put back too", left_behind(False, '1 month ago') == 'balanced', mode())
    check("only the shell started again: the saver goes on", left_behind(False, 'now') == 'power-saver', mode())

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    sh(f'rm -f {CFG}; rm -rf /tmp/zt152 ~/.local/state/zohara/saver-mode; powerprofilesctl set {before_mode or "balanced"}; true')
