# session: start3.sh
# env: ZOHARA_BACKLIGHT_DIR=/tmp/fakebl
# D123: Shift with a volume or brightness key steps by 1%, a media key with every player paused is for the one the last
# key controlled, shortcuts that act when let go or held, and a keyboard layout per window.
# NOT TESTED: real Fn and headset keys, a real backlight's 1% step, players paused by a click inside them (they are not
# remembered), a hold while a panel is open (unit tests and code only).
import time
SETTINGS = '~/.config/zohara/compositor.toml'
RT = 'export XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; '
volume = lambda: sh(RT + 'wpctl get-volume @DEFAULT_AUDIO_SINK@ 2>/dev/null').strip()
light = lambda: sh('cat /tmp/fakebl/panel/brightness').strip()
told = lambda who: sh(f'cat /tmp/wmtest/{who}.log 2>/dev/null').split()
marks = lambda: len(sh('cat /tmp/wmtest/marks 2>/dev/null').split())
layout = lambda: sh(ENV + ' cat $XDG_RUNTIME_DIR/zohara-layout-$WAYLAND_DISPLAY').strip()

def press(*names):
    sh('sudo python3 /tmp/wmtest/hotkey.py ' + ' '.join(names)); nap(1.5)

def conf(text):
    sh('mkdir -p ~/.config/zohara && cat > ' + SETTINGS, text.encode()); nap(3)

def hold(code, down, wait=0.2):
    vm.qmp('input-send-event', {'events': [{'type': 'key', 'data': {'down': down, 'key': {'type': 'qcode', 'data': code}}}]})
    time.sleep(wait)

try:
    sh(f'rm -f {SETTINGS} /tmp/wmtest/marks; mkdir -p /tmp/fakebl/panel && echo 1000 > /tmp/fakebl/panel/max_brightness && echo 500 > /tmp/fakebl/panel/brightness')
    nap(1.5)

    sh(RT + 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0; wpctl set-volume @DEFAULT_AUDIO_SINK@ 50%')
    press('shift+volumeup')
    check("Shift and volume up is one percent", volume() == 'Volume: 0.51', volume())
    press('volumeup')
    check("without Shift it is five", volume() == 'Volume: 0.56', volume())
    press('shift+volumedown')
    check("and down one", volume() == 'Volume: 0.55', volume())
    press('shift+brightnessup')
    # the percent is on a curve, raw = 10 + 990 * p^2: 500 reads as 70%, and 71% is raw 509
    check("Shift and brightness up is one percent", light() == '509', light())

    # two players; the first in the bus's order is paused by hand, so the key is for the second
    for who, name in (('mp1', 'zoharaa'), ('mp2', 'zoharab')):
        sh(RT + f'cd /tmp/wmtest; rm -f {who}.log; setsid python3 mpris.py {who}.log name={name} >/dev/null 2>&1 </dev/null &')
    nap(2)
    sh(RT + 'busctl --user call org.mpris.MediaPlayer2.zoharaa /org/mpris/MediaPlayer2 org.mpris.MediaPlayer2.Player PlayPause')
    sh('rm -f /tmp/wmtest/mp1.log')
    press('playpause')
    check("the key pauses the one that plays", told('mp2') == ['PlayPause'] and told('mp1') == [], (told('mp1'), told('mp2')))
    press('playpause')
    check("with both paused it is for the one last controlled", told('mp2') == ['PlayPause'] * 2 and told('mp1') == [], (told('mp1'), told('mp2')))

    sh('cat > /tmp/wmtest/mark.sh', b'echo x >> /tmp/wmtest/marks\n')
    conf('[programs]\nterminal = "sh /tmp/wmtest/mark.sh"\n[shortcuts]\nterminal = ["Release:Super+F9", "Hold:Super+F10"]\n')
    hold('meta_l', True); hold('f9', True, 1.2)
    check("a release shortcut waits for the key to be let go", marks() == 0, marks())
    hold('f9', False, 1.5)
    check("and acts then", marks() == 1, marks())
    hold('f9', True); hold('a', True); hold('a', False); hold('f9', False, 1.5)
    check("another key in between cancels it", marks() == 1, marks())
    hold('f10', True, 0.1); hold('f10', False, 1.5)
    check("a hold shortcut let go early does nothing", marks() == 1, marks())
    hold('f10', True, 1.5)
    check("held, it acts while the key is down", marks() == 2, marks())
    hold('f10', False, 1.5)
    check("and not again when let go", marks() == 2, marks())
    hold('meta_l', False)

    conf('[keyboard]\nlayout = "us,de"\nper_window = true\n')
    first = layout()
    key('meta_l', 'spc'); nap(1)
    second = layout()
    check("the layout is switched in the front window", first and second and first != second, (first, second))
    key('alt', 'tab'); nap(1.5)
    check("the other window has the first layout", layout() == first, (layout(), first))
    key('alt', 'tab'); nap(1.5)
    check("and the first window has its own again", layout() == second, (layout(), second))
    conf('[keyboard]\nlayout = "us,de"\n')
    key('meta_l', 'spc'); nap(1)
    kept = layout()
    key('alt', 'tab'); nap(1.5)
    check("without per_window the layout stays", layout() == kept, (layout(), kept))

    check("no panic", sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3").strip() == '')

    # no backlight: the software light goes by one
    conf('[power]\nscreen_off_after = 0\nlock_when_idle = false\n')
    session('sh /tmp/wmtest/start3.sh', env=['ZOHARA_BACKLIGHT_DIR=/tmp/wmtest/nolight'])
    nap(2)
    press('shift+brightnessdown')
    dimmed = sh(ENV + ' cat $XDG_RUNTIME_DIR/zohara-screen-dim-$WAYLAND_DISPLAY').strip()
    check("the software light is lowered by one", dimmed == '99', dimmed)
finally:
    sh(f'rm -f {SETTINGS}; pkill -f "[m]pris.py mp"')
