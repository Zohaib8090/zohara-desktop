# session: start-zshell.sh
# A volume key that stays down goes on stepping; a tap is one step.
from drive import vm
RT = 'export XDG_RUNTIME_DIR=/run/user/1000; '
level = lambda: round(float(sh(RT + 'wpctl get-volume @DEFAULT_AUDIO_SINK@').split()[1]) * 100)
def volume_key(down):
    vm.qmp('input-send-event', {'events': [{'type': 'key', 'data': {'down': down, 'key': {'type': 'qcode', 'data': 'volumeup'}}}]})
sh(RT + 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0; wpctl set-volume @DEFAULT_AUDIO_SINK@ 20%'); nap(1)
volume_key(True); nap(0.1); volume_key(False); nap(2)
tap = level()
check("a tap is one step", tap == 25, tap)
volume_key(True); nap(1.5); volume_key(False); nap(3)
held = level()
check("a held key goes on stepping", held >= 55, held)
nap(2)
check("and stops when it is let go", level() == held, (held, level()))
sh(RT + 'wpctl set-volume @DEFAULT_AUDIO_SINK@ 40%')
