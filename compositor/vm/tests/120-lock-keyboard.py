# session: start3.sh
# The lock screen's own parts (zohara-lock, with the test-only password service of test 21): a finger on the password
# field brings the on-screen keyboard, the corner keyboard button shows and hides it, a finger types letters into the
# field (dots only: what is typed is never shown), Shift is for one key, Backspace removes one, Hide takes it away, Enter
# sends what is typed (a wrong one keeps the screen locked), the power button opens Sleep, Restart and Shut down, and
# Restart asks again and Cancel leaves the lock on. A notes file of the shell (`count`) shows its line on the lock
# screen. Positions are for a 1280x800 screen at scale 1 (look at 1200-*.png if a check misses). A miss fails a check.
# Also: the password of test 21 unlocks by the real keyboard after all of this, and no panic.
# NOT TESTED: Sleep, Restart and Shut down themselves (they would suspend or reboot the test machine), the Confirm
# button, letters beyond the dots (which keys type which letter is not read back), the second page, `[lock] power =
# false`, `programs` notes, a lock with a shell running its own notifications, sticky keys and the magnifier on the lock
# screen (checked by reading the code only: SESSION.md says they work there), and the shapes of the keyboard.
import os, re, subprocess
from drive import HERE, ENV, SHOTS

token = open(os.path.join(HERE, 'guest', 'lock-test-token')).read().strip()
near = lambda n, x, y, rgb, slack=5: (lambda p: len(p) == 6 and all(abs(int(p[i:i + 2], 16) - c) <= slack for i, c in zip((0, 2, 4), rgb)))(pixel(n, x, y))
locked = lambda n: near(n, 3, 3, (26, 34, 58)) and near(n, 3, 796, (8, 10, 16)) and near(n, 1276, 3, (26, 34, 58))
running = lambda: sh('pgrep -x zohara-lock').strip()

def colour_count(name, hexes, box):
    out = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-crop', box, '+repage', '-fill', 'black', '+opaque', hexes, '-fill', 'white', '-opaque', hexes, '-format', '%[fx:int(mean*w*h)]', 'info:'], capture_output=True, text=True).stdout
    return int(out or 0)

def bright(name, box):
    """Pixels of a box that are light (text and dots), by a threshold on the grey picture."""
    out = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-crop', box, '+repage', '-colorspace', 'Gray', '-threshold', '50%', '-format', '%[fx:int(mean*w*h)]', 'info:'], capture_output=True, text=True).stdout
    return int(out or 0)

# the keys and places of the lock screen with the keyboard open (1280x800): the field, the Shift and Backspace keys, Q, W,
# Enter, Hide, and the corner buttons (the keyboard button and the power button, closed or open alike)
FIELD_OPEN, FIELD_CLOSED = (640, 344), (640, 501)
DOTS_OPEN, DOTS_CLOSED = '340x52+470+318', '340x52+470+475'
Q, W, SHIFT, BACK, ENTER, HIDE = (64, 519), (169, 519), (90, 631), (1187, 631), (941, 687), (1165, 687)
KEYBOARD_BUTTON, POWER_BUTTON = (91, 760), (1204, 760)
# the corner buttons and the menu's buttons share one colour (#2C3654); the keys of the band are #222A42
BAND_BOX = '1280x300+0+480'
KEY_FILL = '#222A42'
SHIFT_BOX = '150x50+15+606'
MENU_BOX = '200x176+1064+552'
ASK_BOX = '400x132+864+596'
# only the question's confirming button reaches here: the open menu's own buttons are further right
CONFIRM_BOX = '140x56+875+660'
# the line that says why a password was refused, under the field while the keyboard is open
REFUSED_BOX = '800x60+240+385'
RESTART, CANCEL = (1164, 640), (1183, 688)
NOTES_BOX = '600x44+340+618'

def tap(at):
    finger(f'tap {at[0]} {at[1]}')

def dots(name, box):
    # the dots are pure white; the grey "Password" of an empty field is not counted
    return colour_count(name, '#FFFFFF', box)

try:
    sh('sudo sh /tmp/wmtest/lock-test-pam.sh on')
    key('meta_l', 'l'); nap(2); shot('1200-locked')
    check("Super+L shows our lock screen", locked('1200-locked') and running() != '', pixel('1200-locked', 3, 3))

    sh(ENV + ' printf "count\\n3\\n" > $XDG_RUNTIME_DIR/zohara-lock-notes-$WAYLAND_DISPLAY'); nap(2.5); shot('1201-notes')
    check("the notes file's count shows its line on the lock screen", bright('1201-notes', NOTES_BOX) > 40, bright('1201-notes', NOTES_BOX))
    sh(ENV + ' rm -f $XDG_RUNTIME_DIR/zohara-lock-notes-$WAYLAND_DISPLAY'); nap(2); shot('1201b-gone')
    check("and the line goes when the file does", bright('1201b-gone', NOTES_BOX) < bright('1201-notes', NOTES_BOX) - 30, (bright('1201-notes', NOTES_BOX), bright('1201b-gone', NOTES_BOX)))

    tap(FIELD_CLOSED); nap(1); shot('1202-finger')
    check("a finger on the password field brings the on-screen keyboard", colour_count('1202-finger', KEY_FILL, BAND_BOX) > 20000, colour_count('1202-finger', KEY_FILL, BAND_BOX))

    empty = dots('1202-finger', DOTS_OPEN)
    tap(Q); tap(W); shot('1203-two')
    check("two letters from the keys make two dots", empty < 10 and dots('1203-two', DOTS_OPEN) > 60, (empty, dots('1203-two', DOTS_OPEN)))
    tap(SHIFT); shot('1204-shift')
    check("Shift shows that it is held", colour_count('1204-shift', '#5AD6D6', SHIFT_BOX) > 5000, colour_count('1204-shift', '#5AD6D6', SHIFT_BOX))
    tap(Q); shot('1205-three')
    check("a shifted letter is a third dot, and Shift is let go after it", dots('1205-three', DOTS_OPEN) > dots('1203-two', DOTS_OPEN) and colour_count('1205-three', '#5AD6D6', SHIFT_BOX) < 500, (dots('1203-two', DOTS_OPEN), dots('1205-three', DOTS_OPEN)))
    tap(BACK); shot('1206-back')
    check("Backspace removes one dot", dots('1206-back', DOTS_OPEN) < dots('1205-three', DOTS_OPEN), (dots('1205-three', DOTS_OPEN), dots('1206-back', DOTS_OPEN)))

    tap(HIDE); nap(0.5); shot('1207-hidden')
    check("Hide takes the keyboard away", colour_count('1207-hidden', KEY_FILL, BAND_BOX) < 1000, colour_count('1207-hidden', KEY_FILL, BAND_BOX))
    tap(KEYBOARD_BUTTON); nap(1); shot('1208-button')
    check("the corner keyboard button brings it back", colour_count('1208-button', KEY_FILL, BAND_BOX) > 20000, colour_count('1208-button', KEY_FILL, BAND_BOX))

    tap(ENTER); nap(4); shot('1209-wrong')
    said = colour_count('1209-wrong', '#FF968C', REFUSED_BOX)
    check("Enter sends what was typed: a wrong one keeps the screen locked and says so", locked('1209-wrong') and running() != '' and said > 30 and dots('1209-wrong', DOTS_OPEN) < 10, (running(), said, dots('1209-wrong', DOTS_OPEN)))

    tap(POWER_BUTTON); nap(1); shot('1210-menu')
    check("the power button opens Sleep, Restart and Shut down", colour_count('1210-menu', '#2C3654', MENU_BOX) > 15000, colour_count('1210-menu', '#2C3654', MENU_BOX))
    tap(RESTART); nap(1); shot('1211-asks')
    check("Restart asks again", colour_count('1210-menu', '#2C3654', CONFIRM_BOX) < 500 and colour_count('1211-asks', '#2C3654', CONFIRM_BOX) > 3500, (colour_count('1210-menu', '#2C3654', CONFIRM_BOX), colour_count('1211-asks', '#2C3654', CONFIRM_BOX)))
    tap(CANCEL); nap(1); shot('1212-cancelled')
    check("Cancel closes the question and the lock stays on", colour_count('1212-cancelled', '#2C3654', ASK_BOX) < 500 and locked('1212-cancelled') and running() != '', (running(), colour_count('1212-cancelled', '#2C3654', ASK_BOX)))

    typ(token); key('ret'); nap(3); shot('1213-open')
    check("the password typed by hand still unlocks", not locked('1213-open') and running() == '', (running(), pixel('1213-open', 392, 400)))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3"); check("no panic", errs.strip() == '', errs)
finally:
    sh('sudo sh /tmp/wmtest/lock-test-pam.sh off; pkill -9 -x zohara-lock')
    sh(ENV + ' rm -f $XDG_RUNTIME_DIR/zohara-lock-notes-$WAYLAND_DISPLAY')
    nap(0.3)
