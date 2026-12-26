#!/bin/sh
cd /tmp/wmtest; rm -f *.log
export GSK_RENDERER=cairo GDK_BACKEND=wayland NO_AT_BRIDGE=1
python3 -u framecount.py BACK > back.log 2>&1 &
sleep 2
python3 -u win.py TWO > two.log 2>&1 &
