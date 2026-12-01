#!/bin/sh
# Test only: one round of programs coming and going, including broken ones.
cd /tmp/wmtest
for i in 1 2 3 4 5 6; do timeout 20 python3 idle.py film >/dev/null 2>&1 & done
timeout 20 python3 hold.py lock >/dev/null 2>&1 &
timeout 20 python3 taskbar.py /tmp/wmtest/churn.fifo >/dev/null 2>&1 &
sleep 3
timeout 5 python3 crash.py >/dev/null 2>&1
timeout 5 python3 selfpopup.py >/dev/null 2>&1
for i in 1 2 3; do echo "churn $i" | timeout 3 wl-copy >/dev/null 2>&1; timeout 3 wl-paste >/dev/null 2>&1; done
sleep 1
pkill -f 'idle.py film'; pkill -9 -f 'hold.py lock'; pkill -f 'taskbar.py /tmp/wmtest/churn.fifo'; pkill -f wl-copy
sleep 1
