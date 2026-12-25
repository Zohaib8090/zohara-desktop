# session: start3.sh
# Two virtual graphics cards: the session uses the second one too and lights a screen on each. Needs `ZVM_GPUS=2 vm.sh start`.
if not SECOND_CARD:
    print('   (skipped: the VM has one graphics card; ZVM_GPUS=2 vm.sh start)')
else:
    journal = sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager')
    screens = re.findall(r'zohara-session: screen (\S+) (\d+)x(\d+)', journal)
    check("the second card is used", 'also using graphics card' in journal, [l for l in journal.splitlines() if 'graphics card' in l])
    check("a screen is lit on each card", sorted((int(w), int(h)) for _, w, h in screens) == [(1024, 768), (1280, 800)], screens)
    check("no card or screen failed", not re.search(r'could not use|could not start screen|no renderer|screen error|drawing failed', journal), [l for l in journal.splitlines() if re.search(r'could not|no renderer|error|failed', l)][:5])
    shot('320-first')
    shot_card('321-second', 'gpu2')
    ground = lambda n, x, y: pixel(n, x, y) == '1A1C24'
    # the desktop's background reaches the second card's screen, drawn by the first card and copied over
    check("the second screen shows the desktop, not black", ground('321-second', 900, 700) and ground('321-second', 100, 700), (pixel('321-second', 900, 700), pixel('321-second', 100, 700)))
    check("the first screen still shows the programs", not ground('320-first', 392, 264), pixel('320-first', 392, 264))
    s = state('two')
    check("the program has a normal size", 300 < s.get('w', 0) < 1280, s)
    # the pointer starts on the first screen, not on the second card's
    key('meta_l', 'up'); s = state('two'); shot('322-maximised')
    check("maximising still fills the first screen only", s.get('max') and s['w'] == 1280, s)
    check("the second screen is unchanged by it", ground('321-second', 500, 400), pixel('321-second', 500, 400))
    key('meta_l', 'shift', 'right'); s = state('two'); check("Super+Shift+Right takes it, still maximised, to the second screen", s.get('max') and (s['w'], s['h']) == (1024, 768), s)
    key('meta_l', 'shift', 'left'); s = state('two'); check("and Super+Shift+Left brings it back", s.get('max') and (s['w'], s['h']) == (1280, 800), s)
