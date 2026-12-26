# session: start-zshell.sh
# Keys and flyouts (D118): Super+T puts the keyboard on the taskbar (Enter and the arrows change window, Shift+F10 opens
# a button's menu, Esc leaves), Super+B on the status end; a click elsewhere gives the keyboard back; a full-screen
# window keeps it. Super+S opens the start menu. Every panel closes with Esc and with a click elsewhere, the Run box and
# the notification list too.
# TWO is in use at the start. CLOCK is where the clock stands at the bar's right end: check it in shot 1440 if the clock
# card checks fail. A panel's "elsewhere" is (600, 300), over a window.
# NOT RUN yet (written while the test VMs were busy).
# NOT TESTED: a keyboard's own Menu key, two screens, an auto-hidden bar, the lock while the bar has the keys, a screen
# reader, Esc on the tray's and the drives' menus.
CLOCK = (1225, 776)
ELSEWHERE = (600, 300)
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
since = lambda mark: events()[mark:]
has = lambda mark, word: any(e.startswith(word) for e in since(mark))
in_use = lambda n: state(n).get('active') is True
def press(*codes, wait=2):
    key(*codes); nap(wait)
def elsewhere():
    # the guest drops a position it already has
    vm.move(400, 500); nap(0.3); click(*ELSEWHERE); nap(2)

nap(4)
shot('1440-start')
check("TWO is in use at the start", in_use('two') and not in_use('one'), (state('one'), state('two')))

mark = len(events())
press('meta_l', 't'); shot('1441-taskbar-keys')
check("Super+T puts the keyboard on the programs", has(mark, 'bar-keys:on:tasks'), since(mark)[-5:])
check("on the first window's button", has(mark, 'bar-keys:focus:tasks:'), since(mark)[-5:])
press('ret')
check("Enter shows that window", in_use('one'), (state('one'), state('two')))
check("and the keyboard is given back", has(mark, 'bar-keys:off'), since(mark)[-5:])
typ('a'); nap(1)
check("typing goes to the window again", last('one', 'text').endswith('a'), last('one', 'text'))

press('meta_l', 't'); press('right', wait=0.5); press('ret')
check("an arrow moves to the next button", in_use('two'), (state('one'), state('two')))

mark = len(events())
press('meta_l', 't'); press('shift', 'f10'); shot('1442-menu')
check("Shift+F10 opens the button's menu", has(mark, 'taskmenu:opened'), since(mark)[-5:])
press('esc')
check("Esc closes the menu first", has(mark, 'taskmenu:closed') and not has(mark, 'bar-keys:off'), since(mark)[-5:])
press('esc')
check("and Esc again leaves the bar", has(mark, 'bar-keys:off'), since(mark)[-5:])
typ('b'); nap(1)
check("typing reaches the window", last('two', 'text').endswith('b'), last('two', 'text'))

mark = len(events())
press('meta_l', 't'); elsewhere()
check("a click elsewhere gives the keyboard back", has(mark, 'bar-keys:off'), since(mark)[-5:])

mark = len(events())
press('meta_l', 'b'); shot('1443-tray-keys')
check("Super+B puts the keyboard on the status end", has(mark, 'bar-keys:on:status'), since(mark)[-5:])
press('end', wait=0.5); press('home', wait=0.5); press('esc')
check("and Esc leaves it", has(mark, 'bar-keys:off'), since(mark)[-5:])

# a full-screen window hides the bar: the request is given up, and typing is not lost
press('meta_l', 'f', wait=3)
mark = len(events())
press('meta_l', 't', wait=3)
typ('c'); nap(1)
check("with a full-screen window typing still works after Super+T", last('two', 'text').endswith('c'), last('two', 'text'))
check("and the bar never had the keys", not has(mark, 'bar-keys:on'), since(mark)[-5:])
press('meta_l', 'f', wait=3)
# a request left standing would take the keyboard now that the bar shows again
typ('d'); nap(1)
check("nor does it take them once the full screen ends", last('two', 'text').endswith('cd') and not has(mark, 'bar-keys:on'),
      (last('two', 'text'), since(mark)[-5:]))

mark = len(events())
press('meta_l', 's')
check("Super+S opens the start menu", has(mark, 'menu:opened'), since(mark)[-5:])
press('esc')

# every panel: open, Esc, closed; open, a click elsewhere, closed
FLYOUTS = [
    ('the start menu', ('meta_l',), 'menu:'),
    ('quick settings', ('meta_l', 'a'), 'quick:'),
    ('the power menu', ('meta_l', 'x'), 'power-menu:'),
    ('the clipboard', ('meta_l', 'v'), 'clipboard:'),
    ('the emoji picker', ('meta_l', 'dot'), 'emoji:'),
    ('the notification list', ('meta_l', 'shift', 'n'), 'notifications:'),
]
for name, keys, word in FLYOUTS:
    for how in ('Esc', 'a click elsewhere'):
        mark = len(events())
        press(*keys)
        opened = has(mark, word + 'open')
        press('esc') if how == 'Esc' else elsewhere()
        check(f"{name} closes with {how}", opened and has(mark, word + 'close'), since(mark)[-6:])

for how in ('Esc', 'a click elsewhere'):
    mark = len(events())
    click(*CLOCK); nap(2)
    opened = has(mark, 'clock:open')
    press('esc') if how == 'Esc' else elsewhere()
    check(f"the clock card closes with {how}", opened and has(mark, 'clock:close'), since(mark)[-6:])

running = lambda: sh("pgrep -fc '[z]ohara-shell --run' || true").strip()
for how in ('Esc', 'a click elsewhere'):
    press('meta_l', 'r', wait=3)
    up = running() == '1'
    press('esc') if how == 'Esc' else elsewhere()
    check(f"the Run box closes with {how}", up and running() == '0', (up, running()))

errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("no panic", errs.strip() == '', errs)
