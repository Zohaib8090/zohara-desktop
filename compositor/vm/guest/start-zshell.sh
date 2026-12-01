#!/bin/sh
# Zohara's shell program itself, as a session runs it, with the two test windows.
cd /tmp/wmtest; rm -f *.log launched.txt ctl; mkfifo ctl; rm -rf conf; mkdir -p conf; cp session.toml conf/desktop.toml
export GSK_RENDERER=cairo GDK_BACKEND=wayland NO_AT_BRIDGE=1
./zohara-shell --config-dir /tmp/wmtest/conf --event-log /tmp/wmtest/events.log --apps-dir /tmp/wmtest/apps --ctl-fifo /tmp/wmtest/ctl > shell.log 2>&1 &
sleep 3
python3 -u win.py ONE > one.log 2>&1 &
sleep 2
python3 -u win.py TWO > two.log 2>&1 &
