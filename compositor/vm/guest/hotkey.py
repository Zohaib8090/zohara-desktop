#!/usr/bin/env python3
"""Runs as root INSIDE the test VM: presses a laptop's special keys on a virtual keyboard.
   hotkey.py [shift+]volumeup|volumedown|mute|brightnessup|brightnessdown|playpause ..."""
import fcntl, os, struct, sys, time
CODES = {"mute": 113, "volumedown": 114, "volumeup": 115, "brightnessdown": 224, "brightnessup": 225, "playpause": 164}
fd = os.open("/dev/uinput", os.O_WRONLY)
fcntl.ioctl(fd, 0x40045564, 1)  # keys
SHIFT = 42
for code in (*CODES.values(), SHIFT): fcntl.ioctl(fd, 0x40045565, code)
fcntl.ioctl(fd, 0x405c5503, struct.pack("HHHH80sI", 6, 0x1234, 0x5679, 1, b"zohara test hotkeys", 0))
fcntl.ioctl(fd, 0x5501)
def ev(t, c, v): os.write(fd, struct.pack("llHHi", 0, 0, t, c, v))
time.sleep(1.0)  # the compositor has to open the new keyboard first
for name in sys.argv[1:]:
    shift, name = name.startswith("shift+"), name.removeprefix("shift+")
    if shift: ev(1, SHIFT, 1); ev(0, 0, 0); time.sleep(0.05)
    ev(1, CODES[name], 1); ev(0, 0, 0); time.sleep(0.05); ev(1, CODES[name], 0); ev(0, 0, 0)
    if shift: ev(1, SHIFT, 0); ev(0, 0, 0)
    time.sleep(0.4)
time.sleep(0.3)
