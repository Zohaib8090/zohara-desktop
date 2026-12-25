# session: none
# Our own administrator password dialog (step 1): the shell is polkit's agent for this session. `pkexec` (started from the
# Super+R box) asks for the administrator password: the screen dims, and the dialog takes the keys. Escape refuses the
# request and the program does not run (first, so that no earlier authorisation is kept). A wrong password asks again and
# runs nothing; the made-up password of test 21 (guest/lock-test-token) runs the program as the administrator: polkit's
# PAM service is replaced by the test one for the length of the test (guest/lock-test-pam.sh), so no real password is
# used. Only polkit's helper checks a password.
# Attacks by another program of the same person while the dialog is up: an overlay surface of its own over the dialog
# (guest/bar.py launcher, violet) is not drawn and gets no keys, and a window made active again and again through the
# window list (guest/rect.py) is not told of the keyboard (no wl_keyboard.enter in its own log). Both do work once the
# dialog is gone, so the test sees that they were really tried.
# NOT TESTED here: the half second in which Allow does nothing, the lock during a request, two requests in a row, a code
# or fingerprint question from the helper, the words the dialog says (not read from a picture), a second user, the
# helper's setuid fallback, and a picture of the screen that leaves the dialog out (a compositor unit test only).
import os, subprocess
from drive import ENV, HERE, SHOTS

token = open(os.path.join(HERE, 'guest', 'lock-test-token')).read().strip()
# what the compositor and its shell print goes to the journal in the tests (there is no session.log)
journal = lambda word: sh(f"sudo journalctl -b --since @{began} --no-pager | grep -a -i -e '{word}' | tail -3; true").strip()

def bright(name):
    """The mean brightness, 0 to 255, of the screen's left part, beside the card: the dimmed screen is darker."""
    r = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-crop', '380x700+0+0', '+repage', '-format', '%[fx:mean*255]', 'info:'],
                       capture_output=True, text=True)
    return float(r.stdout or -1)

def made(path):
    """The owner of a file the administrator's program made, or '' when it is not there."""
    return sh(f'test -e {path} && stat -c %U {path} || true').strip()

def ask(command):
    """Types a command into the Super+R box and runs it; the password dialog comes up when it needs one."""
    key('meta_l', 'r'); nap(3); typ(command); key('ret'); nap(3)

enters = lambda: int(sh("grep -a -c 'wl_keyboard.*enter(' /tmp/wmtest/eve.log || true").strip() or 0)
def activate(times):
    for _ in range(times):
        sh("timeout 3 sh -c 'echo activate > /tmp/wmtest/eve.fifo'; true"); nap(0.2)
def violet(name):
    """How much of the picture has the pretend launcher's colour, in pixels."""
    r = subprocess.run(['magick', f'{SHOTS}/{name}.png', '-fuzz', '6%', '-fill', 'black', '+opaque', '#7b2dd1', '-fill', 'white',
                        '-opaque', '#7b2dd1', '-format', '%[fx:int(mean*w*h)]', 'info:'], capture_output=True, text=True)
    return int(float(r.stdout or -1))

began = '0'
try:
    sh('rm -f /tmp/wmtest/adminran /tmp/wmtest/adminnot; true')
    began = sh('date +%s').strip()
    session('sh /tmp/wmtest/start-compositor-shell.sh', shell=True); nap(4)
    sh('sudo sh /tmp/wmtest/lock-test-pam.sh on polkit-1')
    sh(ENV + ' WAYLAND_DEBUG=client setsid python3 -u win.py EVE alone > eve.log 2>&1 < /dev/null &'); nap(5)
    sh('rm -f /tmp/wmtest/eve.fifo; mkfifo /tmp/wmtest/eve.fifo')
    sh(ENV + ' setsid python3 -u rect.py EVE eve.fifo > /dev/null 2>&1 < /dev/null &'); nap(2)
    shot('1210-rest')
    check("the polkit helper's socket is there", sh('test -S /run/polkit/agent-helper.socket && echo yes; true').strip() == 'yes', '')
    check("the shell registered as polkit's agent", 'polkit: agent registered' in journal('zohara-shell: polkit'), journal('polkit'))

    ask('pkexec touch /tmp/wmtest/adminnot'); shot('1211-asked')
    check("a program that needs the password dims the screen", bright('1211-asked') < bright('1210-rest') * 0.7, (bright('1210-rest'), bright('1211-asked')))
    key('esc'); nap(2); shot('1212-escaped')
    check("Escape refuses it, and the program does not run", made('/tmp/wmtest/adminnot') == '', made('/tmp/wmtest/adminnot'))
    check("and the dim goes away with the dialog", bright('1212-escaped') > bright('1210-rest') * 0.9, (bright('1210-rest'), bright('1212-escaped')))

    ask('pkexec touch /tmp/wmtest/adminran'); shot('1213-asked-again')
    check("the dialog comes up again for a new request", bright('1213-asked-again') < bright('1210-rest') * 0.7, bright('1213-asked-again'))
    before = enters()
    sh(ENV + ' LD_PRELOAD=/usr/lib/libgtk4-layer-shell.so setsid python3 -u bar.py launcher > launcher.log 2>&1 < /dev/null &'); nap(5)
    activate(4); shot('1213-attacked')
    check("another program's overlay is not drawn over the dialog", violet('1213-attacked') == 0, violet('1213-attacked'))
    typ('not-the'); activate(2); typ('-password'); key('ret'); nap(4); shot('1214-wrong')
    check("a window made active meanwhile is not told of the keyboard", enters() == before and before > 0, (before, enters()))
    check("and neither program is typed into", ' text ' not in sh("grep -a -h '^[A-Za-z]* text' /tmp/wmtest/eve.log /tmp/wmtest/launcher.log; true"), log('launcher')[-3:])
    check("a wrong password runs nothing and keeps the dialog up", made('/tmp/wmtest/adminran') == '' and bright('1214-wrong') < bright('1210-rest') * 0.7, (made('/tmp/wmtest/adminran'), bright('1214-wrong')))
    typ(token); key('ret'); nap(5); shot('1215-right')
    check("the right password runs the program as the administrator", made('/tmp/wmtest/adminran') == 'root', made('/tmp/wmtest/adminran'))
    check("with the dialog gone the overlay is there, so it was really tried", violet('1215-right') > 1000, violet('1215-right'))
    sh("pkill -f 'bar[.]py launcher'; true"); nap(1); activate(1); nap(1)
    check("and the other window can be made active again", enters() > before, (before, enters()))
    check("and the dialog goes away", bright('1215-right') > bright('1210-rest') * 0.9, (bright('1210-rest'), bright('1215-right')))

    check("nothing panicked", journal('panicked') == '', journal('panicked'))
finally:
    sh('sudo sh /tmp/wmtest/lock-test-pam.sh off polkit-1')
    sh("rm -f /tmp/wmtest/adminran /tmp/wmtest/adminnot; pkill -f 'pkexe[c] touch'; pkill -f 'bar[.]py launcher'; pkill -f 'rect[.]py EVE'; pkill -f 'win[.]py EVE'; rm -f /tmp/wmtest/eve.fifo; true")
