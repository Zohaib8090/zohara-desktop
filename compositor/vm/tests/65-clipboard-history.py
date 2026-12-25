# session: start-zshell.sh
# Super+V: the clipboard history. Copies are kept newest first; Enter puts the chosen one back on the clipboard and
# closes the card; Delete removes a row; Escape closes. A copy that a password manager marks as secret is never kept,
# and no copy is written to the journal or to the shell's log. What the card looks like is only seen on a real screen:
# here the shell's event log, the clipboard itself (wl-paste) and the journal are read.
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
since = lambda mark: events()[mark:]
clip = lambda: sh(ENV + " wl-paste -n 2>/dev/null").strip()
def copy(text):
    sh(ENV + f" timeout 6 wl-copy '{text}' >/dev/null 2>&1 &"); nap(1.5)
# the clipboard is emptied before a choice, so that what is there afterwards can only have come from the card
empty = lambda: (sh(ENV + " wl-copy --clear >/dev/null 2>&1"), nap(1))
# a program that offers a text, with a password manager's mark or without, and notes what it is asked for
offer = lambda name, text, *marks: (sh(ENV + f" python3 -u clipsrc.py {name}.log {text} {' '.join(marks)} >/dev/null 2>&1 &"), nap(2))
asked = lambda name: sh(f'grep -c "^asked " /tmp/wmtest/{name}.log').strip()
# a 1 by 1 red PNG, written in the VM
PNG = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg=="

try:
    nap(5)
    copy('alpha copy'); copy('beta copy')

    # the card opens with Super+V and shows the newest copy first: Enter puts beta back
    mark = len(events())
    empty()
    key('meta_l', 'v'); nap(2)
    new = since(mark)
    check("Super+V opens the clipboard history", 'clipboard:opened' in new, new[-6:])
    key('ret'); nap(2)
    new = since(mark)
    check("Enter puts the newest copy back on the clipboard", clip() == 'beta copy', clip())
    check("and closes the card", 'clipboard:closed' in new, new[-6:])

    # the list is now beta, alpha: Down moves to alpha and Enter chooses it
    empty()
    key('meta_l', 'v'); nap(2)
    key('down'); key('ret'); nap(2)
    check("Down then Enter puts the older copy back", clip() == 'alpha copy', clip())

    # the offer without a mark is read by the history at once: this shows the next check can fail
    offer('plain', 'plain-copy')
    check("an offer of text is read by the history", asked('plain') not in ('', '0'), asked('plain'))
    key('meta_l', 'v'); nap(2)
    key('delete'); nap(1)
    key('esc'); nap(1)

    # the same offer with a password manager's mark beside the text is never asked for, so never read or kept
    offer('secret', 'gamma-secret-91', 'x-kde-passwordManagerHint')
    check("a secret copy is never read", asked('secret') == '0', asked('secret'))
    empty()
    key('meta_l', 'v'); nap(2)
    key('ret'); nap(2)
    check("and is not kept: the newest kept copy is still the one chosen", clip() == 'alpha copy', clip())

    # the list is alpha, beta: Delete removes alpha, so Enter takes beta
    empty()
    key('meta_l', 'v'); nap(2)
    key('delete'); nap(1)
    key('ret'); nap(2)
    check("Delete removes the chosen row from the history", clip() == 'beta copy', clip())

    # Escape closes the card and leaves the clipboard as it was
    copy('delta copy')
    mark = len(events())
    key('meta_l', 'v'); nap(2)
    key('esc'); nap(2)
    new = since(mark)
    check("Escape closes the card", 'clipboard:closed' in new, new[-6:])
    check("and leaves the clipboard as it was", clip() == 'delta copy', clip())

    # a picture is kept too: a small PNG offered as image/png, and put back as one
    sh(f"echo '{PNG}' | base64 -d > /tmp/wmtest/clip-red.png")
    sh(ENV + " timeout 6 sh -c 'wl-copy --type image/png < /tmp/wmtest/clip-red.png' >/dev/null 2>&1 &"); nap(1.5)
    empty()
    key('meta_l', 'v'); nap(2); shot('650-clipboard')
    key('ret'); nap(2)
    types = sh(ENV + " wl-paste -l 2>/dev/null")
    check("a picture is put back as image/png", 'image/png' in types, types)
    same = sh(ENV + " wl-paste -t image/png 2>/dev/null | cmp - clip-red.png && echo same").strip()
    check("with the very bytes that were copied", same == 'same', same)

    # the secret text is in no log: not in the shell's events, not in the journal
    check("the secret copy is in no log", sh("sudo journalctl -b --no-pager | grep -c 'gamma-secret-91'").strip() == '0')
    check("and not in the shell's events", not any('gamma-secret' in e for e in events()))

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
    check("no panic", errs.strip() == '', errs)

    # last, as it leaves the screen locked: the lock closes an open card, and Super+V does nothing on the lock screen
    key('meta_l', 'v'); nap(2)
    mark = len(events())
    key('meta_l', 'l'); nap(4)
    shot('651-locked')
    dark = [int(pixel('651-locked', 3, 3)[i:i + 2], 16) for i in (0, 2, 4)]
    check("the screen is locked", all(abs(a - b) <= 3 for a, b in zip(dark, (26, 34, 58))), dark)
    check("locking closes the clipboard history", 'clipboard:closed' in since(mark), since(mark)[-6:])
    mark = len(events())
    key('meta_l', 'v'); nap(2)
    check("Super+V opens nothing on the lock screen", 'clipboard:opened' not in since(mark), since(mark)[-6:])
finally:
    key('esc'); sh(ENV + " wl-copy --clear >/dev/null 2>&1"); sh("rm -f /tmp/wmtest/clip-red.png")
