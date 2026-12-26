# session: start3.sh
# An account without a password on the lock screen (zohara-lock, with the system's own sign-in rules, not test 21's):
# the field says how to go on, Enter alone unlocks, and so does a click on the field. An account WITH a password is not
# let in by Enter alone, and that Enter is not counted as a wrong try. The test account's own password is put back.
# NOT TESTED: a finger (the same code as the click), a typed text on an account without a password.
import subprocess
from drive import SHOTS

running = lambda: sh('pgrep -x zohara-lock').strip()
RULES = '/etc/pam.d/zohara-lock'
wrong = lambda: sh('sudo faillock --user tester | grep -c " V$"').strip()

def differs(a, b, box):
    crop = lambda n: ['(', f'{SHOTS}/{n}.png', '-crop', box, '+repage', ')']
    r = subprocess.run(['magick', 'compare', '-metric', 'AE', *crop(a), *crop(b), 'null:'], capture_output=True, text=True)
    return float((r.stderr.split() or ['0'])[0])

def lock(name):
    key('meta_l', 'l'); nap(4); vm.move(300, 650); shot(name)

was = sh(f'sudo test -f {RULES} && echo there').strip()
sh("sudo sh -c 'umask 077; getent shadow tester | cut -d: -f2 > /root/tester.hash'")
kept = sh('sudo test -s /root/tester.hash && echo kept').strip()
try:
    check("the test account has a password, and it is kept aside", kept == 'kept', kept)
    if kept == 'kept':
        if not was:
            sh("printf 'auth include system-auth\\naccount include system-auth\\n' | sudo tee " + RULES + " >/dev/null")
        before = wrong()
        lock('1410-with')
        check("Super+L locks", running() != '', running())
        key('ret'); nap(4)
        check("Enter alone does not let an account with a password in", running() != '', running())
        check("and it is not counted as a wrong try", wrong() == before, (before, wrong()))
        sh('sudo passwd -d tester'); sh('pkill -9 -x zohara-lock'); nap(3)
        # the compositor starts the lock program again after a crash and stays locked: this one sees no password
        check("a lock program that was killed is started again, still locked", running() != '', running())
        nap(2); shot('1411-without')
        check("the field says something else for an account without a password",
              differs('1410-with', '1411-without', '340x52+470+475') > 200, differs('1410-with', '1411-without', '340x52+470+475'))
        key('ret'); nap(4)
        check("Enter alone unlocks it", running() == '', running())
        lock('1412-again'); check("it locks again", running() != '', running())
        click(640, 501); nap(4)
        check("a click on the field unlocks it", running() == '', running())
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3")
    check("no panic", errs.strip() == '', errs)
finally:
    if kept == 'kept':
        sh("sudo sh -c 'usermod -p \"$(cat /root/tester.hash)\" tester && rm /root/tester.hash'")
        check("the test account has its password again", sh('sudo passwd -S tester').split()[1:2] == ['P'], sh('sudo passwd -S tester'))
    if not was:
        sh('sudo rm -f ' + RULES)
    sh('pkill -9 -x zohara-lock; true')
