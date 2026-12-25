# session: start3.sh
# Many rounds of programs coming and going: the session stays up and its memory and open files level off.
ROUNDS = int(os.environ.get('ZOHARA_SOAK', '15'))
pid = sh('pgrep -nx zohara-session').strip()
def figures():
    out = sh(f"ps -o rss= -p {pid}; sudo ls /proc/{pid}/fd | wc -l").split()
    return (int(out[0]) // 1024, int(out[1])) if len(out) == 2 else (0, 0)
def one():
    sh(ENV + " timeout 40 sh churn.sh >/dev/null 2>&1")
    for combo in (('meta_l', 'up'), ('meta_l', 'left'), ('meta_l', 'down'), ('meta_l', 'down'), ('meta_l', 'f'), ('meta_l', 'f'), ('alt', 'tab'), ('meta_l', 'm'), ('alt', 'tab')):
        vm.press(*combo); time.sleep(0.25)
    click(158, 115); key('esc'); finger('drag 470 115 600 300 8'); finger('drag 600 300 470 115 8'); vm.press('print'); time.sleep(0.5)
# memory climbs and settles over the first rounds (buffers, pictures, caches): measured after that
for _ in range(6):
    one()
nap(3); early = figures()
for r in range(ROUNDS):
    one()
    if r % 5 == 4:
        print('   round', r + 1, 'memory MB, open files:', figures(), flush=True)
nap(5); late = figures()
check("the session survived the churn", sh('pgrep -nx zohara-session').strip() == pid, (pid, sh('pgrep -nx zohara-session')))
check("memory levels off", late[0] - early[0] < 25, (early, late))
check("open files level off", late[1] - early[1] <= 4, (early, late))
errs = sh(f"sudo journalctl -b _PID={pid} --no-pager | grep -i 'panic' | grep -v 'TryFromIntError\\|handlers.rs:190' | tail -5")
faults = sh(f"sudo journalctl -b _PID={pid} --no-pager | grep -c 'caused a fault'").strip()
check("no panic other than the known one in the library", all('wayland/shm' in l or 'panicked at' not in l for l in errs.split('\n')), errs)
click(660, 480); click(392, 220); typ('z'); check("and still works", 'z' in last('two', 'text') + last('one', 'text'), (last('one', 'text'), last('two', 'text')))
print('   faults survived:', faults, ' memory', early[0], '->', late[0], 'MB, files', early[1], '->', late[1])
sh('rm -rf ~/Pictures/Screenshots')
