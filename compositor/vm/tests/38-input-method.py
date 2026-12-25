# session: start3.sh
# env: ZOHARA_INPUT_METHOD=python3 /tmp/wmtest/ime.py /tmp/wmtest/ime.txt /tmp/wmtest/ime.fifo
# An input method the compositor started types into a window; no other program may; nothing while locked.
# the input method writes ime.txt, not .log: the start script clears the logs and may run after it has started
lines = lambda n: sh(f'cat /tmp/wmtest/{n} 2>/dev/null').split('\n') if '.' in n else sh(f'cat /tmp/wmtest/{n}.log 2>/dev/null').split('\n')
def ime(command):
    sh(f"echo '{command}' > /tmp/wmtest/ime.fifo"); nap(1.5)
run = lambda what, log: sh(ENV + f" setsid python3 -u {what} > {log}.err 2>&1 < /dev/null &")
box = not globals().get('NO_SCREEN')   # the parts that need the VM's screen, keyboard and GTK
def green(name):
    out = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-format', '%c', 'histogram:info:'], capture_output=True, text=True).stdout
    return '#30C040' in out.upper()
sh('rm -rf /tmp/zl; mkdir -p /tmp/zl')
try:
    check("the input method is offered both protocols", wait_for(lambda: 'offered input_method=True virtual_keyboard=True text_input=True' in lines('ime.txt'), 15), lines('ime.txt'))
    run('ime.py /tmp/wmtest/other.log /tmp/wmtest/other.fifo', 'other'); nap(3)
    check("any other program is offered neither", 'offered input_method=False virtual_keyboard=False text_input=True' in lines('other'), lines('other'))
    run('typer.py /tmp/wmtest/field.log', 'field'); nap(4)
    check("a text box in use wakes the input method", 'active' in lines('ime.txt') and 'ti enter' in lines('field'), (lines('ime.txt'), lines('field')))
    ime('commit namaste')
    check("what it types arrives in the text box", 'text namaste' in lines('field'), lines('field'))
    ime('vkey 30')
    check("a key of its virtual keyboard arrives", 'key 30 1' in lines('field') and 'key 30 0' in lines('field'), lines('field'))
    if box:
        shot('380-popup'); check("its window is shown by the text box", green('380-popup'))
    run('wlock.py /tmp/wmtest/wlock.log', 'wlock'); nap(4)
    check("locked", any(l.startswith('locked') for l in lines('wlock')), lines('wlock'))
    before = len(lines('field'))
    ime('commit secret'); ime('vkey 31'); ime('grab'); ime('vkey 32')
    check("while locked it can type nothing, anywhere",
          not any('secret' in l or l.startswith(('key 31 1', 'key 32 1')) for l in lines('wlock') + lines('field')[before - 1:]), (lines('wlock'), lines('field')[-6:]))
    check("and is not told of a text box", [l for l in lines('ime.txt') if l in ('active', 'inactive')][-1] == 'inactive', lines('ime.txt'))
    if box:
        key('b'); nap(1)
        check("a real key goes to the lock, not to the keyboard it took", any(l == 'key 48 1' for l in lines('wlock')) and not any('grabbed key 48' in l for l in lines('ime.txt')), (lines('wlock'), lines('ime.txt')[-6:]))
        shot('381-locked'); check("its window is not on the lock screen", not green('381-locked'))
    sh('touch /tmp/zl/unlock'); nap(3)
    check("unlocked", 'unlocked' in lines('wlock'), lines('wlock'))
    ime('commit again')
    check("and it types again", 'text again' in lines('field'), lines('field')[-6:])
    if box:
        ime('grab'); key('b'); nap(1)
        check("holding the keyboard, it is given the keys", 'grabbed key 48 1' in lines('ime.txt'), lines('ime.txt')[-6:])
        sh("pkill -f '[t]yper.py'"); nap(1); click(392, 220); ime('commit gtk')
        check("a GTK text box takes its words too", last('two', 'text').endswith('gtk'), last('two', 'text'))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager 2>/dev/null | grep -i 'panic' | tail -3"); check("no panic", errs.strip() == '', errs)
finally:
    sh("pkill -f '[t]yper.py'; pkill -f '[w]lock.py'; pkill -f '[i]me.py /tmp/wmtest/other'")
