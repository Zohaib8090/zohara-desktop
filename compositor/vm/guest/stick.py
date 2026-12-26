#!/usr/bin/env python3
"""Runs as root INSIDE the test VM: two virtual pointing devices with left, middle and right buttons, one an ordinary
   mouse and one a pointing stick (INPUT_PROP_POINTING_STICK, which udev and libinput go by). Lines from a FIFO, where
   DEV is mouse or stick and BUTTON is left, middle or right:
   DEV press BUTTON | DEV release BUTTON | DEV move DX DY | both (the mouse's left and right at once, then let go) | quit
   Three buttons each: libinput emulates a middle button by itself, with no setting, for a mouse that has none."""
import fcntl, os, struct, sys, time
EV_SYN, EV_KEY, EV_REL = 0, 1, 2
BUTTONS = {"left": 0x110, "right": 0x111, "middle": 0x112}

def device(name, product, props):
    fd = os.open("/dev/uinput", os.O_WRONLY)
    for b in (EV_SYN, EV_KEY, EV_REL): fcntl.ioctl(fd, 0x40045564, b)
    for k in BUTTONS.values(): fcntl.ioctl(fd, 0x40045565, k)
    for r in (0, 1): fcntl.ioctl(fd, 0x40045566, r)
    for p in props: fcntl.ioctl(fd, 0x4004556e, p)
    fcntl.ioctl(fd, 0x405c5503, struct.pack("HHHH80sI", 3, 0x1234, product, 1, name, 0))
    fcntl.ioctl(fd, 0x5501)
    return fd

devices = {"mouse": device(b"zohara test mouse", 0x567a, (0,)), "stick": device(b"zohara test stick", 0x567b, (0, 5))}
def ev(fd, t, c, v): os.write(fd, struct.pack("llHHi", 0, 0, t, c, v))
def button(fd, name, down):
    ev(fd, EV_KEY, BUTTONS[name], down); ev(fd, EV_SYN, 0, 0)

fifo = sys.argv[1]
if not os.path.exists(fifo): os.mkfifo(fifo); os.chmod(fifo, 0o666)
while True:
    for line in open(fifo):
        op, *a = line.split()
        if op == "quit": sys.exit(0)
        if op == "both":
            fd = devices["mouse"]
            button(fd, "left", 1); time.sleep(0.005); button(fd, "right", 1); time.sleep(0.15)
            button(fd, "left", 0); time.sleep(0.005); button(fd, "right", 0)
            continue
        fd, what = devices[op], a[0]
        # libinput drops the motion of the first 200 ms of button scrolling
        if what == "press": button(fd, a[1], 1); time.sleep(0.4)
        elif what == "release": button(fd, a[1], 0)
        elif what == "move":
            for _ in range(10):
                ev(fd, EV_REL, 0, int(a[1]) // 10); ev(fd, EV_REL, 1, int(a[2]) // 10); ev(fd, EV_SYN, 0, 0); time.sleep(0.01)
