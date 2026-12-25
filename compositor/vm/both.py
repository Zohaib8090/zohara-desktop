#!/usr/bin/env python3
"""both.py [TEST.py ...]   Runs the tests (all of them when none is named) on two VMs at once: each takes the next file
when it is done with one. The VMs must be up and the compositor built; `all.sh` does all of it. Output goes to
out/logs/NAME.log and is shown file by file."""
import glob, os, queue, re, subprocess, sys, threading, time

HERE = os.path.dirname(os.path.abspath(__file__))
FIRST = os.environ.get('ZVM_DIR', os.path.expanduser('~/zohara-vm/touch-test'))
# these start first: 02 reads the journal since boot, where other tests leave errors on purpose; 20 and 43 take longest
EARLY = ['02-', '20-', '43-']
tests = sys.argv[1:] or sorted(glob.glob(os.path.join(HERE, 'tests', '*.py')))
rank = lambda t: next((i for i, e in enumerate(EARLY) if os.path.basename(t).startswith(e)), len(EARLY))
todo = queue.Queue()
for t in sorted(tests, key=lambda t: (rank(t), t)):
    todo.put(t)
logs = os.path.join(HERE, 'out', 'logs')
os.makedirs(logs, exist_ok=True)
good = count = 0
bad = []
talk = threading.Lock()

def work(folder):
    global good, count
    env = dict(os.environ, ZVM_DIR=folder)
    while True:
        try:
            test = todo.get_nowait()
        except queue.Empty:
            return
        began = time.time()
        r = subprocess.run([sys.executable, '-B', os.path.join(HERE, 'run.py'), test], env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors='replace')
        env['ZVM_PREPARED'] = '1'
        total = re.search(r'^TOTAL (\d+)/(\d+) passed', r.stdout, re.M)
        name = os.path.basename(test)
        with open(os.path.join(logs, name + '.log'), 'w') as f:
            f.write(r.stdout)
        with talk:
            if total:
                good, count = good + int(total[1]), count + int(total[2])
            if r.returncode or not total or total[2] == '0' and '(skipped: ' not in r.stdout and '# session: none' not in open(test).read():
                bad.append(name)
            print(f'{name}: {total[1]}/{total[2]}' if total else f'{name}: DIED', f'{time.time() - began:.0f} s', os.path.basename(folder), flush=True)
            for line in r.stdout.splitlines():
                if line.startswith('FAIL') or 'Traceback' in line:
                    print('   ' + line, flush=True)

threads = [threading.Thread(target=work, args=(d,)) for d in (FIRST, FIRST + '-2')]
[t.start() for t in threads]
[t.join() for t in threads]
print(f'TOTAL {good}/{count} passed' + (f'; look at: {", ".join(bad)}' if bad else ''))
sys.exit(1 if bad else 0)
