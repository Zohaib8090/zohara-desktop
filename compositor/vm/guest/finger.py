#!/usr/bin/env python3
"""Runs as root INSIDE the test VM: a virtual touchscreen (1280x800) driven by lines read from a FIFO.
   tap X Y | drag X1 Y1 X2 Y2 STEPS | flick X1 Y1 X2 Y2 STEPS (moves at once) | hold X Y | move X Y | up | quit"""
import fcntl, os, struct, sys, time
EV_SYN, EV_KEY, EV_ABS, BTN_TOUCH = 0, 1, 3, 0x14a
ABS = {0x00: 1279, 0x01: 799, 0x2f: 9, 0x35: 1279, 0x36: 799, 0x39: 65535}
fd = os.open("/dev/uinput", os.O_WRONLY)
for b in (EV_SYN, EV_KEY, EV_ABS): fcntl.ioctl(fd, 0x40045564, b)
fcntl.ioctl(fd, 0x40045565, BTN_TOUCH)
fcntl.ioctl(fd, 0x4004556e, 1)  # INPUT_PROP_DIRECT: a screen, not a touchpad
for code, mx in ABS.items():
    fcntl.ioctl(fd, 0x401c5504, struct.pack("HH6i", code, 0, 0, 0, mx * (10 if code in (0, 1, 0x35, 0x36) else 1), 0, 0, 40 if code in (0, 1, 0x35, 0x36) else 0))
fcntl.ioctl(fd, 0x405c5503, struct.pack("HHHH80sI", 6, 0x1234, 0x5678, 1, b"zohara test touchscreen", 0))
fcntl.ioctl(fd, 0x5501)
def ev(t, c, v): os.write(fd, struct.pack("llHHi", 0, 0, t, c, v))
def pos(x, y):
    for c, v in ((0x35, x * 10), (0x36, y * 10), (0, x * 10), (1, y * 10)): ev(EV_ABS, c, v)
n_id = [1]
def down(x, y):
    n_id[0] += 1; ev(EV_ABS, 0x2f, 0); ev(EV_ABS, 0x39, n_id[0]); pos(x, y); ev(EV_KEY, BTN_TOUCH, 1); ev(0, 0, 0)
def move(x, y): pos(x, y); ev(0, 0, 0)
def up(): ev(EV_ABS, 0x39, -1); ev(EV_KEY, BTN_TOUCH, 0); ev(0, 0, 0)
fifo = sys.argv[1]
if not os.path.exists(fifo): os.mkfifo(fifo); os.chmod(fifo, 0o666)
while True:
    for line in open(fifo):
        op, *a = line.split(); a = [int(v) for v in a]
        if op == "tap": down(*a); time.sleep(0.08); up()
        elif op == "hold": down(*a)
        elif op == "move": move(*a)
        elif op == "up": up()
        elif op == "flick":
            x1, y1, x2, y2, n = a; down(x1, y1); time.sleep(0.02)
            for i in range(1, n + 1): move(x1 + (x2 - x1) * i // n, y1 + (y2 - y1) * i // n); time.sleep(0.01)
            up()
        elif op == "drag":
            x1, y1, x2, y2, n = a; down(x1, y1); time.sleep(0.15)
            for i in range(1, n + 1): move(x1 + (x2 - x1) * i // n, y1 + (y2 - y1) * i // n); time.sleep(0.03)
            time.sleep(0.25); up()
        elif op == "d1": n_id[0] += 1; ev(EV_ABS, 0x2f, 1); ev(EV_ABS, 0x39, n_id[0]); ev(EV_ABS, 0x35, a[0] * 10); ev(EV_ABS, 0x36, a[1] * 10); ev(0, 0, 0)
        elif op == "u1": ev(EV_ABS, 0x2f, 1); ev(EV_ABS, 0x39, -1); ev(0, 0, 0); ev(EV_ABS, 0x2f, 0)
        elif op == "m0": ev(EV_ABS, 0x2f, 0); move(*a)
        elif op == "quit": sys.exit(0)
