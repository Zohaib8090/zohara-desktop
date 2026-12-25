# session: start-zshell.sh
# A USB stick made by QEMU: it is noticed, opened and ejected from the panel. Needs `udisks2` in the VM, a USB controller
# in the VM (`-device qemu-xhci` in its run.sh) and `mkfs.ext4` on this machine; left out where one is missing.
# NOT RUN YET (written without a virtual machine at hand). See 151-*.png first when a check fails.
import shutil
image = os.path.join(D, 'stick.img')
events = lambda: [e for e in sh('cat /tmp/wmtest/events.log').splitlines() if e.startswith('drives:')]
heard = lambda what, seconds=15: wait_for(lambda: what in events()[mark:], seconds)
mounted = lambda: '/run/media/' in sh('findmnt -rno TARGET -S LABEL=HOLIDAY')
def plug():
    vm.qmp('blockdev-add', {'driver': 'raw', 'node-name': 'stick', 'file': {'driver': 'file', 'filename': image}})
    vm.qmp('device_add', {'driver': 'usb-storage', 'drive': 'stick', 'id': 'stick', 'removable': True})
def pull():
    for command, args in (('device_del', {'id': 'stick'}), ('blockdev-del', {'node-name': 'stick'})):
        for _ in range(10):         # the block device is free only once the guest has let go
            try: vm.qmp(command, args); break
            except RuntimeError: nap(0.5)
why = None
if not shutil.which('mkfs.ext4'): why = 'this machine has no mkfs.ext4'
elif 'yes' not in sh('test -x /usr/lib/udisks2/udisksd && echo yes'): why = 'the VM has no udisks2'
else:
    with open(image, 'wb') as f: f.truncate(64 << 20)
    subprocess.run(['mkfs.ext4', '-q', '-F', '-L', 'HOLIDAY', image], check=True)
    mark = len(events())
    try: plug()
    except RuntimeError as e: pull(); why = f'QEMU could not plug it in: {e}'
if why:
    print(f'   (skipped: {why})')
else:
    try:
        check("a stick that is plugged in is noticed", heard('drives:now:1'), events()[mark:])
        check("and told", heard('drives:told'), events()[mark:]); shot('151-told')
        check("nothing is opened by itself", not mounted())
        sh(ENV + ' zohara-shell --toggle drives'); nap(2); shot('151-panel'); check("the panel opens", 'drives:opened' in events()[mark:], events()[mark:])
        # Eject is the first button, Open the second
        key('tab'); key('ret'); check("Open opens it", heard('drives:open:done') and mounted(), (events()[mark:], sh('findmnt -rno TARGET,SOURCE | tail -5')))
        sh(ENV + ' zohara-shell --toggle drives'); nap(2); shot('151-open'); key('ret')
        check("Eject ends in a drive that can be pulled out", heard('drives:eject:done', 40) and not mounted(), (events()[mark:], mounted())); shot('151-ejected'); key('esc')
    finally:
        pull(); os.remove(image)
