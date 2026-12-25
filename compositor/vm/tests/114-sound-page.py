# session: start-zshell.sh
# env: none
# Sound page, quick settings (second round, step 1): a chevron beside the volume slider opens the page of the programs
# that play, each with its icon and name, its level and mute, and a choice of output when there is more than one; then
# the outputs and the microphones, with the ports of the one in use. A level changed by another program is followed, and a
# program that starts neither cuts a drag of a slider nor closes an open drop-down. Two null outputs are made for this test, and a
# generated tone plays into them from pw-play and paplay. Checked: both programs are listed by pactl; a program's level
# and mute reach pactl; a program that starts or stops while the page is open draws it again, with a row each; the
# output choice moves a program; a volume key's notice names the output (the shell logs `osd volume ... NAME`).
# The controls are clicked where the shell says they are (its `quick:at name=x,y,w,h` line in the event log).
# NOT TESTED: a real sound card, the ports (a null output has none: the ports are unit tests only), the microphone's
# page, and the notice's look on a real screen.
import re
from drive import HERE, ENV, vm
RT = 'export XDG_RUNTIME_DIR=/run/user/1000; '
TONE = '/tmp/wmtest/tone.wav'
TONE2 = '/tmp/wmtest/tone2.wav'
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
drawn = lambda: sum(1 for e in events() if e == 'quick:drawn')
pactl = lambda what: sh(RT + f'pactl {what}')
def places():
    lines = [e for e in events() if e.startswith('quick:at ')]
    return {n: tuple(map(int, b.split(','))) for n, b in (w.split('=') for w in lines[-1].split()[1:])} if lines else {}
def press(name, wait=3, across=0.5):
    box = places().get(name)
    if box is None:
        check(f'the control {name} is on the panel', False, sorted(places()))
        return
    x, y, w, h = box
    vm.move(x + int(w * across), y + h // 2); nap(0.4); button(True); nap(0.1); button(False); nap(wait)
rows = lambda: sum(1 for n in places() if n.startswith('qs-program-level-'))
def streams():
    return pactl('list sink-inputs')
def stream_of(name):
    # the block of one stream whose program has this name
    for block in streams().split('Sink Input #')[1:]:
        if f'application.name = "{name}"' in block:
            return block
    return ''
def level_of(name):
    # the first channel's percent on the Volume line
    found = re.search(r'Volume:.*?/\s*(\d+)%', stream_of(name))
    return int(found.group(1)) if found else None
def levels():
    return {name: level_of(name) for name in ('pw-play', 'paplay')}
def sink_of(name):
    found = re.search(r'Sink: (\d+)', stream_of(name))
    return found.group(1) if found else None
MAKE_TONE = ("import wave,struct,math\n"
             "w=wave.open('/tmp/wmtest/tone.wav','wb'); w.setnchannels(1); w.setsampwidth(2); w.setframerate(22050)\n"
             "w.writeframes(b''.join(struct.pack('<h', int(8000*math.sin(2*math.pi*440*i/22050))) for i in range(22050*120)))\n"
             "w.close()\n")
default_sink = ''
try:
    default_sink = pactl('get-default-sink').strip()
    sh(RT + 'pactl unload-module module-null-sink 2>/dev/null; '
       'pactl load-module module-null-sink sink_name=testout sink_properties=device.description=TestOutput; '
       'pactl load-module module-null-sink sink_name=testout2 sink_properties=device.description=SecondOutput; '
       'pactl set-default-sink testout; sleep 1')
    sh('cat > /tmp/wmtest/mktone.py', data=MAKE_TONE.encode())
    sh('python3 /tmp/wmtest/mktone.py')
    sh(RT + f'setsid pw-play --target=testout {TONE} > /tmp/wmtest/pw.err 2>&1 < /dev/null &')
    nap(2)
    sh(RT + f'setsid paplay --device=testout2 {TONE} > /tmp/wmtest/pa.err 2>&1 < /dev/null &')
    nap(3)
    # the sound server remembers each program's level and mute from the last run
    sh(RT + 'for i in $(pactl list short sink-inputs | cut -f1); do pactl set-sink-input-volume $i 100%; pactl set-sink-input-mute $i 0; done'); nap(1)
    check("two programs play into the two outputs", streams().count('Sink Input #') == 2, streams()[:300])

    key('meta_l', 'a'); nap(4); shot('1140-quick-main')
    check("Super+A draws the panel", 'quick:drawn' in events(), events()[-4:])
    press('qs-chevron'); shot('1141-sound-page')
    check("the chevron by the volume slider opens the sound page", rows() == 2, places())

    before = levels()
    press('qs-program-level-0', across=0.25)
    after = levels()
    dropped = [n for n in before if before[n] is not None and after[n] is not None and before[n] - after[n] > 10]
    check("a click low on the first program's slider lowers that program only", len(dropped) == 1, (before, after))
    press('qs-program-mute-0')
    check("the mute button mutes exactly one program", streams().count('Mute: yes') == 1, streams()[:400])

    # the first program's drop-down: the next output down
    was = (sink_of('pw-play'), sink_of('paplay'))
    press('qs-program-output-0', wait=2); key('down'); key('ret'); nap(4); shot('1142-moved')
    now = (sink_of('pw-play'), sink_of('paplay'))
    check("choosing another output moves one program there", sum(a != b for a, b in zip(was, now)) == 1, (was, now))

    # a level that another program changes is followed: the shell says what it set on the slider
    first = streams().split('Sink Input #')[1].split()[0]
    mark = len(events())
    sh(RT + f'pactl set-sink-input-volume {first} 31%'); nap(4)
    check("a program's level changed elsewhere moves its slider", 'quick:level 0 31' in events()[mark:], events()[mark:][-6:])

    # held still for a while and then dragged, a slider goes where the pointer goes (GTK's fine adjustment is off)
    x, y, w, h = places()['qs-program-level-0']
    vm.move(x + w // 5, y + h // 2); nap(0.4); button(True); nap(1.2)
    for step in (4, 6, 9):
        vm.move(x + w * step // 10, y + h // 2); nap(0.3)
    button(False); nap(2)
    check("a slider held still first follows the pointer all the way", (level_of('pw-play') or 0) > 80, levels())

    # a slider is held while a program starts, and moved on afterwards: the drag still holds it
    before = drawn()
    x, y, w, h = places()['qs-program-level-0']
    vm.move(x + w // 5, y + h // 2); nap(0.4); button(True); nap(0.3)
    sh(RT + f'setsid paplay --device=testout {TONE} > /tmp/wmtest/pa2.err 2>&1 < /dev/null &'); nap(5)
    check("a program that starts while the page is open gets a row", drawn() > before and rows() == 3, (before, drawn(), rows()))
    x, y, w, h = places()['qs-program-level-0']
    vm.move(x + w * 9 // 10, y + h // 2); nap(0.5); button(False); nap(3)
    check("and the drag of a slider goes on through it", (level_of('pw-play') or 0) > 60, levels())
    shot('1143-sound-page-third')

    # a drop-down is open while a program starts: it stays open, and the choice made in it counts
    sh(f'cp {TONE} {TONE2}')
    was = sink_of('pw-play')
    press('qs-program-output-0', wait=2)
    sh(RT + f'setsid paplay --device=testout2 {TONE2} > /tmp/wmtest/pa3.err 2>&1 < /dev/null &'); nap(5)
    shot('1143-drop-down-open')
    key('up'); key('ret'); nap(4)
    check("an open drop-down is not closed by a program that starts", sink_of('pw-play') != was, (was, sink_of('pw-play')))
    sh('pkill -f "[t]one2[.]wav"'); nap(4)
    sh('pkill -x pw-play'); nap(4)
    check("and one that stops loses it", rows() == 2, places())

    key('esc'); nap(2)
    sh(ENV + ' zohara-shell --media volume-up'); nap(2)
    notices = [e for e in events() if e.startswith('osd volume')]
    check("the volume notice names the output that is meant", any('TestOutput' in e for e in notices), notices[-3:])
    shot('1144-volume-notice')

    errs = sh("grep -i -E 'panic|CRITICAL' /tmp/wmtest/shell.log; sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    button(False)
    sh('pkill -x pw-play; pkill -x paplay; rm -f /tmp/wmtest/tone.wav /tmp/wmtest/tone2.wav /tmp/wmtest/mktone.py')
    sh(RT + f'pactl unload-module module-null-sink 2>/dev/null; pactl set-default-sink {default_sink or "@DEFAULT_AUDIO_SINK@"}')
