#!/usr/bin/env python3
"""Runs as root INSIDE the test VM: a virtual touchpad (100 x 70 mm) driven by lines read from a FIFO, so that libinput
   makes real swipe, pinch and hold events. Distances are in millimetres of finger movement.
   swipe N DX DY MS | start N | by DX DY MS | lift | pinch MS | hold N MS | tap N | tapdrag DX DY | wait MS | quit
   Several lines written at once are done one after the other, so the times between them are this program's."""
import fcntl, os, struct, sys, time
EV_SYN, EV_KEY, EV_ABS = 0, 1, 3
BTN_LEFT, BTN_TOUCH = 0x110, 0x14a
TOOLS = {1: 0x145, 2: 0x14d, 3: 0x14e, 4: 0x14f}
RES = 40  # units per millimetre
W, H = 100 * RES, 70 * RES
fd = os.open("/dev/uinput", os.O_WRONLY)
for b in (EV_SYN, EV_KEY, EV_ABS): fcntl.ioctl(fd, 0x40045564, b)
for k in (BTN_LEFT, BTN_TOUCH, *TOOLS.values()): fcntl.ioctl(fd, 0x40045565, k)
for prop in (0, 2): fcntl.ioctl(fd, 0x4004556e, prop)  # a pointer with a clickable pad
for code, mx, res in ((0x00, W, RES), (0x01, H, RES), (0x2f, 4, 0), (0x35, W, RES), (0x36, H, RES), (0x39, 65535, 0)):
    fcntl.ioctl(fd, 0x401c5504, struct.pack("HH6i", code, 0, 0, 0, mx, 0, 0, res))
fcntl.ioctl(fd, 0x405c5503, struct.pack("HHHH80sI", 3, 0x1234, 0x5679, 1, b"zohara test touchpad", 0))
fcntl.ioctl(fd, 0x5501)
def ev(t, c, v): os.write(fd, struct.pack("llHHi", 0, 0, t, c, v))
ids, fingers = [1], []
def frame():
    for slot, (x, y) in enumerate(fingers):
        ev(EV_ABS, 0x2f, slot); ev(EV_ABS, 0x35, int(x * RES)); ev(EV_ABS, 0x36, int(y * RES))
    if fingers: ev(EV_ABS, 0x00, int(fingers[0][0] * RES)); ev(EV_ABS, 0x01, int(fingers[0][1] * RES))
    ev(EV_SYN, 0, 0)
def down(places):
    fingers[:] = [list(p) for p in places]
    for slot in range(len(fingers)):
        ids[0] += 1; ev(EV_ABS, 0x2f, slot); ev(EV_ABS, 0x39, ids[0])
    ev(EV_KEY, BTN_TOUCH, 1); ev(EV_KEY, TOOLS[len(fingers)], 1); frame()
def lift():
    for slot in range(len(fingers)):
        ev(EV_ABS, 0x2f, slot); ev(EV_ABS, 0x39, -1)
    ev(EV_KEY, BTN_TOUCH, 0); ev(EV_KEY, TOOLS[len(fingers)], 0); fingers.clear(); ev(EV_SYN, 0, 0)
def row(n, cx, cy): return [(cx + 12 * (i - (n - 1) / 2), cy + (i % 2) * 2) for i in range(n)]
def move(deltas, ms):
    steps = max(2, int(ms // 10))
    for _ in range(steps):
        for f, (dx, dy) in zip(fingers, deltas): f[0] += dx / steps; f[1] += dy / steps
        frame(); time.sleep(ms / 1000 / steps)
fifo = sys.argv[1]
if not os.path.exists(fifo): os.mkfifo(fifo); os.chmod(fifo, 0o666)
while True:
    for line in open(fifo):
        op, *a = line.split(); a = [float(v) for v in a]
        if op == "swipe":
            n = int(a[0]); down(row(n, 50 - a[1] / 2, 35 - a[2] / 2)); time.sleep(0.03); move([(a[1], a[2])] * n, a[3]); lift()
        elif op == "start": down(row(int(a[0]), 50, 35)); time.sleep(0.03)
        elif op == "by": move([(a[0], a[1])] * len(fingers), a[2])
        elif op == "lift": lift()
        elif op == "pinch":
            down([(42, 35), (58, 35)]); time.sleep(0.03); move([(-20, 0), (20, 0)], a[0]); lift()
        elif op == "hold": down(row(int(a[0]), 50, 35)); time.sleep(a[1] / 1000); lift()
        elif op == "tap": down(row(int(a[0]), 50, 35)); time.sleep(0.05); lift()
        elif op == "tapdrag":
            down(row(1, 50, 35)); time.sleep(0.05); lift(); time.sleep(0.08)
            down(row(1, 50, 35)); time.sleep(0.05); move([(a[0], a[1])], 300); time.sleep(0.05); lift()
        elif op == "wait": time.sleep(a[0] / 1000)
        elif op == "quit": sys.exit(0)
