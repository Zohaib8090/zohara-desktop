#!/usr/bin/env python3
# test only: globals.py LOG  writes the names of what the compositor at WAYLAND_DISPLAY offers
import sys
from wire import Wire
w = Wire(sys.argv[1])
for _, name in w.globals:
    w.log(name)
