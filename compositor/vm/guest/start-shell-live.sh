#!/bin/sh
# The shell with live reload and a control pipe, and one test window.
cd /tmp/wmtest; rm -f *.log launched.txt ctl; mkfifo ctl
export GSK_RENDERER=cairo GDK_BACKEND=wayland NO_AT_BRIDGE=1
LD_PRELOAD=/usr/lib/libgtk4-layer-shell.so ./zohara-surface-runner shell.toml --event-log /tmp/wmtest/events.log --apps-dir /tmp/wmtest/apps --reload-preset shell.toml --ctl-fifo /tmp/wmtest/ctl > shell.log 2>&1 &
sleep 3
python3 -u win.py TWO > two.log 2>&1 &
