# session: start-compositor-shell.sh
# shell: compositor
# The sounds of a recording: what the computer plays (a 440 Hz tone) and the microphone (a pretend one that hears
# 1000 Hz), each a choice. The microphone is off unless chosen, and on it is said on the taskbar's sign; with both off
# the file has no sound track; with no microphone at all the recording goes on without it and says so.
# NOT TESTED: a real microphone and speakers, how far picture and sound are apart.
from recording import *

def tones():
    tone(440, 'tone440', 'speaker')
    tone(1000, 'tone1000', 'micsink')

def record(seconds=4, name='1900'):
    """Records the screen for a moment; returns the file."""
    before = files()
    mark = len(events())
    key('meta_l', 'alt', 'r')
    check(f"{name}: it records", recording(10), (status(), journal()))
    nap(seconds)
    shot(f'{name}-sign')
    key('meta_l', 'alt', 'r')
    wait_for(lambda: len(files()) > len(before) and recorders() == 0, 30)
    idle()
    new = [f for f in files() if f not in before]
    return (new[-1] if new else ''), mark

def heard(path):
    """(the computer's tone, the microphone's tone) in the file."""
    return loudness(path, 440), loudness(path, 1000)

LOUD, FAINT = -35, -50

try:
    clear(); settings('[recording]\ncountdown = 0\n')
    # a pretend speaker and microphone: what is played into micsink is what the microphone "hears"
    sh(BUS + 'pactl load-module module-null-sink sink_name=speaker >/dev/null; pactl load-module module-null-sink sink_name=micsink >/dev/null; '
       'pactl load-module module-remap-source source_name=vmic master=micsink.monitor >/dev/null; '
       'pactl set-default-sink speaker; pactl set-default-source vmic')
    nap(2)
    defaults = sh(BUS + 'pactl get-default-sink; pactl get-default-source').split()
    check("the pretend speaker and microphone are the usual ones", defaults == ['speaker', 'vmic'], defaults)
    colours_window('maximized')
    vm.move(1000, 200)
    tones(); nap(1)

    path, mark = record(name='1900-usual')
    a = probe(path)["audio"]
    h = heard(path)
    check("as it is set at first: the computer's sound, not the microphone", a.get("codec_name") == "aac" and h[0] > LOUD and h[1] < FAINT, (a.get("codec_name"), h))
    check("the sign does not speak of the microphone", not [e for e in said("recording:", mark) if e.endswith(" mic")], said("recording:", mark))

    settings('[recording]\ncountdown = 0\nmicrophone = true\n')
    path, mark = record(name='1901-both')
    h = heard(path)
    check("with the microphone on, both are in it", h[0] > LOUD and h[1] > LOUD, h)
    check("and the sign says the microphone is on", bool([e for e in said("recording:", mark) if e.endswith(" mic")]), said("recording:", mark))

    settings('[recording]\ncountdown = 0\nmicrophone = true\ncomputer_sound = false\n')
    path, _ = record(name='1902-mic')
    h = heard(path)
    check("the microphone alone", h[0] < FAINT and h[1] > LOUD, h)

    settings('[recording]\ncountdown = 0\ncomputer_sound = false\n')
    path, _ = record(name='1903-none')
    p = probe(path)
    check("with neither there is no sound track, and the pictures are there", p["audio"] == {} and p["frames"] > 60 and decodes(path), (p["audio"], p["frames"]))

    # the microphone goes: the usual source is then the speaker's monitor, which is no microphone
    quiet()
    sh(BUS + 'pactl unload-module module-remap-source; true'); nap(2)
    tone(440, 'tone440', 'speaker'); nap(1)
    settings('[recording]\ncountdown = 0\nmicrophone = true\n')
    path, mark = record(name='1904-no-mic')
    h = heard(path)
    a = probe(path)["audio"]
    check("with no microphone the computer's sound is still recorded, once", a.get("codec_name") == "aac" and h[0] > LOUD, (a.get("codec_name"), h))
    # asked for, it is named until the recorder has answered (better than not naming one that is on): the first moments
    # are left out, a slow machine takes a second or two to answer
    signs = [e for e in said("recording:Recording 0:", mark) if not e.startswith(("recording:Recording 0:00", "recording:Recording 0:01", "recording:Recording 0:02"))]
    check("and the sign does not claim one", signs and not [e for e in signs if e.endswith(" mic")], signs)
    check("the card says why", wait_card(mark) and any("No microphone" in e for e in said("recorded:note", mark)), said("recorded", mark))
    nap(1); shot('1904-card')
finally:
    quiet()
    sh(BUS + 'pactl unload-module module-remap-source 2>/dev/null; pactl unload-module module-null-sink 2>/dev/null; true')
    close_programs()
    settings('')
check("no panic", "panicked" not in journal(), journal())
