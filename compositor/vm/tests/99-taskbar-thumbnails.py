# session: start-compositor-shell.sh
# shell: compositor
# Taskbar thumbnails (the shell is the compositor's own, `--shell`, see shell_proc.rs): resting the pointer on ONE's taskbar button opens a card with a picture of its window (the shell logs
# `thumbs:opened` and then `thumbs:picture <id>` once the compositor has sent the picture). A click on the picture shows
# that window (`state('one')` is in use). Resting on the picture peeks at the window (`thumbs:peek`, and the others are seen
# through: the screenshot is kept), and leaving lets go (`thumbs:unpeek`). Moving the pointer away closes the card
# (`thumbs:closed`), and after that no more pictures are logged. A minimised or other-desktop window is not tested here.
# The test cannot read the picture's content: look at 990-card.png, it must show ONE alone, with nothing of TWO in it.
# The places were read from 990-card.png: ONE left of TWO, both of the same program. A window that a rule keeps out of
# captures must have no picture in the card.
# ONE's button is where tests 29, 53 and 78 click it; TWO is in use when the test starts.
BUTTON = (132, 776)
CARD_PICTURE = (156, 660)
PICTURE_ONE = (156, 660)
events = lambda: sh('cat /tmp/wmtest/events.log').split()
in_use = lambda n: state(n).get('active') is True
def hover(x, y):
    vm.move(x, y); nap(0.5)
def wait_for(word, mark, seconds):
    for _ in range(int(seconds * 4)):
        if any(w.startswith(word) for w in events()[mark:]):
            return True
        nap(0.25)
    return False
try:
    check("TWO is in use at the start", in_use('two') and not in_use('one'), (state('one'), state('two')))
    # an earlier test may have left the pointer on the button, and the guest drops a position it already has
    vm.move(400, 300); nap(0.5)
    mark = len(events())
    hover(*BUTTON)
    check("resting on the button opens the card", wait_for('thumbs:opened', mark, 3), events()[mark:][-5:])
    check("and a picture of ONE's window arrives", wait_for('thumbs:picture', mark, 6), events()[mark:][-5:])
    shot('990-card')
    hover(*CARD_PICTURE)
    check("resting on the picture peeks at the window", wait_for('thumbs:peek', mark, 3), events()[mark:][-5:])
    shot('991-peek')
    vm.move(400, 300); nap(1)
    check("leaving the picture lets the peek go", 'thumbs:unpeek' in events()[mark:], events()[mark:][-5:])
    # the card closed with the pointer gone: open it again. The upper picture is ONE's
    hover(*BUTTON); nap(1.5)
    hover(*PICTURE_ONE); nap(1)
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': 'left', 'down': True}}]}); nap(0.2)
    vm.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'button': 'left', 'down': False}}]}); nap(1.5)
    check("a click on the picture shows ONE", in_use('one'), (state('one'), state('two')))
    mark = len(events())
    hover(*BUTTON); nap(1.5)
    vm.move(400, 300)
    check("moving away closes the card", wait_for('thumbs:closed', mark, 3), events()[mark:][-5:])
    count = len([w for w in events() if w.startswith('thumbs:picture')])
    nap(3)
    check("no pictures are made while the card is closed", len([w for w in events() if w.startswith('thumbs:picture')]) == count, events()[-5:])
    # a window kept out of captures has no picture here
    sh("mkdir -p ~/.config/zohara; printf '[window_rules]\n\"*\" = { title = \"ONE\", hide_from_capture = true }\n' > ~/.config/zohara/compositor.toml"); nap(3)
    sh(': > /tmp/wmtest/events.log')
    hover(*BUTTON); nap(4); shot('992-hidden')
    ids = set(l for l in sh("grep -a 'thumbs:picture' /tmp/wmtest/events.log").splitlines())
    check("a window kept out of captures has no picture in the card, the other has", len(ids) == 1, ids)
finally:
    vm.move(400, 300)
    sh('rm -f ~/.config/zohara/compositor.toml')
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3")
check("no panic", errs.strip() == '', errs)
