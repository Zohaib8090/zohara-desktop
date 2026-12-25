# session: start3.sh
# Super+D shows the desktop and brings the windows back; Super+drag moves and resizes a window from anywhere on it.
ground = lambda n, x, y: pixel(n, x, y) == '1A1C24'
size = lambda: (state('two').get('w'), state('two').get('h'))
send = lambda *e: (vm.qmp('input-send-event', {'events': list(e)}), nap(0.2))
logo = lambda down: send({'type': 'key', 'data': {'down': down, 'key': {'type': 'qcode', 'data': 'meta_l'}}})
press = lambda b, down: send({'type': 'btn', 'data': {'button': b, 'down': down}})
def hold_drag(b, a, z):
    vm.move(*a); nap(0.2); logo(True); press(b, True)
    for i in range(1, 9):
        vm.move(a[0] + (z[0] - a[0]) * i // 8, a[1] + (z[1] - a[1]) * i // 8); time.sleep(0.04)
    nap(0.2); press(b, False); logo(False); nap(0.6)
click(392, 300); first = size()
key('meta_l', 'd'); shot('480-shown'); check("Super+D shows the empty desktop", ground('480-shown', 300, 300) and ground('480-shown', 90, 300), (pixel('480-shown', 300, 300), pixel('480-shown', 90, 300)))
key('meta_l', 'd'); shot('481-back'); check("and again brings both windows back", not ground('481-back', 392, 300) and not ground('481-back', 90, 300), (pixel('481-back', 392, 300), pixel('481-back', 90, 300)))
typ('a'); check("with the same one active", last('two', 'text').endswith('a'), (last('one', 'text'), last('two', 'text')))
hold_drag('left', (392, 300), (692, 550)); shot('482-moved'); check("Super+drag moves a window from its middle", not ground('482-moved', 950, 680) and size() == first, (pixel('482-moved', 950, 680), size()))
check("and leaves its old place", ground('482-moved', 392, 435), pixel('482-moved', 392, 435))
hold_drag('right', (900, 650), (1000, 700)); shot('483-resized'); check("Super+right drag resizes from the nearest corner", size() == (first[0] + 100, first[1] + 50), (first, size()))
check("the far corner stays", not ground('483-resized', 1060, 740) and ground('483-resized', 392, 500), (pixel('483-resized', 1060, 740), pixel('483-resized', 392, 500)))
grown = size()
drag(700, 600, 500, 400); shot('484-plain'); check("without Super the same drag moves nothing", not ground('484-plain', 1060, 740) and size() == grown, size())
key('meta_l', 'up'); check("maximised", size() == (1280, 800), size())
hold_drag('left', (640, 400), (640, 500)); check("Super+drag pulls a maximised window out, with its old size", size() == grown and not state('two').get('max'), (size(), state('two')))
key('meta_l', 'shift', 'left'); check("with one screen Super+Shift+Left changes nothing", size() == grown, size())
typ('b'); check("the keys still reach the program", last('two', 'text').endswith('b'), last('two', 'text'))
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3"); check("no errors", errs.strip() == '', errs)
