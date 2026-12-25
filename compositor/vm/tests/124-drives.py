# session: none
# Removable drives (USB sticks and cards). A stand-in stick is made with the scsi_debug module (removable=1), formatted
# FAT, and UDisks2 must report it as removable with a drive. The notice's Open button is pressed with the pointer (the
# notices stand at the bottom right; the point was measured on 1240-plugged.png, a miss fails the mount check). The mount
# must then have UDisks2's default options, nosuid and nodev, and be in a media folder. The system disk must never be
# listed as a drive, which is checked through UDisks2's own flag (HintSystem) on the root partition. The shell is not on
# the session bus under its name (GApplication NON_UNIQUE), so its action cannot be called with gdbus.
# The shell logs `drives:N` when the number of drives on its button changes: exactly one must be listed with the stand-in
# stick in (so no system disk is), and none once it is gone. The drive card is opened and saved (1242-card.png) to look
# at. NOT TESTED: the card's Open and Eject buttons pressed with the pointer, a LUKS drive and its passphrase field,
# Eject while a program has a file open (the busy reason), and a real USB stick.
# Needs `sudo modprobe scsi_debug`, `sudo mkfs.vfat` and `sudo` in the VM (the test rig's VM only).
import time
from drive import HERE, ENV, SHOTS
# the stand-in stick takes the next free letter: it is found by its model, and nothing else is ever formatted
find = "for d in /sys/block/sd*; do grep -q scsi_debug $d/device/model 2>/dev/null && basename $d; done | head -1"
# splitlines: with split('\n') the empty last piece was counted, and the first new line after a mark was never seen
events = lambda: sh('cat /tmp/wmtest/events.log').splitlines()
listed = lambda mark, n: f'drives:{n}' in events()[mark:]
OPEN = (1019, 715)    # the notice's Open button
BUTTON = (1182, 776)  # the drive button on the bar

def until(fn, seconds):
    for _ in range(int(seconds * 4)):
        if fn():
            return True
        nap(0.25)
    return False

mount_of = lambda: sh(f'findmnt -n -o TARGET /dev/{DEV} 2>/dev/null').strip()
options_of = lambda: sh(f'findmnt -n -o OPTIONS /dev/{DEV} 2>/dev/null').strip()
removable = lambda: sh(f'cat /sys/block/{DEV}/removable 2>/dev/null').strip()

DEV = ''
conf = '/tmp/wmtest/conf/desktop.toml'
base = ''
# the test's preset has no status button: the signs and (added by the shell beside it) the drive button need one
# a Plasma session on another console answers for notifications: it is stopped, and ours started to take the name
user = 'export XDG_RUNTIME_DIR=/run/user/1000; '
try:
    sh(user + 'systemctl --user stop plasma-plasmashell.service'); nap(2)
    session('sh /tmp/wmtest/start-compositor-shell.sh', shell=True)
    base = sh(f'cat {conf}')
    with_status = base.replace('[[bar.part]]\ntype = "clock"', '[[bar.part]]\ntype = "quick-settings"\n\n[[bar.part]]\ntype = "clock"')
    sh(f'cat > {conf}', with_status.encode()); nap(5)
    sh('sudo modprobe -r scsi_debug 2>/dev/null; true')
    nap(3)
    mark = len(events())
    sh('sudo modprobe scsi_debug dev_size_mb=64 removable=1; true')
    nap(3)
    DEV = sh(find).strip()
    check("the stand-in stick is there", DEV.startswith('sd'), DEV)
    if not DEV.startswith('sd'):
        raise SystemExit('no stand-in stick: nothing is formatted')
    check("the stand-in stick is a removable disk", removable() == '1', removable())
    # The pointer is put somewhere else first: the guest drops an absolute position it already has, so after a run that
    # ended on the button the next move to it would not be seen, and the click would land in the middle of the screen.
    vm.move(900, 300); nap(1)
    sh(f'sudo mkfs.vfat -I -n PHOTOS /dev/{DEV} >/dev/null 2>&1; true')
    # the notice goes away by itself after a few seconds: it is pictured and pressed as soon as it is up, and the slower
    # questions are asked afterwards
    noticed = until(lambda: any(e.startswith('notifications:popup:') for e in events()[mark:]), 12)
    shot('1240-plugged')
    before = mount_of()
    click(*OPEN)
    check("nothing is mounted before Open is pressed", before == '', before)
    check("a notice says that the drive came in", noticed, events()[mark:][-6:])
    check("UDisks2 knows the stick by its block object", 'PHOTOS' in sh(f'udisksctl info -b /dev/{DEV} 2>/dev/null'), sh(f'udisksctl info -b /dev/{DEV} 2>&1 | head -3'))
    check("the shell lists the stick and nothing else", listed(mark, 1), events()[mark:][-6:])
    opened = until(lambda: mount_of() != '', 15)
    check("the notice's Open action mounts the stick", opened, (mount_of(), events()[mark:][-6:]))
    if opened:
        opts = options_of().split(',')
        check("the mount has the default options nosuid and nodev", 'nosuid' in opts and 'nodev' in opts, options_of())
        check("the mount is a folder in a media folder", mount_of().startswith(('/media/', '/run/media/')), mount_of())
        shot('1241-open')
        click(*BUTTON); nap(1)
        shot('1242-card')
        click(900, 300)
    else:
        check("the mount has the default options nosuid and nodev", False, 'not mounted')

    # btrfs names the subvolume after the partition: nvme0n1p2[/@]
    root = sh("findmnt -n -o SOURCE / | sed -e 's|^/dev/||' -e 's|\\[.*||'").strip()
    system = sh(f"udisksctl info -b /dev/{root} 2>/dev/null | grep -i 'HintSystem' || true").strip()
    check("the system disk is marked as a system disk, so it is never listed", root not in ('', DEV) and 'true' in system.lower(), (root, system))

    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3")
    check("no panic", errs.strip() == '', errs)
    sh(f'sudo umount /dev/{DEV} 2>/dev/null; true'); nap(2)
    mark = len(events())
    sh('sudo modprobe -r scsi_debug; true')
    check("the button lets go of a drive that is taken out", until(lambda: listed(mark, 0), 8), events()[mark:][-6:])
finally:
    if DEV.startswith('sd'):
        sh(f'sudo umount /dev/{DEV} 2>/dev/null; true')
    sh('sudo modprobe -r scsi_debug 2>/dev/null; true')
    sh(user + 'systemctl --user start plasma-plasmashell.service')
