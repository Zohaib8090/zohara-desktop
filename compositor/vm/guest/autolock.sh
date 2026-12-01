# Test only: the lock program the compositor starts. While /tmp/wmtest/no-auto exists it holds back.
[ -e /tmp/wmtest/no-auto ] && sleep 61
cd /tmp/wmtest
exec env LD_PRELOAD=/usr/lib/libgtk4-layer-shell.so GSK_RENDERER=cairo GDK_BACKEND=wayland NO_AT_BRIDGE=1 python3 -u locker.py auto >> /tmp/wmtest/auto.log 2>&1
