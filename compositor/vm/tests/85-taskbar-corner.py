# session: start-zshell.sh
# Taskbar corner: over the sound picture one wheel notch is one step of the volume (up is louder) and a middle click
# mutes it (a second one gives the sound back). With do not disturb on the moon is drawn and, after a notification, the
# count beside it; with it off the corner looks as before. The clock shows a tooltip. Only that the tooltip appears is
# checked, not its words; the Wi-Fi, VPN, airplane and battery pictures are not checked here.
# The status button stands left of the clock and its width changes with what it shows, so the sound picture is found by
# trying middle clicks from the right until the sound is muted. The VM needs a default sink (test 43 uses it too).
import os, subprocess
from drive import HERE, ENV, SHOTS, vm
RT = 'export XDG_RUNTIME_DIR=/run/user/1000; '
volume = lambda: sh(RT + 'wpctl get-volume @DEFAULT_AUDIO_SINK@ 2>/dev/null').strip()
quiet_file = '/home/tester/.local/state/zohara/do-not-disturb'
crop = lambda name, area: subprocess.run(['magick', f'{SHOTS}/{name}.png', '-crop', area, '+repage', '-depth', '8', 'rgb:-'],
                                         capture_output=True, check=True).stdout
def press(x, y, which):
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': which, 'down': True}}]}); nap(0.1)
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': which, 'down': False}}]}); nap(0.3)
def click_at(x, which):
    vm.move(x, 776); nap(0.3)
    press(x, 776, which); nap(1)
def wheel(x, which, times):
    vm.move(x, 776); nap(0.5)
    for _ in range(times):
        press(x, 776, which)
    nap(2)
def picture(name):
    # the pointer is taken away first, so no button is lit
    vm.move(600, 300); nap(3); shot(name)
# a Plasma session on another console answers for notifications: it is stopped, and ours started again to take the name
user = 'export XDG_RUNTIME_DIR=/run/user/1000; '
try:
    sh(user + 'systemctl --user stop plasma-plasmashell.service'); nap(2)
    session('sh /tmp/wmtest/start-zshell.sh')
    sh(f'rm -f {quiet_file}')
    base = open(os.path.join(HERE, 'guest', 'session.toml')).read()
    with_status = base.replace('[[bar.part]]\ntype = "clock"',
                               '[[bar.part]]\ntype = "quick-settings"\n\n[[bar.part]]\ntype = "clock"\nzones = ["Asia/Tokyo"]')
    sh('cat > /tmp/wmtest/conf/desktop.toml', with_status.encode()); nap(7)
    sh(RT + 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0; wpctl set-volume @DEFAULT_AUDIO_SINK@ 40%')
    found = None
    for x in range(1190, 1020, -6):
        click_at(x, 'middle')
        if '[MUTED]' in volume():
            # the right edge was found: the middle of the picture is a little further left
            found = x - 8
            break
    check("a middle click on the sound picture mutes", found is not None, volume())
    if found is not None:
        click_at(found, 'middle')
        check("a second middle click gives the sound back", volume() == 'Volume: 0.40', volume())
        wheel(found, 'wheel-up', 2)
        check("two notches up are two steps louder", volume() == 'Volume: 0.50', volume())
        wheel(found, 'wheel-down', 4)
        check("four notches down are four steps quieter", volume() == 'Volume: 0.30', volume())
        # left of the sound picture and a little past it: well clear of the clock and its minutes
        area = f'100x40+{found - 80}+756'
        picture('850-before')
        sh(ENV + f' mkdir -p $(dirname {quiet_file}) && touch {quiet_file}'); nap(2)
        picture('851-moon')
        check("do not disturb changes the corner", crop('850-before', area) != crop('851-moon', area), 'no moon')
        sh(ENV + ' gdbus call --session --dest org.freedesktop.Notifications --object-path /org/freedesktop/Notifications '
           '--method org.freedesktop.Notifications.Notify t 0 "" "kept" body [] {} 20000'); nap(2)
        picture('852-moon-count')
        check("a kept notification changes it again (the count)", crop('851-moon', area) != crop('852-moon-count', area), 'no count')
        sh(f'rm -f {quiet_file}'); nap(2)
        picture('853-moon-gone')
        check("without do not disturb it is as before", crop('850-before', area) == crop('853-moon-gone', area), 'moon or count stayed')
    # the pictures beside the clock stand still while its seconds pass
    strip = '90x40+1070+756'
    vm.move(600, 300); nap(2); still = []
    for n in range(4):
        shot(f'856-still-{n}'); still.append(crop(f'856-still-{n}', strip)); nap(1.1)
    check("the corner does not move with the seconds", len(set(still)) == 1, f'{len(set(still))} different pictures')
    above = '300x120+980+625'
    picture('854-no-tooltip')
    vm.move(1240, 776); nap(2.5); shot('855-clock-tooltip')
    check("the clock shows a tooltip", crop('854-no-tooltip', above) != crop('855-clock-tooltip', above), 'nothing above the clock')
finally:
    sh(user + 'systemctl --user start plasma-plasmashell.service')
    sh(f'rm -f {quiet_file}')
    sh(RT + 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0; wpctl set-volume @DEFAULT_AUDIO_SINK@ 40%')
errs = sh("grep -i -E 'panic|CRITICAL' /tmp/wmtest/shell.log"); check("no panic", errs.strip() == '', errs)
