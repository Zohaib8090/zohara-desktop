# session: none
# The programs of the usual autostart folders (`~/.config/autostart`, `/etc/xdg/autostart`), started once after the
# session's own (`--autostart`). The files are made before the session, which this test starts itself.
own, system = '~/.config/autostart', '/etc/xdg/autostart'
MARK = '/tmp/zohara-auto'
def entry(folder, name, more='', root=False):
    who = 'system' if folder == system else 'own'    # which of the two files was started
    line = f'[Desktop Entry]\nType=Application\nName={name}\nExec=sh -c "echo {who} >> {MARK}/{name}" %U\n{more}'
    path = f'{folder}/zohara-test-{name}.desktop'
    sh(f"mkdir -p {folder} && cat > {path}" if not root else f"sudo mkdir -p {folder} && sudo tee {path} > /dev/null", line.encode())
runs = lambda name: sh(f'cat {MARK}/{name} 2>/dev/null').split()
try:
    sh(f'rm -rf {MARK}; mkdir -p {MARK}')
    entry(own, 'plain'); entry(own, 'hidden', 'Hidden=true\n'); entry(own, 'kde', 'OnlyShowIn=KDE;\n'); entry(own, 'nothere', 'TryExec=no-such-program\n')
    entry(system, 'system', root=True); entry(system, 'both', root=True); entry(own, 'both')
    entry(system, 'switchedoff', root=True); entry(own, 'switchedoff', 'Hidden=true\n')
    session('sh /tmp/wmtest/start3.sh', autostart=True); nap(6)
    check("an entry in the person's folder is started, once", runs('plain') == ['own'], runs('plain'))
    check("and one in the system's folder", runs('system') == ['system'], runs('system'))
    check("the person's file takes the place of the system's", runs('both') == ['own'], runs('both'))
    check("Hidden=true switches one off, also the system's", runs('hidden') == [] and runs('switchedoff') == [], (runs('hidden'), runs('switchedoff')))
    check("one for another desktop only is not started", runs('kde') == [], runs('kde'))
    check("nor one whose program is not installed", runs('nothere') == [], runs('nothere'))
    sh(f'rm -rf {MARK}; mkdir -p {MARK}'); session('sh /tmp/wmtest/start3.sh'); nap(6)
    check("without --autostart nothing of it is started", sh(f'ls {MARK}').strip() == '', sh(f'ls {MARK}'))
finally:
    sh(f'rm -rf {own}/zohara-test-*.desktop {MARK}; sudo rm -f {system}/zohara-test-*.desktop')
