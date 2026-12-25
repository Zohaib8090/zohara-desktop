# session: start3.sh
# env: ZOHARA_ONLY_PRIMARY_GPU=1
# With two graphics cards but the session told to stay on the main one: one screen only, the second card is not opened.
if not SECOND_CARD:
    print('   (skipped: the VM has one graphics card; ZVM_GPUS=2 vm.sh start)')
else:
    journal = sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager')
    screens = re.findall(r'zohara-session: screen (\S+) (\d+)x(\d+)', journal)
    check("only the main card's screen is lit", [(int(w), int(h)) for _, w, h in screens] == [(1280, 800)], screens)
    check("the second card is not used", 'also using graphics card' not in journal, [l for l in journal.splitlines() if 'graphics card' in l])
    shot('330-first')
    check("the session works as usual", not (pixel('330-first', 392, 264) == '1A1C24'), pixel('330-first', 392, 264))
