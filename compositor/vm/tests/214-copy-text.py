# session: start-compositor-shell.sh
# shell: compositor
# "Copy text" on the screenshot card: the words of the picture (the test windows' titles) are on the clipboard.
# The button's place was read from 214-card.png.
BUTTON = (115, 716)
events = lambda: sh('cat /tmp/wmtest/events.log').split()
def seen(word, seconds):
    for _ in range(int(seconds * 4)):
        if any(e.startswith(word) for e in events()):
            return True
        nap(0.25)
    return False
try:
    vm.move(900, 300); nap(1)
    sh(ENV + ' wl-copy --clear >/dev/null 2>&1; true')
    key('print'); seen('shot:picture', 8); nap(1); shot('214-card')
    click(*BUTTON); vm.move(900, 300)
    check("the words are read", seen('shot:text:done', 30), events()[-5:])
    words = sh(ENV + ' wl-paste -n 2>/dev/null')
    check("they are on the clipboard", 'Window' in words and ('ONE' in words or 'TWO' in words), repr(words[:300]))
    shot('214-copied')
finally:
    sh('rm -rf $HOME/Pictures/Screenshots/*')
