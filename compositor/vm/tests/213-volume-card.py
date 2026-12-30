# session: start-compositor-shell.sh
# shell: compositor
# The volume card keeps one width at 40, at 100 and above 100 percent (louder allowed), and says no warning. Look at
# 213*.png: the number is red above 100.
RT = 'export XDG_RUNTIME_DIR=/run/user/1000; '
BOOST = '$HOME/.local/state/zohara/volume-boost'
had = sh(f'test -e {BOOST} && echo yes || true').strip() == 'yes'
level = lambda: sh(RT + 'wpctl get-volume @DEFAULT_AUDIO_SINK@').strip()
def edges(name):
    # the card's ends on the row through its middle: the points that differ from the desktop behind
    back = pixel(name, 20, 648)
    found = [x for x in range(380, 900, 4) if pixel(name, x, 648) != back]
    return (found[0], found[-1]) if found else (0, 0)
def press(name):
    vm.press('volumeup'); nap(0.6); shot(name)
try:
    vm.move(400, 300); nap(1)
    sh(f'mkdir -p $HOME/.local/state/zohara; touch {BOOST}')
    sh(RT + 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0; wpctl set-volume @DEFAULT_AUDIO_SINK@ 35%'); press('213-low')
    sh(RT + 'wpctl set-volume @DEFAULT_AUDIO_SINK@ 115%'); press('213-loud')
    check("the volume went above 100", level() >= 'Volume: 1.1', level())
    sh(RT + 'wpctl set-volume @DEFAULT_AUDIO_SINK@ 35%'); press('213-low-again')
    widths = [edges(n) for n in ('213-low', '213-loud', '213-low-again')]
    check("the card is there and keeps its size", widths[0][1] > widths[0][0] and widths[0] == widths[1] == widths[2], repr(widths))
    errs = sh("grep -i -E 'panic|CRITICAL' /tmp/wmtest/shell.log")
    check("no panic or error in the shell", errs.strip() == '', errs)
finally:
    sh(RT + 'wpctl set-volume @DEFAULT_AUDIO_SINK@ 40%')
    if not had:
        sh(f'rm -f {BOOST}')
