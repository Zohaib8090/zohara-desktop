#!/bin/sh
# Zohara's shell program itself, as a session runs it, with the two test windows.
cd /tmp/wmtest; rm -f *.log launched.txt ctl; mkfifo ctl; rm -rf conf; mkdir -p conf; cp session.toml conf/desktop.toml
# the numbered desktop buttons move everything after them, so only the test of them has them
[ -n "$DESKTOP_BUTTONS" ] && sed -i 's/^type = "tasks"/type = "workspaces"\n\n[[bar.part]]\ntype = "tasks"/' conf/desktop.toml
export GSK_RENDERER=cairo GDK_BACKEND=wayland NO_AT_BRIDGE=1
# started by hand, this shell gets no window pictures (the compositor offers them to the shell it starts itself: tests 99 and 102,
# start-compositor-shell.sh)
program=./zohara-shell; cmp -s ./zohara-shell /usr/local/bin/zohara-shell && program=/usr/local/bin/zohara-shell
$program --config-dir /tmp/wmtest/conf --event-log /tmp/wmtest/events.log --apps-dir /tmp/wmtest/apps --ctl-fifo /tmp/wmtest/ctl > shell.log 2>&1 &
sleep 3
python3 -u win.py ONE > one.log 2>&1 &
sleep 2
python3 -u win.py TWO > two.log 2>&1 &
