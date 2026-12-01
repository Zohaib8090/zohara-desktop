#!/bin/sh
sh /tmp/wmtest/start.sh; cd /tmp/wmtest; export GSK_RENDERER=cairo GDK_BACKEND=wayland NO_AT_BRIDGE=1
sleep 2; LD_PRELOAD=/usr/lib/libgtk4-layer-shell.so python3 -u dock.py > dock.log 2>&1 &
