#!/bin/sh
# The two test windows for a session whose shell the compositor starts itself (`# shell: compositor`, tests 99 and 102).
# The harness made the config, the event log and the control pipe before the compositor started (drive.session), and
# does not remove them here: the shell may already be writing its log.
cd /tmp/wmtest; rm -f launched.txt
sleep 3
python3 -u win.py ONE > one.log 2>&1 &
sleep 2
python3 -u win.py TWO > two.log 2>&1 &
