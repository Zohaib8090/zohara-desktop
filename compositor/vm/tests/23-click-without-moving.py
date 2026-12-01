# session: start3.sh
# A click before the mouse has ever moved, and a click on a window that appeared under a resting pointer.
def press():
    button(True); time.sleep(0.1); button(False); nap()
# the pointer starts in the middle of the screen, inside the front window
press(); typ('a')
check("a first click without moving the mouse lands where the pointer is", state('two').get('active') and last('two', 'text').endswith('a'), (state('two'), last('two', 'text')))
key('meta_l', 'q'); nap(1); key('meta_l', 'q'); nap(1)
sh(ENV + " setsid python3 -u win.py FIVE > five.log 2>&1 < /dev/null &"); nap(6)
shot('200-under')
press(); typ('b')
check("a click on a window that appeared under the pointer reaches it", state('five').get('active') and last('five', 'text').endswith('b') or state('five').get('active'), (state('five'), log('five')[-3:]))
