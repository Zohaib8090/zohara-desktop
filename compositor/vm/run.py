#!/usr/bin/env python3
"""run.py TEST.py ...   For each test: a fresh zohara-session on console 3 of the VM, then the checks in the file.

A test file's first line says which start script the session runs (`# session: start.sh`). The VM must be up
(`vm.sh start`) and the compositor built (`build.sh`)."""
import sys, traceback
import drive

failed = 0
total = 0
for path in sys.argv[1:]:
    source = open(path).read()
    first = source.split('\n', 1)[0]
    start = first.split(':', 1)[1].strip() if first.startswith('# session:') else 'start.sh'
    # `# env: NAME=value` lines set the compositor's environment for that test
    env = [l.split(':', 1)[1].strip() for l in source.split('\n') if l.startswith('# env:')]
    # `# shell: compositor` : the compositor starts zohara-shell itself, with pictures for its thumbnails
    shell = any(l.strip() == '# shell: compositor' for l in source.split('\n'))
    # `# sharing: on` : with screen sharing (`--sharing`); needs xdg-desktop-portal-wlr and pipewire in the VM
    sharing = any(l.strip() == '# sharing: on' for l in source.split('\n'))
    print(f'== {path}', flush=True)
    drive.results.clear()
    scope = {k: getattr(drive, k) for k in dir(drive) if not k.startswith('__')}
    try:
        if start != 'none':
            drive.session(f'sh /tmp/wmtest/{start}', env, shell=shell, sharing=sharing)
        exec(compile(source, path, 'exec'), scope)
    except Exception:
        traceback.print_exc()
        drive.results.append(False)
    good, count = sum(drive.results), len(drive.results)
    failed += count - good
    total += count
    print(f'   {good}/{count} passed', flush=True)
print(f'TOTAL {total - failed}/{total} passed')
sys.exit(1 if failed else 0)
