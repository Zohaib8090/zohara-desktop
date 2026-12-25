#!/usr/bin/env python3
"""Test only (run as root): a tablet-mode switch made with uinput. tabletsw.py FIFO; lines "fold" and "flat"."""
import fcntl, os, struct, sys

EV_SYN, EV_SW, SW_TABLET_MODE = 0, 5, 1
fd = os.open('/dev/uinput', os.O_WRONLY)
fcntl.ioctl(fd, 0x40045564, EV_SW)              # UI_SET_EVBIT
fcntl.ioctl(fd, 0x4004556d, SW_TABLET_MODE)     # UI_SET_SWBIT
# BUS_HOST, as a built-in switch
os.write(fd, struct.pack('80sHHHHi64i64i64i64i', b'zohara test tablet switch', 0x19, 1, 2, 1, 0, *([0] * 256)))
fcntl.ioctl(fd, 0x5501)                         # UI_DEV_CREATE
if not os.path.exists(sys.argv[1]):
    os.mkfifo(sys.argv[1])
    os.chmod(sys.argv[1], 0o666)

def emit(kind, code, value):
    os.write(fd, struct.pack('qqHHi', 0, 0, kind, code, value))

while True:
    with open(sys.argv[1]) as f:
        for line in f:
            emit(EV_SW, SW_TABLET_MODE, int(line.strip() == 'fold'))
            emit(EV_SYN, 0, 0)
